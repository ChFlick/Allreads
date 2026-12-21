package io.github.chflick.allreads.data

import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.R
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AvailableDictionary
import uniffi.allreads_ffi.InstalledDictionary

/** Where the app finds the list of dictionaries. */
const val DICTIONARY_MANIFEST_URL =
    "https://github.com/ChFlick/Allreads/releases/download/dictionaries/dictionaries.json"

/** A fetched web page as it arrived: its bytes and the `Content-Type` header, for the core to decode. */
class FetchedPage(val bytes: ByteArray, val contentType: String?)

/** Fetching over HTTPS; an interface so the JVM tests can use files instead. */
interface Fetcher {
    /** A UTF-8 text file, such as the dictionary list. */
    fun text(url: String): String

    /** A web page, undecoded: the core works out its character set. */
    fun page(url: String): FetchedPage = FetchedPage(text(url).toByteArray(), "text/html; charset=utf-8")

    /** Writes `url` to `target`, calling `progress` with the bytes written so far. */
    fun download(url: String, target: File, progress: (Long) -> Unit)
}

/** The Rust side: installing, listing and removing. */
interface DictionaryFiles {
    suspend fun installed(): List<InstalledDictionary>
    suspend fun install(download: File, sha256: String, pair: String): InstalledDictionary
    suspend fun remove(pair: String)
    fun parseManifest(json: String): List<AvailableDictionary>
}

/** A dictionary's download, as Settings and the word drawer show it. */
sealed interface DownloadState {
    data class Running(val bytes: Long, val total: Long) : DownloadState
    data class Failed(val message: String) : DownloadState
}

/** What Settings lists: what can be downloaded, and what is installed. */
data class DictionaryList(
    /** `null` while loading or when the list could not be fetched. */
    val available: List<AvailableDictionary>? = null,
    val installed: List<InstalledDictionary> = emptyList(),
    val listError: String? = null,
    /** True while the published list is being fetched. */
    val loading: Boolean = false,
    /** Which try of the fetch is running (1, 2, 3), for "Still trying" on a slow connection. */
    val attempt: Int = 0,
    /** True when [available] is the copy saved last time, not yet confirmed by this fetch. */
    val fromCache: Boolean = false,
)

/**
 * Step 23c: downloads dictionaries on demand. A download runs in the app's
 * scope, so it continues if the screen changes; if it is interrupted, the
 * partial file is deleted and the next attempt starts over.
 */
