package io.github.chflick.allreads.anki

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import uniffi.allreads_ffi.AnkiNote

/** The Rust side of syncing: the queue and where pushes are recorded. */
interface SyncStore {
    suspend fun deckId(): Long?
    suspend fun pendingNotes(): List<AnkiNote>
    suspend fun waitingCount(): Int
    suspend fun recordPush(note: AnkiNote, noteId: Long, deckId: Long)
    suspend fun recordFailure(note: AnkiNote)

    /** Cards of words forgotten at least `minAgeSeconds` ago, to suspend now. */
    suspend fun pendingSuspends(minAgeSeconds: Int): List<Long>
    suspend fun recordSuspended(noteId: Long)

    /** Saves a card's recording, once AnkiDroid has it. */
    suspend fun setCardAudio(cardId: Long, audio: String) {}

    /** Forgets the notes Allreads sent and queues their cards again; returns the note ids to delete. */
    suspend fun recreateNotes(): List<Long> = emptyList()
}

/** Records a card's sentence to a file AnkiDroid can take. */
interface CardRecorder {
    /**
     * Records [text] in the language [languageCode] with the cards' voice, or
     * with the phone's when [phone] is set. Throws when it cannot.
     */
    suspend fun record(text: String, languageCode: String, phone: Boolean): java.io.File
}

/** Sentence audio on cards, from Settings. */
data class CardAudioSettings(
    val enabled: Boolean = false,
    /** When the cards' voice cannot record: wait (keep the card queued) instead of using the phone's voice. */
    val wait: Boolean = false,
)

/** How long a forgotten word's card waits before it is suspended: the Undo snackbar's time, and some. */
const val SUSPEND_AFTER_SECONDS = 60

/** What a drain did. */
sealed interface SyncResult {
    /** AnkiDroid is missing, not allowed, or no deck is chosen; nothing was tried. */
    data class NotReady(val reason: AnkiAccess?, val waiting: Int) : SyncResult
    data class Done(val pushed: Int, val failed: Int) : SyncResult
}

/**
 * Pushes every queued card to AnkiDroid, one note per card. A card with a note
 * updates that note; a card without one is matched to an existing note with the
 * same Sentence (e.g. after forgetting and re-saving the word), and only added
 * if there is none, so notes are never duplicated. A note deleted in Anki is
 * added again. Failures stay queued for the next drain.
 */
