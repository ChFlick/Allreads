package io.github.chflick.allreads

import io.github.chflick.allreads.anki.bareWord
import org.junit.Assert.assertEquals
import org.junit.Test

class BareWordTest {
    @Test
    fun aWordFieldMatchesWithOrWithoutItsArticle() {
        assertEquals("Haus", bareWord("das Haus · die Häuser"))
        assertEquals("Haus", bareWord("Haus"))
        assertEquals("arbre", bareWord("l'arbre (m.)"))
        assertEquals("maison", bareWord("la maison"))
    }
}
