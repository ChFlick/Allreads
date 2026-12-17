package io.github.chflick.allreads

import io.github.chflick.allreads.reader.ReaderRow
import io.github.chflick.allreads.reader.TokenText
import io.github.chflick.allreads.ui.reader.canRaise
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.allreads_ffi.PhraseMark
import uniffi.allreads_ffi.Token
import uniffi.allreads_ffi.WordStatus

/** Only words a double tap can raise make a single tap wait for a second one. */
class CanRaiseTest {
    private fun word(text: String, status: WordStatus?) =
        Token(text, text.lowercase(), status, 0u, false, false, null, false, false)

    private fun row(vararg tokens: Token) = ReaderRow(0, null, true, TokenText(tokens.toList()))

    @Test
    fun onlyLearningWordsCanBeRaised() {
        assertFalse(canRaise(row(word("chat", WordStatus.New)), 0))
        assertTrue(canRaise(row(word("chat", WordStatus.Learning(1u))), 0))
        assertTrue(canRaise(row(word("chat", WordStatus.Learning(5u))), 0))
        assertFalse(canRaise(row(word("chat", WordStatus.WellKnown)), 0))
        assertFalse(canRaise(row(word("chat", WordStatus.Ignored)), 0))
        assertFalse(canRaise(row(word("chat", WordStatus.Learning(1u))), 3))
    }

    @Test
    fun aFormColouredThroughItsWordCannotBeRaised() {
        val form = word("lisait", WordStatus.Learning(2u)).copy(follows = "lire")
        assertFalse(canRaise(row(form), 0))
    }

    @Test
    fun aSavedPhraseUsesThePhraseLevel() {
        val inPhrase = word("pierre", WordStatus.New).copy(phrase = PhraseMark(0u, "pierre précieuse", WordStatus.Learning(2u)))
        assertTrue(canRaise(row(inPhrase), 0))
    }
}
