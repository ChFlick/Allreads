package io.github.chflick.allreads

import io.github.chflick.allreads.speech.SpeakResult
import io.github.chflick.allreads.speech.Speech
import io.github.chflick.allreads.speech.SpeechVoice
import io.github.chflick.allreads.ui.reader.ListenItem
import io.github.chflick.allreads.ui.reader.ListenSource
import io.github.chflick.allreads.ui.reader.ListeningEnd
import io.github.chflick.allreads.ui.reader.ListeningPlayer
import io.github.chflick.allreads.ui.reader.spokenText
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test

class ListeningPlayerTest {
    /** Speaks each sentence for [millis], or holds it until stopped when [hold] is set. */
    private class FakeSpeech(private val scope: CoroutineScope, private val millis: Long = 5) : Speech {
        val said = mutableListOf<String>()
        val prefetched = mutableListOf<String>()
        var hold = false
        var result = SpeakResult.Started
        override val speaking = MutableStateFlow<String?>(null)

        override suspend fun voices(localeTag: String) = emptyList<SpeechVoice>()

        override suspend fun speak(text: String, localeTag: String, voiceName: String?, rate: Float, id: String, context: String): SpeakResult {
            if (result != SpeakResult.Started) return result
            said += text
            speaking.value = id
            if (!hold) {
                scope.launch {
                    delay(millis)
                    if (speaking.value == id) speaking.value = null
                }
            }
            return SpeakResult.Started
        }

        override suspend fun prefetch(text: String, localeTag: String) {
            prefetched += text
        }

        override fun stop() {
            speaking.value = null
        }
    }

    /** A book of chapters of sentences. */
    private class Book(val chapters: List<List<String>>, var stopAtEnd: Boolean = false) : ListenSource {
        var chapter = 0
        val ends = mutableListOf<ListeningEnd>()
        val reached = mutableListOf<String>()

        override fun sentences() = chapters[chapter].mapIndexed { i, text -> ListenItem("$i", text) }

        override suspend fun openNextChapter(): Boolean {
            if (chapter + 1 >= chapters.size) return false
            chapter++
            return true
        }

        override fun stopAtChapterEnd() = stopAtEnd
        override fun localeTag() = "fr-FR"
        override fun voiceName(): String? = null
        override fun rate() = 1f
        override fun reached(key: String) {
            reached += "$chapter:$key"
        }

        override fun ended(why: ListeningEnd) {
            ends += why
        }
    }

    private val twoChapters = listOf(listOf("Le premier jour arriva.", "Le deuxième jour passa.", "Le troisième jour finit."), listOf("Le quatrième jour vint.", "Le cinquième jour tomba."))

    private suspend fun StateFlow<*>.untilOff() = withTimeout(5_000) { first { it == null } }