class AnkiSync(
    private val bridge: AnkiBridge,
    private val noteTypes: AnkiNoteTypes,
    private val store: SyncStore,
    private val includeWordCard: () -> Boolean,
    private val recorder: CardRecorder? = null,
    private val audioSettings: () -> CardAudioSettings = { CardAudioSettings() },
) {
    // Two drains at once could add the same word twice.
    private val lock = Mutex()

    private val _waiting = MutableStateFlow<Int?>(null)

    /** Words still queued after the last drain or count; `null` before the first. */
    val waiting: StateFlow<Int?> = _waiting.asStateFlow()

    /** Re-reads the queue size, e.g. when Settings opens. */
    suspend fun countWaiting() {
        _waiting.value = store.waitingCount()
    }

    suspend fun drain(): SyncResult = lock.withLock {
        try {
            drainLocked()
        } finally {
            _waiting.value = runCatching { store.waitingCount() }.getOrNull()
        }
    }

    private suspend fun drainLocked(): SyncResult {
        val access = bridge.access()
        if (access == AnkiAccess.Connected) suspendForgotten()
        val deckId = store.deckId()
        if (access != AnkiAccess.Connected || deckId == null) {
            return SyncResult.NotReady(access.takeIf { it != AnkiAccess.Connected }, store.waitingCount())
        }
        var pushed = 0
        var failed = 0
        val audio = audioSettings()
        for (queued in store.pendingNotes()) {
            var note = queued
            if (note.needsAudio && audio.enabled && recorder != null) {
                val sound = soundFor(note, recorder, phoneFallback = !audio.wait)
                if (sound != null) {
                    store.setCardAudio(note.cardId, sound)
                    note = note.copy(fields = note.fields.dropLast(1) + sound)
                } else if (audio.wait) {
                    // Stays queued until its voice can record, or Settings sends it without.
                    continue
                }
            }
            val noteId = runCatching { push(note, deckId) }.getOrNull()
            if (noteId != null) {
                store.recordPush(note, noteId, deckId)
                pushed++
            } else {
                store.recordFailure(note)
                failed++
            }
        }
        return SyncResult.Done(pushed, failed)
    }

    /**
     * Records the note's sentence and hands it to AnkiDroid; the `[sound:…]`
     * text, or null when neither the cards' voice nor (if allowed) the phone's could.
     */
    private suspend fun soundFor(note: AnkiNote, recorder: CardRecorder, phoneFallback: Boolean): String? {
        val file = runCatching { recorder.record(note.audioText, note.languageCode, phone = false) }
            .recoverCatching { if (phoneFallback) recorder.record(note.audioText, note.languageCode, phone = true) else throw it }
            .getOrNull() ?: return null
        val name = "allreads-${note.cardId}-${System.currentTimeMillis()}.${file.extension.ifBlank { "mp3" }}"
        return runCatching { bridge.addMedia(file, name) }.getOrNull()
            .also { runCatching { file.delete() } }
    }

    /**
     * Recreates every note Allreads sent: deletes them in AnkiDroid and sends
     * their cards again as new v2 notes, with audio when that is on.
     * Returns how many notes were deleted, or null when AnkiDroid is not ready.
     */
    suspend fun recreate(): Int? = lock.withLock {
        if (bridge.access() != AnkiAccess.Connected || store.deckId() == null) return@withLock null
        val noteIds = store.recreateNotes()
        val deleted = if (noteIds.isEmpty()) 0 else runCatching { bridge.deleteNotes(noteIds) }.getOrDefault(0)
        try {
            drainLocked()
        } finally {
            _waiting.value = runCatching { store.waitingCount() }.getOrNull()
        }
        deleted
    }

    /**
     * Suspends the cards of words forgotten in Allreads (before pushes, so a
     * word saved again afterwards meets an already suspended card, see [push]).
     */
    private suspend fun suspendForgotten() {
        for (noteId in store.pendingSuspends(SUSPEND_AFTER_SECONDS)) {
            if (runCatching { bridge.suspendNote(noteId, FORGOTTEN_TAG) }.getOrDefault(false)) store.recordSuspended(noteId)
        }
    }

    /**
     * A note whose word was forgotten and whose cards were suspended. AnkiDroid
     * cannot un-suspend through its API, so a word saved again gets a fresh
     * card instead, and the suspended one is deleted.
     */
    private fun isForgotten(noteId: Long): Boolean = bridge.noteTags(noteId)?.contains(FORGOTTEN_TAG) == true

    /** The note id the word now has in AnkiDroid, or `null` on failure. */
    private suspend fun push(note: AnkiNote, deckId: Long): Long? {
        val tags = note.tags.toSet()
        note.noteId?.let { linked ->
            // A suspended card that cannot be deleted: try again later rather than add a second card.
            if (isForgotten(linked)) {
                if (bridge.deleteNotes(listOf(linked)) < 1) return null
            } else if (bridge.updateNote(linked, note.fields, tags)) return linked
        }
        val noteTypeId = noteTypes.ensure(note.languageCode, deckId, includeWordCard(), note.version.toInt()) ?: return null
        val word = note.fields.getOrNull(WORD_FIELD) ?: return null
        val sentence = note.fields.getOrNull(SENTENCE_FIELD) ?: return null
        // A card without a sentence matches nothing: an empty Sentence field is no way to tell notes apart.
        val existing = if (sentence.isBlank()) null else bridge.findNote(noteTypeId, word, sentence)
        existing?.let { found ->
            if (isForgotten(found)) {
                if (bridge.deleteNotes(listOf(found)) < 1) return null
            } else if (bridge.updateNote(found, note.fields, tags)) return found
        }
        return bridge.addNote(noteTypeId, deckId, note.fields, tags)
    }
}
