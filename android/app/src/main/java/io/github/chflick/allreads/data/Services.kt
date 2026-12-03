package io.github.chflick.allreads.data

import io.github.chflick.allreads.anki.AnkiBridge
import io.github.chflick.allreads.anki.AnkiNoteTypes
import io.github.chflick.allreads.anki.AnkiSync
import io.github.chflick.allreads.speech.Speech
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** Something shared to the app: a web page's address, or text with an optional title. */
sealed interface SharedImport {
    data class Link(val url: String) : SharedImport
    data class Text(val title: String?, val text: String) : SharedImport

    companion object {
        private val url = Regex("""https?://\S+""")

        /** A shared text that holds a link becomes a [Link] (browsers often add the page title); else [Text]. */
        fun from(text: String?, subject: String?): SharedImport? {
            val shared = text?.trim().orEmpty()
            if (shared.isEmpty()) return null
            url.find(shared)?.let { match ->
                // Only the link and maybe a title: import the page, not the words around the link.
                if (shared.length - match.value.length < 200) return Link(trimLink(match.value))
            }
            return Text(subject?.takeIf { it.isNotBlank() }, shared)
        }

        /**
         * Drops punctuation that ends the sentence around a link, not the link:
         * "(see https://x.org/a)." loses ")." but ".../Paris_(mythology)" keeps its ")".
         */
        private fun trimLink(link: String): String {
            var end = link.length
            while (end > 0) {
                val last = link[end - 1]
                val unbalanced = last == ')' && link.take(end).count { it == ')' } > link.take(end).count { it == '(' }
                if (last == '.' || last == ',' || unbalanced) end-- else break
            }
            return link.take(end)
        }
    }
}

/** Everything the screens need, created once by the application. */
class Services(
    val repository: Repository,
    /** For the dictionary downloads' temporary files and lists cached from voice services. */
    val cacheDir: java.io.File,
    val settings: SettingsStore,
    val apiKeys: ApiKeyStore,
    val anki: AnkiBridge,
    val speech: Speech,
    /** Records cards' sentences for audio on Anki cards; null where there is no voice (previews). */
    val cardAudio: io.github.chflick.allreads.speech.CardAudio? = null,
) {
    val ankiNoteTypes = AnkiNoteTypes(anki, repository)
    val ankiSync = AnkiSync(
        anki,
        ankiNoteTypes,
        repository,
        includeWordCard = { settings.settings.value.ankiWordCard },
        recorder = cardAudio,
        audioSettings = {
            val current = settings.settings.value
            io.github.chflick.allreads.anki.CardAudioSettings(enabled = current.ankiAudio, wait = current.ankiAudioFallback == "Wait")
        },
    )

    // Lives as long as the process, so a sync started by a save finishes even if the screen closes.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val fetcher = HttpFetcher()

    /** "Explain" with the provider, model and key from Settings. */
    val explainer = Explainer(repository, settings, apiKeys, scope)

    val dictionaries = Dictionaries(repository, fetcher, cacheDir, scope, ::describe)

    /** Book catalogs for "Find a book", from the same published list. */
    val catalogs = Catalogs(repository, fetcher, cacheDir, scope, ::describe)

    init {
        // Fetch the dictionary list as the app starts, so the word drawer, the
        // library's cards and Settings rarely have to wait for it.
        scope.launch { runCatching { dictionaries.ensureListed() } }
    }

    /** For "Find a book"'s Get, which downloads an EPUB before importing it. */
    val bookFetcher: Fetcher get() = fetcher

    /** A link or text shared to the app ("Share → Allreads"), waiting for the library to import it. */
    val sharedImport = MutableStateFlow<SharedImport?>(null)

    /** Sends what is queued to AnkiDroid in the background; [onDone] runs afterwards, sent or not (to show cards' new state). */
    fun syncAnki(onDone: suspend () -> Unit = {}) {
        scope.launch {
            runCatching { ankiSync.drain() }
            runCatching { onDone() }
        }
    }
}
