package io.github.chflick.allreads

import io.github.chflick.allreads.data.Repository
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.allreads_ffi.ImportGroup
import uniffi.allreads_ffi.ImportNote
import uniffi.allreads_ffi.ImportOptions
import uniffi.allreads_ffi.ImportRow
import uniffi.allreads_ffi.ImportStatus
import uniffi.allreads_ffi.WordStatus

/** The import screen's calls into the core: field guess, samples, replace and removal. */
class WordImportTest {
    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun theWordFieldIsGuessedAndAnImportCanBeRedoneAndTakenBack() = runBlocking {
        val repository = Repository(temp.newFolder("data"))
        // Like the Refold deck: an index, a sentence, the word, its meaning.
        val group = ImportGroup(
            name = "FR1K",
            fields = listOf("Index", "Sentence", "Word", "Definition"),
            notes = listOf(
                ImportNote(listOf("1", "Il est là depuis une heure.", "être", "to be"), null),
                ImportNote(listOf("2", "J'ai un chat noir à la maison.", "aux =", "à les"), null),
            ),
        )
        val guess = repository.guessImportFields("fr", group)
        assertEquals(2u, guess.word)
        assertEquals(3u, guess.meaning)
        assertEquals("aux", repository.cleanImportWord("fr", "aux ="))
        assertEquals("to be; to exist", repository.cleanImportMeaning("to be<br>to exist"))

        val rows = { level: WordStatus -> listOf(ImportRow("être", "to be", null)) to ImportStatus.Fixed(level) }
        val options = ImportOptions(fromAnki = true, formsFollow = true, replace = false)
        val (known, asKnown) = rows(WordStatus.WellKnown)
        repository.importWords("fr", "Anki · FR1K", known, asKnown, options)
        // Redone at a lower level: only with Replace does it take.
        val (lower, asLower) = rows(WordStatus.Learning(2u))
        repository.importWords("fr", "Anki · FR1K", lower, asLower, options)
        assertEquals(WordStatus.WellKnown, repository.findTerm("fr", "être")?.status)
        repository.importWords("fr", "Anki · FR1K", lower, asLower, options.copy(replace = true))
        assertEquals(WordStatus.Learning(2u), repository.findTerm("fr", "être")?.status)

        assertEquals(listOf("Anki · FR1K" to 1u), repository.importSources("fr").map { it.source to it.words })
        assertEquals(1u, repository.removeImported("fr", "Anki · FR1K"))
        assertEquals(null, repository.findTerm("fr", "être"))
    }
}