class Dictionaries(
    private val files: DictionaryFiles,
    private val fetcher: Fetcher,
    private val cacheDir: File,
    private val scope: CoroutineScope,
    private val describe: (Throwable) -> String,
    /** Pauses before each retry of a failed list fetch. */
    private val retryPauses: List<Long> = listOf(1_000, 3_000),
) {
    private val _list = MutableStateFlow(DictionaryList())
    val list: StateFlow<DictionaryList> = _list.asStateFlow()

    private val _downloads = MutableStateFlow<Map<String, DownloadState>>(emptyMap())

    /** Running or failed downloads by pair; a finished one is removed. */
    val downloads: StateFlow<Map<String, DownloadState>> = _downloads.asStateFlow()

    private val jobs = mutableMapOf<String, Job>()

    /** One fetch of the list at a time: callers that arrive during one wait for it and share its result. */
    private val listing = Mutex()

    /** The list as last fetched, so it shows at once next time, even before the network answers. */
    private val savedList = File(cacheDir, "dictionaries.json")

    /** How many fetches of the list have finished. */
    @Volatile private var fetches = 0

    /**
     * Re-reads the installed files and the published list. The list is tried
     * a few times, as the first request after the app starts often fails or
     * hangs on a phone; an error shows only once every try has failed.
     */
    suspend fun refresh() {
        // Read before anything waits, so a fetch that finishes meanwhile counts as shared.
        val started = fetches
        val installed = runCatching { files.installed() }.getOrDefault(emptyList())
        _list.update { it.copy(installed = installed) }
        loadSaved()
        listing.withLock {
            // Another caller fetched the list while this one waited: use theirs.
            if (fetches != started && _list.value.available != null && !_list.value.fromCache) return
            _list.update { it.copy(loading = true, attempt = 1, listError = null) }
            var available = fetchList()
            for ((index, pause) in retryPauses.withIndex()) {
                if (available.isSuccess) break
                delay(pause)
                _list.update { it.copy(attempt = index + 2) }
                available = fetchList()
            }
            fetches += 1
            val fetched = available.getOrNull()
            _list.update {
                it.copy(
                    available = fetched ?: it.available,
                    fromCache = fetched == null && it.fromCache,
                    // With a saved list on screen, a failed fetch is not worth an error.
                    listError = available.exceptionOrNull()
                        ?.takeIf { _ -> it.available == null }
                        ?.let { AppText.get(R.string.could_not_load_dictionaries) },
                    loading = false,
                    attempt = 0,
                )
            }
        }
    }

    /** Shows the list saved last time while nothing newer is known. */
    private suspend fun loadSaved() {
        if (_list.value.available != null) return
        val saved = runCatching {
            withContext(Dispatchers.IO) { if (savedList.exists()) files.parseManifest(savedList.readText()) else null }
        }.getOrNull() ?: return
        _list.update { if (it.available == null) it.copy(available = saved, fromCache = true) else it }
    }

    private suspend fun fetchList(): Result<List<AvailableDictionary>> = runCatching {
        withContext(Dispatchers.IO) {
            val json = fetcher.text(DICTIONARY_MANIFEST_URL)
            val parsed = files.parseManifest(json)
            runCatching { savedList.writeText(json) }
            parsed
        }
    }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it }

    /**
     * Makes sure a list is known (e.g. Settings was never opened): the saved
     * one at once, refreshed in the background, or else waits for the fetch.
     */
    suspend fun ensureListed() {
        if (_list.value.available != null) return
        loadSaved()
        if (_list.value.available == null) refresh() else scope.launch { refresh() }
    }

    /** The published dictionary from a book language to English (`fr-en`, not the definitions `fr-fr`), if there is one. */
    fun availableFor(languageCode: String): AvailableDictionary? =
        _list.value.available?.firstOrNull { it.pair == "$languageCode-en" }

    /** Starts downloading; does nothing if this dictionary is already downloading. */
    fun download(dictionary: AvailableDictionary) {
        val pair = dictionary.pair
        synchronized(jobs) {
            val previous = jobs[pair]
            if (previous != null && previous.isActive && !previous.isCancelled) return
            jobs[pair] = scope.launch {
                // A cancelled download may still be blocked in a read; let it end
                // first, so two downloads never write the same file.
                previous?.join()
                run(confirmed(dictionary))
            }
        }
    }

    /**
     * The dictionary as the fresh list has it. An offer from the saved list may
     * be out of date (rebuilt since, with a new checksum), so the list is
     * fetched first; if that fails, the saved entry is tried.
     */
    private suspend fun confirmed(dictionary: AvailableDictionary): AvailableDictionary {
        if (!_list.value.fromCache) return dictionary
        setState(dictionary.pair, DownloadState.Running(0, dictionary.downloadBytes.toLong()))
        refresh()
        return _list.value.available?.firstOrNull { it.pair == dictionary.pair } ?: dictionary
    }

    /** Waits until the current download of `pair` (if any) has finished, either way. */
    suspend fun awaitDownload(pair: String) {
        synchronized(jobs) { jobs[pair] }?.join()
    }

    private suspend fun run(dictionary: AvailableDictionary) {
        val pair = dictionary.pair
        val total = dictionary.downloadBytes.toLong()
        setState(pair, DownloadState.Running(0, total))
        val target = File(cacheDir, "$pair.sqlite.download")
        // A partial download under the name used before xz (2026-12-07).
        File(cacheDir, "$pair.sqlite.gz.download").delete()
        try {
            withContext(Dispatchers.IO) {
                fetcher.download(dictionary.url, target) { bytes ->
                    ensureActive()
                    setState(pair, DownloadState.Running(bytes, total))
                }
            }
            files.install(target, dictionary.sha256, pair)
            target.delete()
            setState(pair, null)
            refresh()
        } catch (e: Exception) {
            // Delete before reporting, so nothing half-downloaded is left once the state says so.
            target.delete()
            if (e is kotlinx.coroutines.CancellationException) {
                setState(pair, null)
                throw e
            }
            setState(pair, DownloadState.Failed(describe(e)))
        }
    }

    fun cancel(pair: String) {
        // The job stays in the map until it ends, so a new download waits for it.
        synchronized(jobs) { jobs[pair]?.cancel() }
        setState(pair, null)
    }

    suspend fun remove(pair: String) {
        files.remove(pair)
        refresh()
    }

    private fun setState(pair: String, state: DownloadState?) =
        _downloads.update { if (state == null) it - pair else it + (pair to state) }
}

/** The largest web page fetched as an article. */
private const val MAX_PAGE_BYTES = 20L * 1024 * 1024

/**
 * [Fetcher] with OkHttp. Android's own `HttpURLConnection` tries a server's
 * addresses one after another, so a broken IPv6 route on a phone's network
 * cost many seconds before IPv4 was tried; OkHttp tries both at once and uses
 * the first that answers ("fast fallback"). It also follows redirects between
 * http and https, which GitHub's downloads and some article links need.
 */
class HttpFetcher : Fetcher {
    override fun text(url: String): String = call(url).use { it.body.string() }

    override fun page(url: String): FetchedPage = call(url).use { response ->
        // An article is far smaller; a link to a video or an archive must not fill the memory.
        val source = response.body.source()
        if (source.request(MAX_PAGE_BYTES + 1)) error(AppText.get(R.string.page_too_large))
        FetchedPage(source.readByteArray(), response.header("Content-Type"))
    }

    override fun download(url: String, target: File, progress: (Long) -> Unit) {
        call(url).use { response ->
            response.body.byteStream().use { input ->
                target.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    var written = 0L
                    var lastReport = 0L
                    while (true) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        output.write(buffer, 0, read)
                        written += read
                        // Report every 256 KB, not every buffer, to keep the UI calm.
                        if (written - lastReport >= 256 * 1024) {
                            progress(written)
                            lastReport = written
                        }
                    }
                    progress(written)
                }
            }
        }
    }

    private fun call(url: String): Response {
        val request = Request.Builder()
            .url(url)
            // Some sites refuse a library's default agent. A generic one, nothing about the user.
            .header("User-Agent", "Mozilla/5.0 (Linux; Android) Allreads")
            .build()
        val response = client.newCall(request).execute()
        if (!response.isSuccessful) {
            response.close()
            throw IOException("The server answered ${response.code}")
        }
        return response
    }

    private companion object {
        /** One client for the app, so connections and their pool are shared. */
        val client: OkHttpClient by lazy {
            OkHttpClient.Builder()
                .connectTimeout(15, TimeUnit.SECONDS)
                // Wikisource builds an EPUB when asked, which can take a while for a long book.
                .readTimeout(60, TimeUnit.SECONDS)
                .fastFallback(true)
                .build()
        }
    }
}
