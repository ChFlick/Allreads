package io.github.chflick.allreads.ui.reader

import io.github.chflick.allreads.speech.SpeakResult
import io.github.chflick.allreads.speech.Speech
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** One sentence to read: its row key and its text. */
data class ListenItem(val key: String, val text: String)

/** Listening, as the reader shows it; `null` in [ListeningPlayer.state] when it is off. */
data class ListeningState(
    /** The row being read, or the one to go on from while paused. */
    val key: String,
    val playing: Boolean,
)

/** Why listening stopped on its own. */
enum class ListeningEnd {
    /** The chapter ended and Settings say to stop there. */
    ChapterEnd,
    BookEnd,

    /** No voice could speak; [SpeakResult] says why. */
    NoVoice,
    Unavailable,
}

/** What the player reads from and reports to: the reader's chapter, and its voice settings. */
interface ListenSource {
    /** The open chapter's sentences, in order. */
    fun sentences(): List<ListenItem>

    /** Opens the next chapter; false at the end of the book. */
    suspend fun openNextChapter(): Boolean

    fun stopAtChapterEnd(): Boolean
    fun localeTag(): String
    fun voiceName(): String?
    fun rate(): Float

    /** Listening reached [key]: the reader follows it and saves the place. */
    fun reached(key: String)

    fun ended(why: ListeningEnd)
}

/**
 * Reads the book aloud sentence after sentence (roadmap: Listening). It waits
 * for each sentence to end through [Speech.speaking], fetches the next one's
 * audio meanwhile, and goes on into the next chapter unless told to stop.
 */
class ListeningPlayer(
    private val speech: Speech,
    private val scope: CoroutineScope,
    private val source: ListenSource,
) {
    private val _state = MutableStateFlow<ListeningState?>(null)
    val state: StateFlow<ListeningState?> = _state.asStateFlow()

    private var job: Job? = null

    /** Counts utterances, so a sentence read twice gets a new id. */
    private var utterances = 0L

    /** Starts reading at the row [key] (or the first sentence when it is not in the chapter). */
    fun play(key: String) {
        val index = source.sentences().indexOfFirst { it.key == key }.coerceAtLeast(0)
        start(index)
    }

    fun pause() {
        val current = _state.value ?: return
        job?.cancel()
        job = null
        speech.stop()
        _state.value = current.copy(playing = false)
    }

    fun resume() {
        val current = _state.value ?: return
        if (!current.playing) play(current.key)
    }

    /** Goes to the next sentence (or the one before, with [by] = -1), playing or not. */
    fun skip(by: Int) {
        val current = _state.value ?: return
        val items = source.sentences()
        val index = (items.indexOfFirst { it.key == current.key } + by).coerceIn(0, (items.size - 1).coerceAtLeast(0))
        val key = items.getOrNull(index)?.key ?: return
        if (current.playing) {
            start(index)
        } else {
            _state.value = current.copy(key = key)
            source.reached(key)
        }
    }

    fun stop() {
        job?.cancel()
        job = null
        if (_state.value != null) speech.stop()
        _state.value = null
    }

    private fun start(index: Int) {
        job?.cancel()
        speech.stop()
        job = scope.launch { run(index) }
    }

    private suspend fun run(startIndex: Int) {
        var index = startIndex
        while (true) {
            val items = source.sentences()
            if (index >= items.size) {
                val why = when {
                    source.stopAtChapterEnd() -> ListeningEnd.ChapterEnd
                    !source.openNextChapter() -> ListeningEnd.BookEnd
                    else -> null
                }
                if (why != null) {
                    finish(why)
                    return
                }
                index = 0
                continue
            }
            val item = items[index]
            _state.value = ListeningState(item.key, playing = true)
            source.reached(item.key)
            val result = speakAndWait(item, next = items.getOrNull(index + 1))
            if (result != SpeakResult.Started) {
                finish(if (result == SpeakResult.NoVoice) ListeningEnd.NoVoice else ListeningEnd.Unavailable)
                return
            }
            index++
        }
    }

    /** Ends listening on its own: the place stays where it was. */
    private fun finish(why: ListeningEnd) {
        _state.update { null }
        job = null
        source.ended(why)
    }

    /** Speaks [item] and returns once it has been said; fetches [next] meanwhile. */
    private suspend fun speakAndWait(item: ListenItem, next: ListenItem?): SpeakResult {
        val id = "$LISTEN_PREFIX${++utterances}:${item.key}"
        val result = speech.speakForListening(item.text, source.localeTag(), source.voiceName(), source.rate(), id)
        if (result != SpeakResult.Started) return result
        // Launched on the scope, not this job: a pause lets the audio finish into the cache.
        next?.let { scope.launch { speech.prefetch(it.text, source.localeTag()) } }
        // The phone's engine reports the start a moment later; a sentence that never
        // shows as started (too short to notice, or dropped) counts as said.
        val started = withTimeoutOrNull(START_TIMEOUT_MS) { speech.speaking.first { it == id } }
        if (started != null) speech.speaking.first { it != id }
        return SpeakResult.Started
    }

    companion object {
        /** Utterance ids while listening start with this, so the reader can tell them from a single sentence. */
        const val LISTEN_PREFIX = "listen:"
        const val START_TIMEOUT_MS = 10_000L

        /** The row key in a listening utterance id, or null for other ids. */
        fun rowKey(id: String?): String? = id?.takeIf { it.startsWith(LISTEN_PREFIX) }?.substringAfter(LISTEN_PREFIX)?.substringAfter(':')
    }
}
