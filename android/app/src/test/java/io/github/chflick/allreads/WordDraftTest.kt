package io.github.chflick.allreads

import io.github.chflick.allreads.ui.reader.SelectedWord
import io.github.chflick.allreads.ui.reader.WordDraft
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.allreads_ffi.WordStatus

/** What the reader saves when the drawer closes, or when another word replaces it. */
class WordDraftTest {
    private val word = SelectedWord(text = "perle", sentence = "Une perle.", rowKey = "0:0", status = WordStatus.New, saved = null)

    @Test
    fun anUntouchedNewWordSavesNothing() {
        assertNull(WordDraft(word).toSaveOnClose())
    }

    @Test
    fun aTypedMeaningIsSavedAtTheSuggestedLevel() {
        val draft = WordDraft(word)
        draft.translation = "pearl"
        draft.typed = true
        val fields = draft.toSaveOnClose()!!
        assertEquals("pearl", fields.translation)
        assertEquals(WordStatus.Learning(1u), fields.status)
    }

    @Test
    fun aMeaningFilledInByDeepLAloneIsNotSaved() {
        val draft = WordDraft(word)
        draft.translation = "pearl"
        assertNull(draft.toSaveOnClose())
    }
}
