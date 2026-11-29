package io.github.chflick.allreads

import io.github.chflick.allreads.reader.readerRows
import io.github.chflick.allreads.ui.reader.chapterSummary
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.allreads_ffi.ChapterBlock
import uniffi.allreads_ffi.Token
import uniffi.allreads_ffi.WordStatus

class ChapterSummaryTest {
    private fun word(key: String, status: WordStatus, follows: String? = null) =
        Token(key, key, status, 0u, false, false, null, false, false, follows)

    @Test
    fun formsColouredThroughTheirWordAreNotCountedAsSaved() {
        // "lire" saved at level 1; "lisait" and "lu" now show level 1 through it.
        val rows = readerRows(
            listOf(
                ChapterBlock(
                    null,
                    listOf(
                        word("lire", WordStatus.Learning(1u)),
                        word("lisait", WordStatus.Learning(1u), follows = "lire"),
                        word("lu", WordStatus.Learning(1u), follows = "lire"),
                    ),
                ),
            ),
        )
        val summary = chapterSummary(rows, openStatuses = emptyMap())
        assertEquals(1, summary.saved)
        assertEquals(0, summary.raised)
    }
}
