package io.github.chflick.allreads.speech

import kotlinx.coroutines.flow.StateFlow

/** An installed voice, e.g. French (France), offline. */
data class SpeechVoice(
    /** The engine's own name for it, stored in Settings. */
    val name: String,
    /** BCP 47 tag of its locale, e.g. `fr-FR`. */
    val localeTag: String,
    /** Works without network. */
    val offline: Boolean,
    /** What to show for it; an online service's voices have names apart from their ids. */
    val label: String = name,
)

/** A text-to-speech engine installed on the phone, e.g. Google's or Maise. */
data class PhoneEngine(val packageName: String, val label: String)

/** What happened when asked to speak. */
enum class SpeakResult {
    Started,

    /** No voice for the language is installed; offer the text-to-speech settings. */
    NoVoice,

    /** The phone's text-to-speech engine is missing or failed to start. */
    Unavailable,
}

/**
 * Read-aloud (step 25). An interface so a cloud voice can be added later as
 * another implementation; [AndroidSpeech] uses the phone's voices.
 */
interface Speech {
    /** The id of what is being spoken now, or `null` when quiet. */
    val speaking: StateFlow<String?>

    /** Installed voices for a language (any region), for the voice picker. */
    suspend fun voices(localeTag: String): List<SpeechVoice>

    /**
     * Speaks `text`, replacing anything being spoken. `voiceName` is the voice
     * chosen in Settings, or `null` for the best installed one; `rate` is 1.0
     * for normal speed. `id` comes back through [speaking]. `context` is the
     * sentence a single word was met in, so an online voice says it as it
     * sounds there; empty for a whole sentence.
     */
    suspend fun speak(text: String, localeTag: String, voiceName: String?, rate: Float, id: String, context: String = ""): SpeakResult

    fun stop()

    /**
     * Why the last [speak] did not use the chosen online voice (it fell back
     * to the phone's), once; null when all went as chosen.
     */
    fun takeNotice(): String? = null

    /** The phone's installed text-to-speech engines, for Settings. */
    suspend fun phoneEngines(): List<PhoneEngine> = emptyList()

    /**
     * Speaks a sentence while listening to the book: like [speak], with the
     * voice chosen for listening (Settings can keep listening on the phone's
     * voice while single words use an online one).
     */
    suspend fun speakForListening(text: String, localeTag: String, voiceName: String?, rate: Float, id: String): SpeakResult =
        speak(text, localeTag, voiceName, rate, id)

    /**
     * Fetches the audio of a sentence that comes next while listening, so it
     * starts without a wait. Only online voices need it; failures are ignored.
     */
    suspend fun prefetch(text: String, localeTag: String) = Unit
}
