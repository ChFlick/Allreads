package io.github.chflick.allreads.speech

import io.github.chflick.allreads.anki.CardRecorder
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.data.SettingsStore
import io.github.chflick.allreads.data.SpeechEngine
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Records Anki cards' sentences with the voice chosen for cards in Settings
 * (the read-aloud voice unless another is set), or with the phone's. The file
 * is a copy in the cache's `card-audio` folder, which the `FileProvider`
 * shares with AnkiDroid; the sync deletes it once AnkiDroid has it.
 */
class CardAudio(
    private val repository: Repository,
    private val settings: SettingsStore,
    private val cloud: CloudSpeech,
    private val phone: AndroidSpeech,
    cacheDir: File,
) : CardRecorder {
    private val dir = File(cacheDir, "card-audio")

    /** The engine that records cards. */
    fun engine(): SpeechEngine {
        val current = settings.settings.value
        return SpeechEngine.entries.firstOrNull { it.name == current.ankiAudioEngine } ?: current.speechEngine
    }

    override suspend fun record(text: String, languageCode: String, phone: Boolean): File {
        val current = settings.settings.value
        val localeTag = runCatching { repository.languageInfo(languageCode)?.ttsLocale }.getOrNull()
            ?.ifBlank { null } ?: languageCode
        val engine = if (phone) SpeechEngine.Phone else engine()
        withContext(Dispatchers.IO) { dir.mkdirs() }
        if (engine == SpeechEngine.Phone) {
            val file = File(dir, "phone-${System.nanoTime()}.wav")
            val ok = withContext(Dispatchers.Main) { this@CardAudio.phone.record(text, localeTag, current.voices[languageCode], file) }
            if (!ok) {
                file.delete()
                throw VoiceNotReady("the phone's voice could not record")
            }
            return file
        }
        val path = cloud.recordToFile(engine, current, text, localeTag)
        return withContext(Dispatchers.IO) {
            val source = File(path)
            File(dir, "${engine.name.lowercase()}-${System.nanoTime()}.${source.extension.ifBlank { "mp3" }}")
                .also { source.copyTo(it, overwrite = true) }
        }
    }
}
