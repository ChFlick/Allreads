package io.github.chflick.allreads.ui.reader

import io.github.chflick.allreads.speech.SpeakResult
import io.github.chflick.allreads.speech.Speech
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** One sentence to read: its row key and its text. */
data class ListenItem(val key: String, val text: String)

/** What is said in one go: one sentence, or a few that belong together. */
private data class Utterance(val keys: List<String>, val text: String)

/** Listening, as the reader shows it; `null` in [ListeningPlayer.state] when it is off. */
data class ListeningState(
    /** The row being read, or the one to go on from while paused. */
    val key: String,
    val playing: Boolean,
    /** Every row said together with [key] (a line of dialogue and its "said she"). */
    val keys: List<String> = listOf(key),
)

/**
 * The text as a voice should say it: dashes that open dialogue or set off a
 * clause are dropped or become a comma, since many voices read them out as
 * a word ("em dash").
 */
fun spokenText(text: String): String = text
    .replace(Regex("^\\s*[-‐‑–—―]+\\s*"), "")
    .replace(Regex("\\s*[–—―]+\\s*"), ", ")
    .replace(Regex("(^|[.!?…:;«»\"(])\\s*,\\s*"), "$1 ")
    .replace(Regex(",\\s*$"), "")
    .replace(Regex("\\s+"), " ")
    .trim()

/**
 * Joins a sentence with the ones after it that continue it: a next sentence
 * starting with a small letter, as in « — Elle est trop mignonne ! » followed
 * by « craque Louisette. », is said in one go, without a pause in between.
 */
private fun utterances(items: List<ListenItem>): List<Utterance> {
    val joined = mutableListOf<Utterance>()
    for (item in items) {
        val first = item.text.trimStart { !it.isLetterOrDigit() }.firstOrNull()
        val last = joined.lastOrNull()
        if (last != null && first != null && first.isLowerCase()) {
            joined[joined.lastIndex] = Utterance(last.keys + item.key, last.text + " " + item.text)
        } else {
            joined += Utterance(listOf(item.key), item.text)
        }
    }
    return joined
}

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

    /** Silence between sentences, in milliseconds. */
    fun pauseMillis(): Long = 0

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
    private var utteranceCount = 0L

    /** Texts whose audio was asked for ahead, so each is fetched once. */
    private val prefetched = mutableSetOf<String>()

    private fun chapter() = utterances(source.sentences())

    /** Starts reading at the row [key] (or the first sentence when it is not in the chapter). */
    fun play(key: String) {
        val index = chapter().indexOfFirst { key in it.keys }.coerceAtLeast(0)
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
        val items = chapter()
        val index = (items.indexOfFirst { current.key in it.keys } + by).coerceIn(0, (items.size - 1).coerceAtLeast(0))
        val item = items.getOrNull(index) ?: return
        if (current.playing) {
            start(index)
        } else {
            _state.value = current.copy(key = item.keys.first(), keys = item.keys)
            source.reached(item.keys.first())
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
            val items = chapter()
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
                // A longer silence between chapters, so the new one is heard as new.
                delay(CHAPTER_PAUSE_MS)
                continue
            }
            val item = items[index]
            _state.value = ListeningState(item.keys.first(), playing = true, keys = item.keys)
            source.reached(item.keys.first())
            val result = speakAndWait(item, next = items.drop(index + 1).take(PREFETCH_AHEAD))
            if (result != SpeakResult.Started) {
                finish(if (result == SpeakResult.NoVoice) ListeningEnd.NoVoice else ListeningEnd.Unavailable)
                return
            }
            delay(source.pauseMillis())
            index++
        }
    }

    /** Ends listening on its own: the place stays where it was. */
    private fun finish(why: ListeningEnd) {
        _state.update { null }
        job = null
        source.ended(why)
    }

    /** Speaks [item] and returns once it has been said; fetches the [next] ones meanwhile. */
    private suspend fun speakAndWait(item: Utterance, next: List<Utterance>): SpeakResult {
        val id = "$LISTEN_PREFIX${++utteranceCount}:${item.keys.first()}"
        val result = speech.speakForListening(spokenText(item.text), source.localeTag(), source.voiceName(), source.rate(), id)
        if (result != SpeakResult.Started) return result
        // Launched on the scope, not this job: a pause lets the audio finish into the cache.
        // One after the other, so a short sentence's audio does not wait behind a long one's.
        val ahead = next.map { spokenText(it.text) }.filter { prefetched.add(it) }
        if (ahead.isNotEmpty()) {
            val locale = source.localeTag()
            scope.launch { ahead.forEach { speech.prefetch(it, locale) } }
        }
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
        const val CHAPTER_PAUSE_MS = 2_000L

        /** How many sentences ahead an online voice's audio is fetched. */
        const val PREFETCH_AHEAD = 2

        /** The row key in a listening utterance id, or null for other ids. */
        fun rowKey(id: String?): String? = id?.takeIf { it.startsWith(LISTEN_PREFIX) }?.substringAfter(LISTEN_PREFIX)?.substringAfter(':')
    }
}
