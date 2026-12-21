package io.github.chflick.allreads.speech

import android.content.Context
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import java.util.Locale
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/**
 * [Speech] with the phone's text-to-speech engines. [engine] names the one
 * chosen in Settings (a package such as Maise's), or is empty for the phone's
 * default. The engine starts on first use and is started again when the
 * choice changes.
 */
class AndroidSpeech(
    context: Context,
    private val engine: () -> String = { "" },
    private val _speaking: MutableStateFlow<String?> = MutableStateFlow(null),
) : Speech {
    private val context = context.applicationContext
    override val speaking: StateFlow<String?> = _speaking.asStateFlow()

    private var tts: TextToSpeech? = null
    private var ready = CompletableDeferred<Boolean>()
    private var engineInUse: String? = null

    /** The voice (or language) and speed last given to the engine, to set them only when they change. */
    private var voiceSet: String? = null
    private var rateSet: Float? = null
    private val voicesByTag = mutableMapOf<String, List<SpeechVoice>>()

    /** The engine chosen now, started if it is not yet. */
    private fun current(): TextToSpeech {
        val wanted = engine()
        val running = tts
        if (running != null && wanted == engineInUse) return running
        running?.shutdown()
        val started = CompletableDeferred<Boolean>()
        ready = started
        engineInUse = wanted
        voiceSet = null
        rateSet = null
        voicesByTag.clear()
        val listener = TextToSpeech.OnInitListener { status -> started.complete(status == TextToSpeech.SUCCESS) }
        val created = if (wanted.isBlank()) TextToSpeech(context, listener) else TextToSpeech(context, listener, wanted)
        created.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String) {
                // A recording for a card makes no sound, so nothing is being read.
                if (!recordings.containsKey(utteranceId)) _speaking.value = utteranceId
            }

            override fun onDone(utteranceId: String) = finished(utteranceId, whole = true)

            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String) = finished(utteranceId, whole = false)

            override fun onError(utteranceId: String, errorCode: Int) = finished(utteranceId, whole = false)

            override fun onStop(utteranceId: String, interrupted: Boolean) = finished(utteranceId, whole = false)
        })
        tts = created
        return created
    }

    /** [whole] is false when it was cut off or failed: such a recording must not go on a card. */
    private fun finished(id: String, whole: Boolean) {
        recordings.remove(id)?.complete(whole)
        _speaking.update { if (it == id) null else it }
    }

    /** Recordings being written by [record], by utterance id. */
    private val recordings = java.util.concurrent.ConcurrentHashMap<String, CompletableDeferred<Boolean>>()

    /**
     * Records [text] to [file] (WAV) with the voice chosen for its language,
     * for audio on Anki cards. Returns false when the engine cannot.
     */
    suspend fun record(text: String, localeTag: String, voiceName: String?, file: java.io.File): Boolean {
        val tts = started() ?: return false
        val voice = pickVoice(voices(localeTag), localeTag, voiceName)
        if (voice != null) {
            tts.voices.orEmpty().firstOrNull { it.name == voice.name }?.let { tts.voice = it }
        } else if (tts.setLanguage(Locale.forLanguageTag(localeTag)) < TextToSpeech.LANG_AVAILABLE) {
            return false
        }
        // The voice set here may differ from read-aloud's: set it again before the next speak.
        voiceSet = null
        tts.setSpeechRate(1f)
        rateSet = 1f
        val id = "record:${file.name}"
        val done = CompletableDeferred<Boolean>()
        recordings[id] = done
        if (tts.synthesizeToFile(text, null, file, id) != TextToSpeech.SUCCESS) {
            recordings.remove(id)
            return false
        }
        val whole = kotlinx.coroutines.withTimeoutOrNull(60_000) { done.await() } == true
        recordings.remove(id)
        return whole && file.length() > 0
    }

    /** The chosen engine, once it has started; null if it failed to. */
    private suspend fun started(): TextToSpeech? {
        val engine = current()
        if (ready.await()) return engine
        // It failed to start (the phone's engine may be updating): start it anew the next time.
        if (tts === engine) {
            engine.shutdown()
            tts = null
        }
        return null
    }

    override suspend fun phoneEngines(): List<PhoneEngine> {
        val engine = started() ?: current()
        return runCatching { engine.engines }.getOrDefault(emptyList()).map { PhoneEngine(it.name, it.label) }
    }

    override suspend fun voices(localeTag: String): List<SpeechVoice> {
        val tts = started() ?: return emptyList()
        val language = Locale.forLanguageTag(localeTag).language
        return runCatching { tts.voices.orEmpty() }.getOrDefault(emptySet())
            .filter { it.locale.language == language }
            .filterNot { TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED in it.features.orEmpty() }
            .map { SpeechVoice(it.name, it.locale.toLanguageTag(), offline = !it.isNetworkConnectionRequired) }
            .sortedWith(compareBy({ !it.localeTag.equals(localeTag, true) }, { !it.offline }, { it.name }))
    }

    override suspend fun speak(text: String, localeTag: String, voiceName: String?, rate: Float, id: String, context: String): SpeakResult {
        val tts = started() ?: return SpeakResult.Unavailable
        // The engine's voice list is long to read each time; keep it per language.
        val listed = voicesByTag[localeTag] ?: voices(localeTag).also { if (it.isNotEmpty()) voicesByTag[localeTag] = it }
        val voice = pickVoice(listed, localeTag, voiceName)
        // Setting the voice or speed again makes some engines reload it, which sounds
        // choppy for short words: only change them when they differ.
        if (voice != null) {
            if (voice.name != voiceSet) {
                tts.voices.orEmpty().firstOrNull { it.name == voice.name }?.let {
                    tts.voice = it
                    voiceSet = voice.name
                }
            }
        } else if (localeTag != voiceSet) {
            // Some engines list no voices but still speak the language.
            val result = tts.setLanguage(Locale.forLanguageTag(localeTag))
            if (result < TextToSpeech.LANG_AVAILABLE) return SpeakResult.NoVoice
            voiceSet = localeTag
        }
        if (rate != rateSet) {
            tts.setSpeechRate(rate)
            rateSet = rate
        }
        val queued = tts.speak(text, TextToSpeech.QUEUE_FLUSH, null, id)
        return if (queued == TextToSpeech.SUCCESS) SpeakResult.Started else SpeakResult.Unavailable
    }

    override fun stop() {
        if (ready.isCompleted) tts?.stop()
        _speaking.value = null
    }
}
