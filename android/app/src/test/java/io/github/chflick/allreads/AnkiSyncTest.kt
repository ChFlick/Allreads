package io.github.chflick.allreads

import io.github.chflick.allreads.anki.AnkiAccess
import io.github.chflick.allreads.anki.FORGOTTEN_TAG
import io.github.chflick.allreads.anki.AnkiNoteTypes
import io.github.chflick.allreads.anki.AnkiSync
import io.github.chflick.allreads.anki.CardAudioSettings
import io.github.chflick.allreads.anki.CardRecorder
import io.github.chflick.allreads.anki.SyncResult
import io.github.chflick.allreads.anki.SyncStore
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.allreads_ffi.AnkiNote

/** The Rust queue, in memory: a word stays queued until a push is recorded. */
class FakeQueue : SyncStore {
    var deck: Long? = 1
    val queue = linkedMapOf<Long, AnkiNote>()
    val links = mutableMapOf<Long, Long>()
    val failures = mutableMapOf<Long, Int>()

    /** Queues a card: its id doubles as the note's queue id, and its sentence is the Sentence field. */
    fun save(cardId: Long, word: String, translation: String, sentence: String = "<b>$word</b>", version: Int = 1) {
        val audio = audios[cardId]
        val fields = listOf(word, "", translation, sentence, "", "") + if (version > 1) listOf(audio.orEmpty()) else emptyList()
        queue[cardId] = AnkiNote(cardId, cardId = cardId, queueId = cardId, languageCode = "fr", noteId = links[cardId],
            fields = fields, tags = listOf("allreads", "fr"), version = version.toUByte(),
            audioText = sentence.replace(Regex("<[^>]+>"), ""), needsAudio = version > 1 && audio == null)
    }

    /** Recordings saved per card. */
    val audios = mutableMapOf<Long, String>()
    override suspend fun setCardAudio(cardId: Long, audio: String) {
        audios[cardId] = audio
    }

    override suspend fun recreateNotes(): List<Long> {
        val ids = links.values.toList()
        links.clear()
        audios.clear()
        return ids
    }

    override suspend fun deckId() = deck
    override suspend fun pendingNotes() = queue.values.toList()
    override suspend fun waitingCount() = queue.size
    override suspend fun recordPush(note: AnkiNote, noteId: Long, deckId: Long) {
        links[note.cardId] = noteId
        queue.remove(note.cardId)
    }
    override suspend fun recordFailure(note: AnkiNote) {
        failures.merge(note.cardId, 1, Int::plus)
    }

    /** Note ids of forgotten words waiting to be suspended. */
    val suspends = mutableListOf<Long>()
    override suspend fun pendingSuspends(minAgeSeconds: Int) = suspends.toList()
    override suspend fun recordSuspended(noteId: Long) {
        suspends.remove(noteId)
    }
}

class AnkiSyncTest {
    private val anki = FakeAnki()
    private val queue = FakeQueue()
    private val sync = AnkiSync(anki, AnkiNoteTypes(anki, FakeStore()), queue, includeWordCard = { false })

    @Test
    fun aSavedWordBecomesOneCardInTheChosenDeck() = runBlocking {
        queue.save(1, "homme", "man")
        assertEquals(SyncResult.Done(pushed = 1, failed = 0), sync.drain())
        val note = anki.notes.values.single()
        assertEquals(1L, note.deckId)
        assertEquals("man", note.fields[2])
        assertEquals(setOf("allreads", "fr"), note.tags)
        assert(queue.queue.isEmpty())
    }

    @Test
    fun editingAWordUpdatesTheSameCard() = runBlocking {
        queue.save(1, "homme", "man")
        sync.drain()
        val noteId = queue.links.getValue(1)
        queue.save(1, "homme", "human")
        sync.drain()
        assertEquals(1, anki.notes.size)
        assertEquals("human", anki.notes.getValue(noteId).fields[2])
    }

    @Test
    fun aCardDeletedInAnkiIsAddedAgain() = runBlocking {
        queue.save(1, "homme", "man")
        sync.drain()
        anki.notes.clear()
        queue.save(1, "homme", "man")
        sync.drain()
        assertEquals(1, anki.notes.size)
        assertEquals(anki.notes.keys.single(), queue.links[1])
    }

