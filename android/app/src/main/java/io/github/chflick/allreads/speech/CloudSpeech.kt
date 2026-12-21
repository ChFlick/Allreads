package io.github.chflick.allreads.speech

import android.media.AudioAttributes
import android.media.MediaPlayer
import io.github.chflick.allreads.data.ApiKeyStore
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.data.SpeechEngine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.SpeechInput
import uniffi.allreads_ffi.VoiceService

/** Why an online voice cannot speak yet: no key, or no voice to use. */
class VoiceNotReady(message: String) : IllegalStateException(message)

/**
 * Voices from an online service or a local speech server: the core fetches
 * (and caches) the audio, and it is played here. The key is read from the
 * Keystore for each request and passed to the core, never stored elsewhere.
 */
class CloudSpeech(
    private val repository: Repository,
    private val apiKeys: ApiKeyStore,
    private val speaking: MutableStateFlow<String?>,
    /** Voice lists kept on disk, so the voice picker shows them at once; null in tests. */
    private val lists: SpeechLists? = null,
) {
    private var player: MediaPlayer? = null

    /** Counts requests and stops: audio fetched for an older one is not played. */
    private val generation = java.util.concurrent.atomic.AtomicLong(0)

    /** Voice lists already fetched, by service and language, so the voice picker does not ask each time. */
    private val voiceLists = java.util.concurrent.ConcurrentHashMap<String, List<SpeechVoice>>()

    /** The core's service for an engine; null for the phone's voices. */
    fun service(engine: SpeechEngine, settings: AppSettings): VoiceService? = serviceFor(engine, settings.localSpeechUrl)

    companion object {
        /** The core's service for an engine; null for the phone's voices, or a local server without an address. */
        fun serviceFor(engine: SpeechEngine, localUrl: String): VoiceService? = when (engine) {
            SpeechEngine.Phone -> null
            SpeechEngine.ElevenLabs -> VoiceService.ElevenLabs
            SpeechEngine.Gradium -> VoiceService.Gradium
            SpeechEngine.MiniMax -> VoiceService.MiniMax
            SpeechEngine.Cartesia -> VoiceService.Cartesia
            SpeechEngine.OpenRouter -> VoiceService.OpenRouter
            SpeechEngine.Local -> localUrl.trim().takeIf { it.isNotEmpty() }?.let { VoiceService.Local(it) }
        }
    }

    /** The key for an engine; a local server may need none. OpenRouter also takes the key saved for Explain. */
    private suspend fun key(engine: SpeechEngine): String? = withContext(Dispatchers.IO) {
        apiKeys.voiceKey(engine)
            ?: if (engine == SpeechEngine.OpenRouter) apiKeys.aiKey(io.github.chflick.allreads.data.AiProviderChoice.OpenRouter) else null
    }

    /** The service's voices for a language, the most fitting first. */
    suspend fun voices(engine: SpeechEngine, settings: AppSettings, localeTag: String, fresh: Boolean = false): List<SpeechVoice> {
        val service = service(engine, settings) ?: return emptyList()
        val language = localeTag.substringBefore('-').lowercase()
        val key = key(engine) ?: if (engine == SpeechEngine.Local) "" else return emptyList()
        // Another key may be another account, with other voices.
        val keyHint = apiKeys.voiceKeyHints.value[engine]
            ?: if (engine == SpeechEngine.OpenRouter) apiKeys.aiKeyHints.value[io.github.chflick.allreads.data.AiProviderChoice.OpenRouter] else null
        val cacheKey = "${engine.name}:${settings.localSpeechUrl}:${keyHint.orEmpty()}:$language"
        if (!fresh) voiceLists[cacheKey]?.let { return it }
        // OpenRouter has no voice list: a voice id (e.g. from Fish Audio) is typed, or none.
        if (engine == SpeechEngine.OpenRouter) return emptyList()
        val diskKey = "voices:$cacheKey"
        if (!fresh) {
            withContext(Dispatchers.IO) { lists?.read(diskKey, SpeechLists.DAY_MILLIS) }?.let { rows ->
                val stored = rows.filter { it.size >= 3 }.map { SpeechVoice(it[0], it[1], offline = false, label = it[2]) }
                voiceLists[cacheKey] = stored
                return stored
            }
        }
        val voices = repository.voiceList(service, key, language).map { voice ->
            SpeechVoice(voice.id, voice.language ?: localeTag, offline = false, label = voice.name.ifBlank { voice.id })
        }
        voiceLists[cacheKey] = voices
        withContext(Dispatchers.IO) { lists?.write(diskKey, voices.map { listOf(it.name, it.localeTag, it.label) }) }
        return voices
    }

    /**
     * Speaks [text] with the voice chosen for its language (else the service's
     * first), at [rate]. Fails with the service's error, or [VoiceNotReady].
     */
    suspend fun speak(engine: SpeechEngine, settings: AppSettings, text: String, localeTag: String, rate: Float, id: String, context: String = "") {
        val request = generation.incrementAndGet()
        val (service, key, input) = request(engine, settings, text, localeTag, context)
        val path = repository.speakToFile(service, key, input)
        // Stopped, or asked for something else, while the audio was fetched: stay quiet.
        if (generation.get() != request) return
        try {
            withContext(Dispatchers.Main) { play(path, rate, id, request) }
        } catch (unplayable: java.io.IOException) {
            // The file cannot be played (one cached by an older version, say): drop it and fetch it again, once.
            runCatching { java.io.File(path).delete() }
            val again = repository.speakToFile(service, key, input)
            if (generation.get() != request) return
            try {
                withContext(Dispatchers.Main) { play(again, rate, id, request) }
            } catch (error: java.io.IOException) {
                runCatching { java.io.File(again).delete() }
                throw VoiceNotReady("the phone could not play the audio it sent (${error.message ?: unplayable.message ?: "unknown format"})")
            }
        }
    }

    /**
     * Fetches a sentence's audio into the core's cache without playing it, so
     * [speak] finds it there. Does not stop what is playing.
     */
    suspend fun prefetch(engine: SpeechEngine, settings: AppSettings, text: String, localeTag: String) {
        val (service, key, input) = request(engine, settings, text, localeTag, context = "")
        repository.speakToFile(service, key, input)
    }

    /** Fetches [text]'s audio (from the cache if it is there) and returns the file, without playing it. */
    suspend fun recordToFile(engine: SpeechEngine, settings: AppSettings, text: String, localeTag: String): String {
        val (service, key, input) = request(engine, settings, text, localeTag, context = "")
        return repository.speakToFile(service, key, input)
    }

    /** What the core needs to fetch [text]: the service, the key and the request. */
    private suspend fun request(
        engine: SpeechEngine,
        settings: AppSettings,
        text: String,
        localeTag: String,
        context: String,
    ): Triple<VoiceService, String, SpeechInput> {
        val service = service(engine, settings) ?: throw VoiceNotReady("Set the speech server's address in Settings → Read aloud.")
        val key = key(engine) ?: if (engine == SpeechEngine.Local) "" else throw VoiceNotReady("Add a ${engine.label} key in Settings → Read aloud.")
        val language = localeTag.substringBefore('-').lowercase()
        val voice = settings.cloudVoices["${engine.name}:$language"]
            ?: voices(engine, settings, localeTag).firstOrNull()?.name
            // OpenRouter's models speak with their default voice when none is given.
            ?: if (engine == SpeechEngine.OpenRouter) "" else throw VoiceNotReady("Choose a ${engine.label} voice in Settings → Read aloud.")
        // A single word or short phrase (it comes with its sentence) may use its own
        // model: ElevenLabs' Multilingual v2 cannot be told the language, Flash v2.5 can.
        val sentenceModel = settings.speechModels[engine.name].orEmpty().ifBlank { engine.defaultModel }
        val wordModel = settings.speechWordModels[engine.name].orEmpty().ifBlank { engine.defaultWordModel ?: sentenceModel }
        val model = if (context.isNotBlank()) wordModel else sentenceModel
        return Triple(service, key, SpeechInput(text, context, voice, model, language))
    }

    private fun play(path: String, rate: Float, id: String, request: Long) {
        // stop() may have run while we switched to the main thread.
        if (generation.get() != request) return
        release()
        val media = MediaPlayer()
        try {
            media.setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                    .build(),
            )
            media.setDataSource(path)
            media.prepare()
            media.playbackParams = media.playbackParams.setSpeed(rate)
        } catch (error: Exception) {
            // A file it cannot play: free the player before passing the error on.
            media.release()
            throw error
        }
        media.setOnCompletionListener {
            speaking.update { current -> if (current == id) null else current }
            it.release()
            if (player === it) player = null
        }
        // Failing in the middle counts as done, so listening goes on to the next sentence.
        media.setOnErrorListener { failed, _, _ ->
            speaking.update { current -> if (current == id) null else current }
            failed.release()
            if (player === failed) player = null
            true
        }
        player = media
        speaking.value = id
        media.start()
    }

    fun stop() {
        generation.incrementAndGet()
        release()
    }

    /** Stops and frees the player, if one is playing. */
    private fun release() {
        player?.let { runCatching { it.stop() }; it.release() }
        player = null
    }
}