    @Test
    fun readsTheWholeBookIntoTheNextChapter() = runBlocking {
        val speech = FakeSpeech(this)
        val book = Book(twoChapters)
        val player = ListeningPlayer(speech, this, book)
        player.play("0")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf("Le premier jour arriva.", "Le deuxième jour passa.", "Le troisième jour finit.", "Le quatrième jour vint.", "Le cinquième jour tomba."), speech.said)
        assertEquals(listOf(ListeningEnd.BookEnd), book.ends)
        assertEquals(listOf("Le deuxième jour passa.", "Le troisième jour finit."), speech.prefetched.take(2))
    }

    @Test
    fun stopsAtTheChapterEndWhenSet() = runBlocking {
        val speech = FakeSpeech(this)
        val book = Book(twoChapters, stopAtEnd = true)
        val player = ListeningPlayer(speech, this, book)
        player.play("1")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf("Le deuxième jour passa.", "Le troisième jour finit."), speech.said)
        assertEquals(listOf(ListeningEnd.ChapterEnd), book.ends)
        assertEquals(0, book.chapter)
    }

    @Test
    fun pauseAndResumeRepeatTheSameSentence() = runBlocking {
        val speech = FakeSpeech(this).apply { hold = true }
        val book = Book(twoChapters)
        val player = ListeningPlayer(speech, this, book)
        player.play("1")
        withTimeout(5_000) { player.state.first { it?.playing == true } }
        player.pause()
        assertEquals("1", player.state.value?.key)
        assertEquals(false, player.state.value?.playing)
        player.resume()
        withTimeout(5_000) { player.state.first { it?.playing == true } }
        delay(20)
        assertEquals(listOf("Le deuxième jour passa.", "Le deuxième jour passa."), speech.said)
        player.stop()
        assertEquals(null, player.state.value)
    }

    @Test
    fun skipsBothWaysAndStaysInTheChapter() = runBlocking {
        val speech = FakeSpeech(this).apply { hold = true }
        val book = Book(twoChapters)
        val player = ListeningPlayer(speech, this, book)
        player.play("0")
        delay(20)
        player.pause()
        player.skip(1)
        player.skip(1)
        player.skip(1)
        assertEquals("2", player.state.value?.key)
        player.skip(-1)
        assertEquals("1", player.state.value?.key)
        player.resume()
        delay(20)
        assertEquals("Le deuxième jour passa.", speech.said.last())
        player.stop()
    }

    @Test
    fun starsBetweenScenesAreNotReadOut() = runBlocking {
        val speech = FakeSpeech(this)
        val player = ListeningPlayer(speech, this, Book(listOf(listOf("Le premier jour arriva.", "* * *", "Le deuxième jour passa."))))
        // From the stars it goes on with the sentence after them, not back to the first.
        player.play("1")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf("Le deuxième jour passa."), speech.said)
    }

    @Test
    fun noVoiceEndsListening() = runBlocking {
        val speech = FakeSpeech(this).apply { result = SpeakResult.NoVoice }
        val book = Book(twoChapters)
        val player = ListeningPlayer(speech, this, book)
        player.play("0")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf(ListeningEnd.NoVoice), book.ends)
    }

    @Test
    fun dialogueAndItsSpeakerAreSaidTogetherWithoutDashes() = runBlocking {
        val speech = FakeSpeech(this)
        val book = Book(listOf(listOf("— Elle est trop mignonne !", "craque Louisette.", "Il rit — enfin.")))
        val player = ListeningPlayer(speech, this, book)
        player.play("1")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf("Elle est trop mignonne ! craque Louisette.", "Il rit, enfin."), speech.said)
    }

    @Test
    fun germanQuotesOpenWithTheRightGuillemet() {
        assertEquals(true, io.github.chflick.allreads.ui.reader.continues("»Komm her, sagte er.", "Dann lachte er.", "de-DE"))
        assertEquals(false, io.github.chflick.allreads.ui.reader.continues("»Komm her!«", "Dann lachte er.", "de-DE"))
        assertEquals(true, io.github.chflick.allreads.ui.reader.continues("« Viens, dit-il.", "Puis il rit.", "fr-FR"))
    }

    @Test
    fun dashesAreNotReadOut() {
        assertEquals("Oui, dit-il.", spokenText("- Oui, dit-il."))
        assertEquals("Il partit, sans un mot, vers la mer.", spokenText("Il partit — sans un mot — vers la mer."))
        assertEquals("Non ! cria-t-elle.", spokenText("— Non ! — cria-t-elle."))
    }

    @Test
    fun joinsOnMoreCuesButNotHeadings() = runBlocking {
        val speech = FakeSpeech(this)
        val book = Book(listOf(listOf("Il dit:", "Viens avec moi maintenant.", "Oui.", "Nous partons demain matin.", "Le soleil se leva enfin.")))
        val player = ListeningPlayer(speech, this, book)
        player.play("0")
        delay(1)
        player.state.untilOff()
        assertEquals(listOf("Il dit: Viens avec moi maintenant.", "Oui. Nous partons demain matin.", "Le soleil se leva enfin."), speech.said)
    }

    @Test
    fun saysEachSentenceTwiceAndAnnouncesTheNextChapter() = runBlocking {
        val speech = FakeSpeech(this)
        val book = object : ListenSource by Book(listOf(listOf("Le premier jour arriva."), listOf("Le deuxième jour passa."))) {
            override fun twice() = true
            override fun chapterAnnouncement() = "Chapitre 2"
        }
        val player = ListeningPlayer(speech, this, book)
        player.play("0")
        delay(1)
        player.state.untilOff()
        assertEquals(
            listOf("Le premier jour arriva.", "Le premier jour arriva.", "Chapitre 2", "Le deuxième jour passa.", "Le deuxième jour passa."),
            speech.said,
        )
    }
}
