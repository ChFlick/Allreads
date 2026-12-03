package io.github.chflick.allreads

import io.github.chflick.allreads.ui.AppText
import android.app.Application
import io.github.chflick.allreads.anki.AnkiDroidBridge
import io.github.chflick.allreads.data.ApiKeyStore
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.speech.AndroidSpeech
import io.github.chflick.allreads.speech.CardAudio
import io.github.chflick.allreads.speech.CloudSpeech
import io.github.chflick.allreads.speech.SpeechLists
import io.github.chflick.allreads.speech.SpeechRouter
import kotlinx.coroutines.flow.MutableStateFlow
import io.github.chflick.allreads.data.SettingsStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

/** Holds the one Rust library instance and the stores for the life of the app process. */
class AllreadsApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        AppText.init(resources)
    }

    /** Lives as long as the process, for writes that must finish even if a screen closes. */
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val services: Services by lazy {
        val repository = Repository(filesDir)
        val settings = SettingsStore(this, repository, appScope)
        val apiKeys = ApiKeyStore(this)
        // One "speaking" state for the phone's voices and the online ones.
        val speaking = MutableStateFlow<String?>(null)
        val phone = AndroidSpeech(this, engine = { settings.settings.value.phoneEngine }, _speaking = speaking)
        val cloud = CloudSpeech(repository, apiKeys, speaking, SpeechLists(cacheDir))
        Services(
            repository = repository,
            cacheDir = cacheDir,
            settings = settings,
            apiKeys = apiKeys,
            anki = AnkiDroidBridge(this),
            speech = SpeechRouter(phone, cloud, settings, speaking),
            cardAudio = CardAudio(repository, settings, cloud, phone, cacheDir),
        )
    }
}
