package io.github.chflick.allreads.speech

import io.github.chflick.allreads.data.SettingsStore
import io.github.chflick.allreads.data.SpeechEngine
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The [Speech] the app uses: the engine chosen in Settings → Read aloud. An
 * online voice that cannot speak (no network, no key, no credits) falls back
 * to the phone's voice, and says why once through [takeNotice].
 */
class SpeechRouter(
    private val phone: Speech,
    private val cloud: CloudSpeech,
    private val settings: SettingsStore,
    private val _speaking: MutableStateFlow<String?>,
) : Speech {
    override val speaking: StateFlow<String?> = _speaking.asStateFlow()
    private var notice: String? = null

    /** Counts requests and stops, so a slow failure does not speak after a newer request or a stop. */
    @Volatile private var requests = 0

    private val engine get() = settings.settings.value.speechEngine

    override suspend fun voices(localeTag: String): List<SpeechVoice> {
        val current = settings.settings.value
        if (current.speechEngine == SpeechEngine.Phone) return phone.voices(localeTag)
        return runCatching { cloud.voices(current.speechEngine, current, localeTag) }.getOrDefault(emptyList())
    }

    override suspend fun speak(text: String, localeTag: String, voiceName: String?, rate: Float, id: String, context: String): SpeakResult {
        val current = settings.settings.value
        val request = ++requests
        if (current.speechEngine == SpeechEngine.Phone) return phone.speak(text, localeTag, voiceName, rate, id)
        phone.stop()
        return try {
            cloud.speak(current.speechEngine, current, text, localeTag, rate, id, context)
            notice = null
            SpeakResult.Started
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (request != requests) return SpeakResult.Started
            val why = if (error is VoiceNotReady) error.message.orEmpty() else describe(error)
            notice = AppText.get(R.string.voice_fell_back, current.speechEngine.label, why)
            phone.speak(text, localeTag, voiceName, rate, id)
        }
    }

    override suspend fun speakForListening(text: String, localeTag: String, voiceName: String?, rate: Float, id: String): SpeakResult {
        if (settings.settings.value.listenWithPhone) {
            requests++
            cloud.stop()
            return phone.speak(text, localeTag, voiceName, rate, id)
        }
        return speak(text, localeTag, voiceName, rate, id, context = "")
    }

    override suspend fun prefetch(text: String, localeTag: String) {
        val current = settings.settings.value
        if (current.speechEngine == SpeechEngine.Phone || current.listenWithPhone) return
        runCatching { cloud.prefetch(current.speechEngine, current, text, localeTag) }
            .onFailure { if (it is CancellationException) throw it }
    }

    override fun stop() {
        requests++
        cloud.stop()
        phone.stop()
        _speaking.value = null
    }

    override fun takeNotice(): String? = notice.also { notice = null }

    override suspend fun phoneEngines(): List<PhoneEngine> = phone.phoneEngines()

    /** The engine in use, for Settings' summary. */
    val engineInUse: SpeechEngine get() = engine
}
