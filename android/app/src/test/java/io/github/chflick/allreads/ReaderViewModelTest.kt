package io.github.chflick.allreads

import app.cash.paparazzi.Paparazzi
import io.github.chflick.allreads.data.ApiKeyStore
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.data.SettingsStore
import io.github.chflick.allreads.reader.ReaderRow
import io.github.chflick.allreads.speech.SpeakResult
import io.github.chflick.allreads.speech.Speech
import io.github.chflick.allreads.speech.SpeechVoice
import io.github.chflick.allreads.ui.reader.ReaderState
import io.github.chflick.allreads.ui.reader.ReaderViewModel
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.allreads_ffi.WordStatus
import java.util.concurrent.Executors

/**
 * The reader's view model on the JVM, with the real Rust library and the
 * two-chapter test book. The page stays usable while a word is open, so these
 * cover what must not get lost or mixed up when another word, chapter or book
 * is opened meanwhile.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ReaderViewModelTest {
    @get:Rule
    val temp = TemporaryFolder()

    /** Only for an Android `Context` that works on the JVM. */
    @get:Rule
    val paparazzi = Paparazzi()

    /** One thread as the main thread, so the view model runs as on the phone. */
    private val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()

    private class QuietSpeech : Speech {
        override val speaking = MutableStateFlow<String?>(null)
        override suspend fun voices(localeTag: String) = emptyList<SpeechVoice>()
        override suspend fun speak(text: String, localeTag: String, voiceName: String?, rate: Float, id: String, context: String): SpeakResult {
            speaking.value = id
            return SpeakResult.Started
        }
        override fun stop() {
            speaking.value = null
        }
    }

    private lateinit var repository: Repository
    private lateinit var reader: ReaderViewModel
    private var bookId = 0L

    @Before
    fun open() = runBlocking {
        Dispatchers.setMain(main)
        repository = Repository(temp.newFolder("data"))
        val book = File(repository.booksDir, "tiny.epub")
        File(System.getProperty("allreads.fixtures")!!, "tiny.epub").copyTo(book)
        bookId = repository.importBook(book.absolutePath, "fr").id
        val context = paparazzi.context
        val services = Services(
            repository = repository,
            cacheDir = temp.newFolder("cache"),
            settings = SettingsStore(context, repository, CoroutineScope(Dispatchers.Unconfined)),
            apiKeys = ApiKeyStore(context),
            anki = FakeAnki(),
            speech = QuietSpeech(),
        )
        onMain { reader = ReaderViewModel(services); reader.open(bookId, 1) }
        await("the chapter") { it.rows.isNotEmpty() }
        Unit
    }

    @After
    fun close() {
        Dispatchers.resetMain()
        main.close()
    }

    private fun <T> onMain(block: () -> T): T = runBlocking { withContext(main) { block() } }

    private fun await(what: String, condition: (ReaderState) -> Boolean): ReaderState {
        val end = System.nanoTime() + 10_000_000_000
        while (System.nanoTime() < end) {
            onMain { reader.state.value }.let { if (condition(it)) return it }
            Thread.sleep(5)
        }
        throw AssertionError("waited too long for $what: ${reader.state.value.message}")
    }

    /** The first place of a word on the page. */
    private fun place(text: String): Pair<ReaderRow, Int> {
        for (row in reader.state.value.rows) {
            val index = row.content.tokens.indexOfFirst { it.text == text }
            if (index >= 0) return row to index
        }
        error("\"$text\" is not on the page: ${reader.state.value.rows.map { it.sentence }}")
    }

    private fun tap(text: String): ReaderState {
        val before = reader.state.value.selected?.id
        val (row, index) = place(text)
        onMain { reader.select(row, index) }
        return await("the drawer with $text") { it.selected?.text == text && it.selected?.id != before }
    }

    private fun type(translation: String) = onMain {
        reader.state.value.draft!!.let {
            it.translation = translation
            it.typed = true
        }
    }

    private fun saved(text: String) = runBlocking { repository.findTerm("fr", text) }

    private fun awaitSaved(text: String, translation: String) {
        val end = System.nanoTime() + 10_000_000_000
        while (saved(text)?.translation != translation) {
            if (System.nanoTime() > end) throw AssertionError("$text was saved as ${saved(text)}")
            Thread.sleep(5)
        }
    }

    /** Two different words of the page, longer than an article. */
    private fun twoWords(): Pair<String, String> {
        val words = reader.state.value.rows.flatMap { it.content.tokens }.filter { it.termKey != null && it.text.length > 3 }
            .map { it.text }.distinctBy { it.lowercase() }
        return words[0] to words[1]
    }

    @Test
    fun tappingAnotherWordSavesWhatWasTyped() {
        val (first, second) = twoWords()
        tap(first)
        type("typed")
        val state = tap(second)
        assertEquals(second, state.selected?.text)
        // Nothing of the first word is left in the drawer.
        assertEquals("", state.draft?.translation)
        awaitSaved(first, "typed")
        assertNull(saved(second))
    }

    @Test
    fun savingOneWordDoesNotCloseTheNext() {
        val (first, second) = twoWords()
        tap(first)
        type("typed")
        tap(second)
        awaitSaved(first, "typed")
        // The page recolours once the save is through; the second word is still open then.
        await("the page's levels") { state ->
            state.rows.any { row -> row.content.tokens.any { it.text == first && it.status == WordStatus.Learning(1u) } }
        }
        assertEquals(second, reader.state.value.selected?.text)
    }

    @Test
    fun reopeningAWordShowsTheEditJustMade() {
        val (first, _) = twoWords()
        tap(first)
        type("typed")
        val state = tap(first)
        assertEquals("typed", state.selected?.saved?.translation)
    }

    @Test
    fun closingSavesAndEmptiesTheDrawer() {
        val (first, _) = twoWords()
        tap(first)
        type("typed")
        onMain { reader.closeWord() }
        assertNull(reader.state.value.selected)
        assertNull(reader.state.value.draft)
        awaitSaved(first, "typed")
    }

    @Test
    fun aWordOnlyLookedAtIsNotSaved() {
        val (first, second) = twoWords()
        tap(first)
        tap(second)
        onMain { reader.closeWord() }
        assertNull(saved(first))
        assertNull(saved(second))
    }

    @Test
    fun anotherChapterSavesAndClosesTheWord() {
        val (first, _) = twoWords()
        val chapter = reader.state.value.chapterTitle
        tap(first)
        type("typed")
        onMain { reader.nextChapter() }
        val state = await("the next chapter") { it.chapterIndex == 1u }
        assertNull(state.selected)
        awaitSaved(first, "typed")
        // The card names the chapter the word was met in, not the new one.
        val card = runBlocking { repository.cardsForTerm(saved(first)!!.id) }.single()
        assertEquals(chapter.orEmpty(), card.sourceChapter)
    }

    @Test
    fun quickLevelTapsEndOnTheLast() {
        val (first, _) = twoWords()
        tap(first)
        onMain {
            val draft = reader.state.value.draft!!
            for (level in listOf(1u, 2u, 3u, 4u)) {
                draft.status = WordStatus.Learning(level.toUByte())
                reader.saveWord(draft.fields)
            }
        }
        await("level 4") { state ->
            state.rows.any { row -> row.content.tokens.any { it.text == first && it.status == WordStatus.Learning(4u) } }
        }
        assertEquals(WordStatus.Learning(4u), saved(first)?.status)
    }

    @Test
    fun aRaisedWordKeepsItsLevelWhenTheDrawerCloses() {
        val (first, _) = twoWords()
        tap(first)
        onMain { reader.state.value.draft!!.let { reader.saveWord(it.fields); it.saved(it.fields) } }
        await("level 1") { state ->
            state.rows.any { row -> row.content.tokens.any { it.text == first && it.status == WordStatus.Learning(1u) } }
        }
        tap(first)
        val (row, index) = place(first)
        onMain { reader.raiseLevel(row, index) }
        await("the drawer's new level") { it.selected?.status == WordStatus.Learning(2u) }
        onMain { reader.closeWord() }
        tap(first)
        assertEquals(WordStatus.Learning(2u), saved(first)?.status)
    }

    @Test
    fun jumpingToAnotherChapterTakesTheVoiceToItsStart() {
        onMain { reader.listenFrom(reader.state.value.rows.last { it.sentence.isNotBlank() }) }
        await("listening") { reader.listening.value?.playing == true }
        onMain { reader.nextChapter() }
        val state = await("the next chapter") { it.chapterIndex == 1u && reader.listening.value?.playing == true }
        assertEquals(state.rows.first { it.sentence.isNotBlank() }.key, reader.listening.value?.key)
        onMain { reader.stopListening() }
    }

    @Test
    fun twoQuickChapterButtonsKeepTheVoiceGoing() {
        onMain { reader.listenFrom(reader.state.value.rows.first { it.sentence.isNotBlank() }) }
        await("listening") { reader.listening.value?.playing == true }
        onMain {
            reader.openChapter(1u)
            reader.openChapter(0u)
        }
        await("the voice") { it.chapterIndex == 0u && reader.listening.value?.playing == true }
        onMain { reader.stopListening() }
    }

    @Test
    fun aPageOpenedRightAfterAnEditHasTheNewLevel() {
        val (first, _) = twoWords()
        tap(first)
        type("typed")
        val old = reader.state.value.rows
        // The same chapter again: its page must be read after the edit is saved.
        onMain { reader.openChapter(0u) }
        val state = await("the page again") { it.rows !== old && it.rows.isNotEmpty() }
        val token = state.rows.flatMap { it.content.tokens }.first { it.text == first }
        assertEquals(WordStatus.Learning(1u), token.status)
    }

    @Test
    fun aBookThatIsGoneSaysSo() {
        onMain { reader.open(bookId + 1, 2) }
        val state = onMain { reader.state.value }
        assertNotEquals(bookId, state.book?.id)
        assertTrue(state.rows.isEmpty())
    }
}