    @Test
    fun aWordForgottenAndSavedAgainReusesItsCard() = runBlocking {
        queue.save(1, "homme", "man")
        sync.drain()
        // Forgetting deletes the term and its link; saving it again makes a new term.
        queue.save(2, "homme", "human")
        sync.drain()
        assertEquals(1, anki.notes.size)
        assertEquals(queue.links[1], queue.links[2])
        assertEquals("human", anki.notes.values.single().fields[2])
    }

    @Test
    fun twoWordsFromOneSentenceOrWithoutOneGetTheirOwnNotes() = runBlocking {
        queue.save(1, "dort", "sleeps", sentence = "Il dort dans son lit.")
        queue.save(2, "lit", "bed", sentence = "Il dort dans son lit.")
        queue.save(3, "chat", "cat", sentence = "")
        queue.save(4, "chien", "dog", sentence = "")
        sync.drain()
        assertEquals(4, anki.notes.size)
        assertEquals(4, queue.links.values.toSet().size)
    }

    @Test
    fun nothingIsTriedWithoutAccessOrADeck() = runBlocking {
        queue.save(1, "homme", "man")
        anki.access = AnkiAccess.NeedsPermission
        assertEquals(SyncResult.NotReady(AnkiAccess.NeedsPermission, waiting = 1), sync.drain())
        anki.access = AnkiAccess.Connected
        queue.deck = null
        assertEquals(SyncResult.NotReady(null, waiting = 1), sync.drain())
        assert(anki.notes.isEmpty())
        assert(queue.failures.isEmpty())
    }

    @Test
    fun aFailedPushStaysQueuedAndGoesThroughLater() = runBlocking {
        queue.save(1, "homme", "man")
        anki.failAdds = true
        assertEquals(SyncResult.Done(pushed = 0, failed = 1), sync.drain())
        assertEquals(1, queue.failures[1])
        assertEquals(1, sync.waiting.value)
        anki.failAdds = false
        assertEquals(SyncResult.Done(pushed = 1, failed = 0), sync.drain())
        assertEquals(1, anki.notes.size)
        assertEquals(0, sync.waiting.value)
    }

    @Test
    fun aForgottenWordsCardIsSuspendedAndTagged() = runBlocking {
        queue.save(1, "chat", "cat")
        sync.drain()
        val noteId = queue.links.getValue(1)
        // The word is forgotten in Allreads: the core queues its card.
        queue.suspends += noteId
        sync.drain()
        assertEquals(setOf(noteId), anki.suspended)
        assertEquals(true, anki.noteTags(noteId)?.contains(FORGOTTEN_TAG))
        assertEquals(emptyList<Long>(), queue.suspends)
    }

    @Test
    fun aWordSavedAgainAfterItsCardWasSuspendedGetsAFreshCard() = runBlocking {
        queue.save(1, "chat", "cat")
        sync.drain()
        val old = queue.links.getValue(1)
        queue.suspends += old
        sync.drain()
        // Saved again later as a new word (forgetting removed its link).
        queue.links.remove(1)
        queue.save(2, "chat", "cat")
        sync.drain()
        val fresh = queue.links.getValue(2)
        assertEquals(false, fresh == old)
        assertEquals(null, anki.noteTags(old))
        assertEquals(false, anki.noteTags(fresh)?.contains(FORGOTTEN_TAG))
    }

    @Test
    fun twoCardsOfOneWordBecomeTwoNotes() = runBlocking {
        queue.save(1, "lit", "bed", "Il dort dans son <b>lit</b>.")
        queue.save(2, "lit", "reads", "Il <b>lit</b> un livre.")
        assertEquals(SyncResult.Done(pushed = 2, failed = 0), sync.drain())
        assertEquals(2, anki.notes.size)
        assertEquals(setOf("bed", "reads"), anki.notes.values.map { it.fields[2] }.toSet())
        assert(queue.links.getValue(1) != queue.links.getValue(2))
    }

    @Test
    fun aRequeuedCardUpdatesItsOwnNoteOnly() = runBlocking {
        queue.save(1, "lit", "bed", "Il dort dans son <b>lit</b>.")
        queue.save(2, "lit", "reads", "Il <b>lit</b> un livre.")
        sync.drain()
        val second = queue.links.getValue(2)
        queue.save(2, "lit", "reads a book", "Il <b>lit</b> un livre.")
        assertEquals(SyncResult.Done(pushed = 1, failed = 0), sync.drain())
        assertEquals(2, anki.notes.size)
        assertEquals("reads a book", anki.notes.getValue(second).fields[2])
        assertEquals("bed", anki.notes.getValue(queue.links.getValue(1)).fields[2])
    }

