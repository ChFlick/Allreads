package io.github.chflick.allreads.ui.words

import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.chflick.allreads.anki.AnkiAccess
import io.github.chflick.allreads.anki.AnkiBridge
import io.github.chflick.allreads.anki.AnkiDeck
import io.github.chflick.allreads.anki.DeckImport
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.ui.describe
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.ImportGroup
import uniffi.allreads_ffi.ImportRow
import uniffi.allreads_ffi.ImportOptions
import uniffi.allreads_ffi.ImportStatus
import uniffi.allreads_ffi.ImportSummary
import uniffi.allreads_ffi.WordStatus

/** The fields picked in one group: which holds the word (null: skip the group) and the meaning. */
data class FieldChoice(val word: Int? = null, val meaning: Int? = null)

/** A sample note: the raw word field, what the import would make of it, and its meaning. */
data class Sample(val raw: String, val word: String?, val meaning: String? = null)

data class AnkiImportState(
    val access: AnkiAccess? = null,
    val decks: List<AnkiDeck> = emptyList(),
    val languages: List<String> = emptyList(),
    val language: String? = null,
    /** The badge imported words get, e.g. "Anki · French vocabulary". */
    val source: String? = null,
    /** From Anki (AnkiDroid or .apkg): the words have cards there already. */
    val fromAnki: Boolean = false,
    val groups: List<ImportGroup> = emptyList(),
    val choices: List<FieldChoice> = emptyList(),
    /** Samples per group, for its chosen word field. */
    val samples: Map<Int, List<Sample>> = emptyMap(),
    val followReviews: Boolean = false,
    val level: WordStatus = WordStatus.WellKnown,
    /** Whether the words' forms take their level in the reader ("lire" colours "lisait"). */
    val formsFollow: Boolean = true,
    /** Words saved before take the import's level and meaning (redoing an import). */
    val replace: Boolean = false,
    /** How many words "Remove the words it added" took back, once done. */
    val removed: Int? = null,
    val reading: Boolean = false,
    val importing: Boolean = false,
    val summary: ImportSummary? = null,
    val error: String? = null,
) {
    /** Whether the notes carry review progress (AnkiDroid, .apkg), so "follow Anki" makes sense. */
    val hasProgress: Boolean get() = groups.any { group -> group.notes.any { it.progress != null } }
    val noteCount: Int get() = groups.zip(choices).filter { it.second.word != null }.sumOf { it.first.notes.size }
    val canImport: Boolean get() = language != null && noteCount > 0 && !importing && summary == null
}

/**
 * The "Import from Anki" screen: read an AnkiDroid deck or a file, pick the
 * word and meaning fields per note type, choose how statuses are set, import.
 * Cleaning words and the status rules happen in the core.
 */
