package io.github.chflick.allreads

import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.ui.reader.WordDraft
import io.github.chflick.allreads.ui.reader.SelectedWord
import io.github.chflick.allreads.ui.words.WordsState
import io.github.chflick.allreads.ui.words.WordsViewModel
import java.util.concurrent.Executors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.allreads_ffi.CardInput
import uniffi.allreads_ffi.SavedTerm
import uniffi.allreads_ffi.TermInput
import uniffi.allreads_ffi.WordStatus

/** The Words screen's view model on the JVM, with the real Rust library. */
@OptIn(ExperimentalCoroutinesApi::class)
class WordsViewModelTest {
    @get:Rule
    val temp = TemporaryFolder()

    private val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
    private lateinit var repository: Repository
    private lateinit var words: WordsViewModel

    @Before
    fun open() {
        Dispatchers.setMain(main)
        repository = Repository(temp.newFolder("data"))
    }

    @After
    fun close() {
        Dispatchers.resetMain()
        main.close()
    }

    private fun save(text: String, notes: String?): SavedTerm = runBlocking {
        repository.saveTerm(
            TermInput(
                languageCode = "fr",
                text = text,
                status = WordStatus.Learning(1u),
                translation = "man",
                lemma = null,
                firstCard = notes?.let {
                    CardInput(meaning = "man", sentence = "Un homme marche.", sentenceTranslation = "", sourceBook = "", sourceChapter = "", notes = it)
                },
            ),
        )
    }

    private fun await(what: String, condition: (WordsState) -> Boolean): WordsState {
        val end = System.nanoTime() + 10_000_000_000
        while (System.nanoTime() < end) {
            words.state.value.let { if (condition(it)) return it }
            Thread.sleep(5)
        }
        throw AssertionError("waited too long for $what: ${words.state.value}")
    }

    /** Opens the word and returns the drawer's draft, as the screen makes it. */
    private fun edit(term: SavedTerm): WordDraft {
        words.edit(term)
        val state = await("the drawer") { it.editing != null }
        return WordDraft(
            SelectedWord(text = term.displayText, sentence = "", rowKey = "", cards = state.cards, status = term.status, saved = term),
        )
    }

    private fun notes(term: SavedTerm) = runBlocking { repository.cardsForTerm(term.id).map { it.notes } }

    @Test
    fun aNewLevelKeepsTheCardsNotes() {
        val term = save("homme", notes = "remember the h")
        words = WordsViewModel(repository)
        val draft = edit(term)
        draft.status = WordStatus.Learning(3u)
        words.saveFields(term, draft.fields, close = false)
        await("level 3") { state -> state.terms.any { it.status == WordStatus.Learning(3u) } }
        assertEquals(listOf("remember the h"), notes(term))
    }

    @Test
    fun notesEditedOnACardSurviveALaterLevelChange() {
        val term = save("homme", notes = "old")
        words = WordsViewModel(repository)
        val draft = edit(term)
        words.updateCard(term, words.state.value.cards.single(), meaning = "man", notes = "new")
        await("the edited card") { it.cards.single().notes == "new" }
        draft.status = WordStatus.Learning(3u)
        words.saveFields(term, draft.fields, close = true)
        await("level 3") { state -> state.editing == null && state.terms.any { it.status == WordStatus.Learning(3u) } }
        assertEquals(listOf("new"), notes(term))
    }

    @Test
    fun notesForAWordWithoutACardMakeOne() {
        val term = save("homme", notes = null)
        words = WordsViewModel(repository)
        val draft = edit(term)
        draft.notes = "from Explain"
        words.saveFields(term, draft.fields, close = false)
        await("the new card") { it.cards.isNotEmpty() }
        assertEquals(listOf("from Explain"), notes(term))
    }
}