    /** A recorder that writes a small file, or fails (the cards' voice, or also the phone's). */
    private class FakeRecorder(val dir: java.io.File) : CardRecorder {
        var failVoice = false
        var failPhone = false
        val recorded = mutableListOf<Pair<String, Boolean>>()
        override suspend fun record(text: String, languageCode: String, phone: Boolean): java.io.File {
            if (if (phone) failPhone else failVoice) error("cannot record")
            recorded += text to phone
            return java.io.File.createTempFile("card", ".mp3", dir).apply { writeText(text) }
        }
    }

    private fun audioSync(recorder: CardRecorder, wait: Boolean) = AnkiSync(
        anki, AnkiNoteTypes(anki, FakeStore()), queue,
        includeWordCard = { false },
        recorder = recorder,
        audioSettings = { CardAudioSettings(enabled = true, wait = wait) },
    )

    @Test
    fun aNewCardIsSentWithItsRecordingWhichIsNotMadeAgainAfterAnEdit() = runBlocking {
        val recorder = FakeRecorder(kotlin.io.path.createTempDirectory().toFile())
        val sync = audioSync(recorder, wait = false)
        queue.save(1, "homme", "man", "Un <b>homme</b>.", version = 2)
        assertEquals(SyncResult.Done(pushed = 1, failed = 0), sync.drain())
        val sound = anki.notes.values.single().fields.last()
        assert(sound.startsWith("[sound:allreads-1-")) { sound }
        assertEquals(listOf("Un homme." to false), recorder.recorded)
        assertEquals("Allreads v2 (fr)", anki.noteTypes[anki.notes.values.single().noteTypeId]?.name)

        // Edited: sent again with the same sound, nothing recorded.
        queue.save(1, "homme", "human", "Un <b>homme</b>.", version = 2)
        sync.drain()
        assertEquals(1, recorder.recorded.size)
        assertEquals(sound, anki.notes.values.single().fields.last())
    }

    @Test
    fun aFailingVoiceFallsBackToThePhone() = runBlocking {
        val recorder = FakeRecorder(kotlin.io.path.createTempDirectory().toFile()).apply { failVoice = true }
        audioSync(recorder, wait = false).drain()
        queue.save(2, "homme", "man", "Un homme.", version = 2)
        audioSync(recorder, wait = false).drain()
        assertEquals(listOf("Un homme." to true), recorder.recorded)
        assert(anki.notes.values.single().fields.last().startsWith("[sound:"))
    }

    @Test
    fun aFailingVoiceKeepsTheCardQueuedWhenSetToWait() = runBlocking {
        val recorder = FakeRecorder(kotlin.io.path.createTempDirectory().toFile()).apply { failVoice = true }
        queue.save(3, "homme", "man", "Un homme.", version = 2)
        assertEquals(SyncResult.Done(pushed = 0, failed = 0), audioSync(recorder, wait = true).drain())
        assert(anki.notes.isEmpty())
        assertEquals(1, queue.queue.size)
        // The voice works again: the card goes, with its sound.
        recorder.failVoice = false
        audioSync(recorder, wait = true).drain()
        assert(queue.queue.isEmpty())
        assert(anki.notes.values.single().fields.last().startsWith("[sound:"))
    }

    @Test
    fun aVersionOneNoteGetsNoRecording() = runBlocking {
        val recorder = FakeRecorder(kotlin.io.path.createTempDirectory().toFile())
        queue.save(4, "homme", "man")
        audioSync(recorder, wait = true).drain()
        assert(recorder.recorded.isEmpty())
        assertEquals(6, anki.notes.values.single().fields.size)
    }

    @Test
    fun recreatingDeletesTheNotesAndSendsTheCardsAgain() = runBlocking {
        queue.save(5, "homme", "man", "Un homme.", version = 1)
        sync.drain()
        val old = anki.notes.keys.single()
        queue.save(5, "homme", "man", "Un homme.", version = 2)
        queue.queue.clear()
        // What recreating queues: the same card as a new v2 note.
        val recreating = object : SyncStore by queue {
            override suspend fun recreateNotes(): List<Long> {
                val ids = queue.recreateNotes()
                queue.save(5, "homme", "man", "Un homme.", version = 2)
                return ids
            }
        }
        val deleted = AnkiSync(anki, AnkiNoteTypes(anki, FakeStore()), recreating, includeWordCard = { false }).recreate()
        assertEquals(1, deleted)
        assert(old !in anki.notes)
        assertEquals(7, anki.notes.values.single().fields.size)
    }
}