class AnkiImportViewModel(
    private val repository: Repository,
    private val anki: AnkiBridge,
    language: String?,
    private val cacheDir: File,
    /** The switch in Settings, as the checkbox's starting value. */
    formsFollow: Boolean = true,
) : ViewModel() {
    private val _state = MutableStateFlow(AnkiImportState(language = language, formsFollow = formsFollow))
    val state: StateFlow<AnkiImportState> = _state.asStateFlow()

    /** The deck or file being read; a newer pick cancels it, so its result never lands. */
    private var readJob: Job? = null

    /** The samples being cleaned; a newer field or language choice cancels it. */
    private var samplesJob: Job? = null

    init {
        viewModelScope.launch {
            val access = withContext(Dispatchers.IO) { anki.access() }
            val decks = if (access == AnkiAccess.Connected) {
                runCatching { withContext(Dispatchers.IO) { anki.decks() } }.getOrDefault(emptyList())
            } else {
                emptyList()
            }
            val languages = runCatching { repository.languageCodes() }.getOrDefault(emptyList())
            _state.update {
                it.copy(access = access, decks = decks, languages = languages, language = it.language ?: languages.firstOrNull())
            }
        }
    }

    fun chooseLanguage(code: String) {
        _state.update { it.copy(language = code) }
        guessFields()
    }

    /** Whether the fields were picked by hand; until then a new guess may replace them. */
    private var picked = false

    /**
     * Picks each group's word and meaning field as the core guesses them
     * (not an "Index" or a sentence field), unless the user already chose.
     */
    private fun guessFields() {
        val state = _state.value
        val language = state.language
        if (language == null || picked || state.groups.isEmpty()) {
            refreshSamples()
            return
        }
        viewModelScope.launch {
            // The first notes are enough to judge a field, and far less to send to the core.
            val choices = state.groups.map { group ->
                runCatching { repository.guessImportFields(language, group.copy(notes = group.notes.take(50))) }
                    .map { FieldChoice(word = it.word?.toInt(), meaning = it.meaning?.toInt()) }
                    .getOrDefault(FieldChoice())
            }
            if (picked) return@launch
            _state.update { if (it.groups == state.groups) it.copy(choices = choices) else it }
            refreshSamples()
        }
    }

    /** Reads an AnkiDroid deck (subdecks included). */
    fun readDeck(deck: AnkiDeck) = read {
        Loaded(AppText.get(R.string.anki_2, deck.name), fromAnki = true, withContext(Dispatchers.IO) { DeckImport(anki).read(deck.name) })
    }

    /** Reads a picked file: an `.apkg` deck, or a text/CSV export. */
    fun readFile(resolver: ContentResolver, uri: Uri) = read {
        val copy = File(cacheDir, "import-${System.currentTimeMillis()}")
        try {
            // The provider may be remote (a cloud drive): ask it off the main thread.
            val (name, isDeck) = withContext(Dispatchers.IO) {
                val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null } ?: "import.txt"
                resolver.openInputStream(uri).use { input ->
                    requireNotNull(input) { AppText.get(R.string.the_file_could_not_be) }
                    copy.outputStream().use { input.copyTo(it) }
                }
                // A deck by its name, or by its content (a zip) when the name lacks the extension.
                val byName = name.lowercase().let { it.endsWith(".apkg") || it.endsWith(".colpkg") }
                name to (byName || startsLikeZip(copy))
            }
            val label = if (isDeck) AppText.get(R.string.anki_2, name.substringBeforeLast('.')) else AppText.get(R.string.file, name)
            Loaded(label, fromAnki = isDeck, repository.readImportFile(copy.absolutePath, name))
        } finally {
            // Also when the screen closes mid-read, so the copy never stays in the cache.
            withContext(NonCancellable + Dispatchers.IO) { copy.delete() }
        }
    }

    /** What a read found: the badge, whether it came from Anki, and the groups. */
    private data class Loaded(val source: String, val fromAnki: Boolean, val groups: List<ImportGroup>)

    private fun startsLikeZip(file: File): Boolean {
        val start = ByteArray(4)
        val read = file.inputStream().use { it.read(start) }
        return read == 4 && start.contentEquals(byteArrayOf(0x50, 0x4B, 0x03, 0x04))
    }

    private fun read(load: suspend () -> Loaded) {
        _state.update { it.copy(reading = true, error = null, summary = null, removed = null) }
        readJob?.cancel()
        readJob = viewModelScope.launch {
            val result = runCatching { load() }
            // Cancelled by a newer pick: that one owns the state now.
            if (!isActive) return@launch
            _state.update { state ->
                result.fold(
                    { (source, fromAnki, groups) ->
                        state.copy(
                            reading = false,
                            source = source,
                            fromAnki = fromAnki,
                            groups = groups,
                            choices = groups.map { FieldChoice() },
                            samples = emptyMap(),
                            followReviews = groups.any { g -> g.notes.any { it.progress != null } },
                            error = if (groups.isEmpty()) AppText.get(R.string.no_notes_found_there) else null,
                        )
                    },
                    { state.copy(reading = false, error = describe(it)) },
                )
            }
            picked = false
            guessFields()
        }
    }

    fun chooseWordField(group: Int, field: Int?) {
        picked = true
        updateChoice(group) { it.copy(word = field) }
        refreshSamples()
    }

    fun chooseMeaningField(group: Int, field: Int?) {
        picked = true
        updateChoice(group) { it.copy(meaning = field) }
        refreshSamples()
    }

    fun setReplace(on: Boolean) = _state.update { it.copy(replace = on) }

    fun followReviews(on: Boolean) = _state.update { it.copy(followReviews = on) }

    fun chooseLevel(status: WordStatus) = _state.update { it.copy(level = status, followReviews = false) }

    fun setFormsFollow(on: Boolean) = _state.update { it.copy(formsFollow = on) }

    private fun updateChoice(group: Int, change: (FieldChoice) -> FieldChoice) = _state.update { state ->
        state.copy(choices = state.choices.mapIndexed { i, choice -> if (i == group) change(choice) else choice })
    }

    /** Cleans the first three notes of each group's chosen word field, as the import would. */
    private fun refreshSamples() {
        val state = _state.value
        val language = state.language ?: return
        samplesJob?.cancel()
        samplesJob = viewModelScope.launch {
            val samples = state.groups.zip(state.choices).mapIndexedNotNull { index, (group, choice) ->
                val field = choice.word ?: return@mapIndexedNotNull null
                index to group.notes.take(3).map { note ->
                    val raw = note.fields.getOrElse(field) { "" }
                    val meaning = choice.meaning?.let { note.fields.getOrNull(it) }?.let { runCatching { repository.cleanImportMeaning(it) }.getOrNull() }
                    Sample(raw, runCatching { repository.cleanImportWord(language, raw) }.getOrNull(), meaning)
                }
            }.toMap()
            // Cancelled by a newer choice: its samples are the ones to show.
            if (!isActive) return@launch
            _state.update { it.copy(samples = samples) }
        }
    }

    fun import() {
        val state = _state.value
        val language = state.language ?: return
        val rows = state.groups.zip(state.choices).flatMap { (group, choice) ->
            val word = choice.word ?: return@flatMap emptyList()
            group.notes.map { note ->
                ImportRow(
                    word = note.fields.getOrElse(word) { "" },
                    meaning = choice.meaning?.let { note.fields.getOrNull(it) },
                    progress = note.progress,
                )
            }
        }
        val status = if (state.followReviews && state.hasProgress) ImportStatus.FollowReviews else ImportStatus.Fixed(state.level)
        _state.update { it.copy(importing = true, error = null) }
        viewModelScope.launch {
            val result = runCatching {
                repository.importWords(
                    language,
                    state.source ?: AppText.get(R.string.import_label),
                    rows,
                    status,
                    ImportOptions(fromAnki = state.fromAnki, formsFollow = state.formsFollow, replace = state.replace),
                )
            }
            _state.update {
                it.copy(importing = false, summary = result.getOrNull(), error = result.exceptionOrNull()?.let(::describe))
            }
        }
    }

    /** Takes back the words this import added (words saved before keep their level). */
    fun removeImported() {
        val state = _state.value
        val language = state.language ?: return
        val source = state.source ?: AppText.get(R.string.import_label)
        viewModelScope.launch {
            val result = runCatching { repository.removeImported(language, source) }
            _state.update {
                it.copy(removed = result.getOrNull()?.toInt(), error = result.exceptionOrNull()?.let(::describe))
            }
        }
    }
}
