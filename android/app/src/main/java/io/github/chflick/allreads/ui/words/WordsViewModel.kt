package io.github.chflick.allreads.ui.words


import kotlinx.coroutines.ensureActive
import uniffi.allreads_ffi.SavedCard
import io.github.chflick.allreads.data.WordSort
import io.github.chflick.allreads.data.SettingsStore
import androidx.annotation.StringRes
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.allreads_ffi.SavedTerm
import uniffi.allreads_ffi.raisedStatus
import io.github.chflick.allreads.ui.reader.WordFields
import uniffi.allreads_ffi.FormCheck
import uniffi.allreads_ffi.ImportSourceCount
import io.github.chflick.allreads.ui.theme.longLabel
import uniffi.allreads_ffi.WordProgress
import uniffi.allreads_ffi.TermInput
import uniffi.allreads_ffi.WordStatus
import uniffi.allreads_ffi.WordArrangement
import uniffi.allreads_ffi.WordView
import uniffi.allreads_ffi.arrangeSavedWords
import io.github.chflick.allreads.ui.coreName
import kotlinx.coroutines.Job
import uniffi.allreads_ffi.WordFilter as CoreWordFilter
import uniffi.allreads_ffi.WordSort as CoreWordSort
import uniffi.allreads_ffi.WordSource as CoreWordSource

/** Which saved words the list shows. */
enum class WordFilter(@StringRes private val labelId: Int) {
    All(R.string.all), Learning(R.string.learning), Known(R.string.known_2), Ignored(R.string.ignored);

    val label: String get() = AppText.get(labelId)
}

data class WordsState(
    val languages: List<String> = emptyList(),
    val language: String? = null,
    val terms: List<SavedTerm> = emptyList(),
    /** True until the language's words have been read once, so an empty list is not taken for "no words". */
    val loading: Boolean = false,
    val query: String = "",
    /** The status tab; the screen opens on Learning (see `WordsViewModel`). */
    val filter: WordFilter = WordFilter.All,
    val sort: WordSort = WordSort.Recent,
    /** Only words still waiting to go to AnkiDroid. */
    val waitingOnly: Boolean = false,
    /** Only words in AnkiDroid with nothing waiting. */
    val inAnkiOnly: Boolean = false,
    /** Words saved by the reader, imported ones (Anki, a file, the vocabulary check), or both. */
    val source: WordSource = WordSource.All,
    val editing: SavedTerm? = null,
    /** The cards of the word in [editing], oldest first; read before the drawer opens. */
    val cards: List<SavedCard> = emptyList(),
    val message: String? = null,
    /** Known and learning words per day in this language, for the chart. */
    val progress: WordProgress = WordProgress(emptyList(), 0u),
    /** The last swipe, offered for undo. */
    val undo: WordUndo? = null,
    /** Saved words whose dictionary form differs from the dictionary's, by term key. */
    val formChecks: Map<String, FormCheck> = emptyMap(),
    /** Only the words in [formChecks] ("Check forms"). */
    val checkingForms: Boolean = false,
    /** Import sources offered by "Remove imported words…", while its dialog is open. */
    val importSources: List<ImportSourceCount>? = null,
    /**
     * The core's arrangement of the list, from the view model. It may lag a
     * keystroke behind; previews and tests leave it null and the list is
     * arranged from [terms] directly.
     */
    val arranged: WordArrangement? = null,
) {
    /** The search, filters and order, for the core. */
    val view: WordView
        get() = WordView(
            query = query,
            filter = CoreWordFilter.valueOf(coreName(filter)),
            source = CoreWordSource.valueOf(coreName(source)),
            sort = CoreWordSort.valueOf(coreName(sort)),
            waitingOnly = waitingOnly,
            inAnkiOnly = inAnkiOnly,
            onlyKeys = if (checkingForms) formChecks.keys.toList() else null,
        )

    /**
     * What the list shows, arranged by the core. A form the vocabulary check
     * marked ("lisait") is listed under its dictionary form ("lire"), not on
     * its own, unless a search looks for it.
     */
    private val arrangement: WordArrangement by lazy { arranged ?: arrangeSavedWords(terms, view) }

    /** How many marked forms each dictionary form holds, for "and 12 forms". */
    val formCounts: Map<String, Int> by lazy { arrangement.formCounts.mapValues { it.value.toInt() } }

    val learningCount: Int get() = count(WordFilter.Learning)
    val knownCount: Int get() = count(WordFilter.Known)

    /** How many words a filter chip would show, for its label. */
    fun count(filter: WordFilter): Int = with(arrangement.counts) {
        when (filter) {
            WordFilter.All -> all
            WordFilter.Learning -> learning
            WordFilter.Known -> known
            WordFilter.Ignored -> ignored
        }.toInt()
    }

    /** Words still waiting to go to AnkiDroid. */
    val waitingCount: Int get() = arrangement.counts.waiting.toInt()
    val inAnkiCount: Int get() = arrangement.counts.inAnki.toInt()

    /** Words imported from Anki, a file or the vocabulary check. */
    val importedCount: Int get() = arrangement.counts.imported.toInt()

    /** Words the reader saved. */
    val mineCount: Int get() = arrangement.counts.mine.toInt()

    /** True when something narrows the list beyond the language. */
    val narrowed: Boolean get() = query.isNotBlank() || filter != WordFilter.All || waitingOnly || inAnkiOnly || source != WordSource.All || checkingForms

    /** How many filters from the Filters sheet are set (the status tab and the search not counted). */
    val sheetFilters: Int get() = listOf(waitingOnly || inAnkiOnly, source != WordSource.All).count { it }

    /** The terms matching the filters and search (by key or translation), in the chosen order. */
    val visible: List<SavedTerm> by lazy {
        val byId = terms.associateBy { it.id }
        arrangement.ids.mapNotNull { byId[it] }
    }
}

/** The Mine and Imported chips: one, the other, or (neither chosen) both. */
enum class WordSource { All, Mine, Imported }

/** The Filters sheet's AnkiDroid choice. */
enum class AnkiFilter { All, Waiting, InAnki }

/** PRD F17: the word list, with search and a filter by status and language. */
class WordsViewModel(
    private val repository: Repository,
    /** Pushes saved changes to AnkiDroid, then runs what it is given. */
    private val syncAnki: (onDone: suspend () -> Unit) -> Unit = {},
    /** Remembers the chosen order; null in previews. */
    private val settings: SettingsStore? = null,
) : ViewModel() {
    // Opens on Learning: the words being worked on.
    private val _state = MutableStateFlow(
        WordsState(sort = settings?.settings?.value?.wordSort ?: WordSort.Recent, filter = WordFilter.Learning, loading = true),
    )
    val state: StateFlow<WordsState> = _state.asStateFlow()

    init {
        viewModelScope.launch {
            // The languages of the books and of saved words (not every preset the
            // app knows), the most recently read first; all before anything is imported.
            val used = runCatching { repository.wordLanguageCodes() }.getOrDefault(emptyList())
            val languages = used.sorted().ifEmpty { runCatching { repository.languageCodes() }.getOrDefault(emptyList()) }
            val recent = used.firstOrNull()
            val language = recent ?: languages.firstOrNull()
            _state.update { it.copy(languages = languages, language = language, loading = language != null) }
            refresh()
        }
    }

    fun refresh() {
        val language = _state.value.language ?: return
        viewModelScope.launch {
            // Without an AnkiDroid deck chosen every word waits, which says
            // nothing; the Waiting filter and badge are only for Anki users.
            val ankiInUse = runCatching { repository.ankiDeckId() != null }.getOrDefault(false)
            runCatching { repository.listTerms(language) }
                .map { terms -> if (ankiInUse) terms else terms.map { it.copy(waitingForAnki = false) } }
                .onSuccess { terms ->
                    // Arranged before they're shown, so the list never sorts thousands of words itself.
                    val view = _state.value.copy(
                        waitingOnly = _state.value.waitingOnly && ankiInUse,
                        inAnkiOnly = _state.value.inAnkiOnly && ankiInUse,
                    ).view
                    val arranged = runCatching { repository.arrangeWords(language, view) }.getOrNull()
                    _state.update {
                        if (it.language != language) return@update it
                        val next = it.copy(terms = terms, loading = false, waitingOnly = it.waitingOnly && ankiInUse, inAnkiOnly = it.inAnkiOnly && ankiInUse)
                        // The view may have changed meanwhile (typing): an arrangement for
                        // another view would show the wrong words, so the next one is awaited.
                        next.copy(arranged = arranged?.takeIf { next.view == view })
                    }
                    if (_state.value.arranged == null) arrange()
                }
                .onFailure { e -> _state.update { it.copy(message = describe(e), loading = false) } }
            runCatching { repository.wordProgress(language) }.onSuccess { progress ->
                _state.update { if (it.language == language) it.copy(progress = progress) else it }
            }
            // Wrong dictionary forms to offer fixes for; none without a dictionary.
            val checks = runCatching { repository.dictionaryFormChecks(language) }.getOrDefault(emptyList())
            _state.update { state ->
                // A later language switch owns the state now.
                if (state.language != language) return@update state
                val byKey = checks.associateBy { it.termKey }
                state.copy(formChecks = byKey, checkingForms = state.checkingForms && byKey.isNotEmpty())
            }
            arrange()
        }
    }

    private var arrangeJob: Job? = null

    /** Asks the core to arrange the words `listTerms` listed last for the current view. */
    private fun arrange() {
        val state = _state.value
        val language = state.language ?: return
        val view = state.view
        arrangeJob?.cancel()
        arrangeJob = viewModelScope.launch {
            val arranged = runCatching { repository.arrangeWords(language, view) }.getOrNull() ?: return@launch
            _state.update { if (it.language == language && it.view == view) it.copy(arranged = arranged) else it }
        }
    }

    /** Changes the view, then arranges the list for it. */
    private fun changeView(change: (WordsState) -> WordsState) {
        _state.update(change)
        arrange()
    }

    fun chooseLanguage(code: String) {
        _state.update { it.copy(language = code, terms = emptyList(), loading = true, arranged = null, formChecks = emptyMap(), checkingForms = false) }
        refresh()
    }

    fun toggleCheckingForms() = changeView { it.copy(checkingForms = !it.checkingForms) }

    /** Takes the dictionary's form for a word in "Check forms" (or clears it when the word is its own). */
    fun useDictionaryForm(check: FormCheck) {
        val language = _state.value.language ?: return
        viewModelScope.launch {
            runCatching { repository.setDictionaryForm(language, check.termKey, check.suggested) }
                .onSuccess { syncAnki {} }
                .onFailure { e -> _state.update { it.copy(message = describe(e)) } }
            refresh()
        }
    }

    /** Opens "Remove imported words…" with the language's import sources. */
    fun showImportSources() {
        val language = _state.value.language ?: return
        viewModelScope.launch {
            val sources = runCatching { repository.importSources(language) }
            _state.update {
                it.copy(importSources = sources.getOrNull(), message = sources.exceptionOrNull()?.let(::describe))
            }
        }
    }

    fun closeImportSources() = _state.update { it.copy(importSources = null) }

    /** Removes the words imported from `source`, then reloads the list. */
    fun removeImported(source: String) {
        val language = _state.value.language ?: return
        _state.update { it.copy(importSources = null) }
        viewModelScope.launch {
            val result = runCatching { repository.removeImported(language, source).toInt() }
            _state.update { state ->
                state.copy(
                    message = result.fold(
                        { AppText.plural(R.plurals.words_removed, it, it) },
                        { describe(it) },
                    ),
                )
            }
            refresh()
        }
    }

    fun search(query: String) = changeView { it.copy(query = query) }

    fun filter(filter: WordFilter) = changeView { it.copy(filter = filter) }

    fun sort(sort: WordSort) {
        changeView { it.copy(sort = sort) }
        settings?.update { it.copy(wordSort = sort) }
    }

    /** Switches the "Waiting for AnkiDroid" filter on or off. */
    fun toggleWaiting() = changeView { it.copy(waitingOnly = !it.waitingOnly) }

    /** Shows only words saved in Allreads, only imported ones, or both. */
    fun chooseSource(source: WordSource) = changeView { it.copy(source = source) }

    /** Shows every word, only those waiting for AnkiDroid, or only those in it. */
    fun showAnki(filter: AnkiFilter) =
        changeView { it.copy(waitingOnly = filter == AnkiFilter.Waiting, inAnkiOnly = filter == AnkiFilter.InAnki) }

    /** Clears the Filters sheet's choices; the status tab and the search stay. */
    fun clearFilters() = changeView { it.copy(waitingOnly = false, inAnkiOnly = false, source = WordSource.All) }

    private var editJob: Job? = null

    /** Opens a word in the drawer, with its cards, or closes the drawer (null). */
    fun edit(term: SavedTerm?) {
        editJob?.cancel()
        if (term == null) {
            _state.update { it.copy(editing = null, cards = emptyList()) }
            return
        }
        editJob = viewModelScope.launch {
            val cards = runCatching { repository.cardsForTerm(term.id) }.getOrDefault(emptyList())
            ensureActive()
            _state.update { it.copy(editing = term, cards = cards) }
        }
    }

    /** Changes one of the edited word's cards. */
    fun updateCard(term: SavedTerm, card: SavedCard, meaning: String, notes: String) = changeCards(term) {
        repository.updateCard(card.id, with(repository) { card.asInput(meaning = meaning, notes = notes) })
    }

    fun deleteCard(term: SavedTerm, card: SavedCard) = changeCards(term) { repository.deleteCard(card.id) }

    /** Changes a word's cards, then shows them, and once more when AnkiDroid has them. */
    private fun changeCards(term: SavedTerm, change: suspend () -> Unit) {
        viewModelScope.launch {
            val result = runCatching { change() }
            result.onFailure { e -> _state.update { it.copy(message = describe(e)) } }
            showCards(term)
            refresh()
            if (result.isSuccess) syncAnki { showCards(term) }
        }
    }

    private suspend fun showCards(term: SavedTerm) {
        val cards = runCatching { repository.cardsForTerm(term.id) }.getOrNull() ?: return
        _state.update { if (it.editing?.id == term.id) it.copy(cards = cards) else it }
    }

    /**
     * Saves the word drawer's fields (level, meaning, dictionary form); New
     * forgets the word. The notes of a word with cards are edited on the cards,
     * so they are left alone here; a word without one gets a card for them.
     */
    fun saveFields(term: SavedTerm, fields: WordFields, close: Boolean) {
        val status = fields.status
        val notes = fields.notes.takeIf { _state.value.cards.isEmpty() && it.isNotBlank() }
        viewModelScope.launch {
            val result = runCatching {
                if (status == WordStatus.New) {
                    repository.forgetTerm(term.languageCode, term.displayText)
                } else {
                    repository.saveTerm(
                        TermInput(
                            languageCode = term.languageCode,
                            text = term.displayText,
                            status = status,
                            translation = fields.translation.trim(),
                            lemma = fields.lemma.trim().ifEmpty { null },
                            firstCard = null,
                            notes = notes,
                        ),
                    )
                }
            }
            _state.update { state ->
                state.copy(
                    editing = if (close || status == WordStatus.New) null else state.editing,
                    message = result.exceptionOrNull()?.let(::describe) ?: state.message,
                    undo = if (status == WordStatus.New && result.getOrNull() == true) {
                        WordUndo(AppText.get(R.string.word_forgotten, term.displayText), term, forgotten = true)
                    } else {
                        state.undo
                    },
                )
            }
            // A card made for the notes shows at once.
            if (notes != null && result.isSuccess) showCards(term)
            refresh()
            if (result.isSuccess) syncAnki {}
        }
    }

    /** Shows a message from the screen, e.g. that no voice could say the word. */
    fun say(message: String) = _state.update { it.copy(message = message) }

    fun messageShown() = _state.update { it.copy(message = null) }

    /** A swipe to the left: one level up, 5 becomes known, as the reader's double tap. */
    fun raise(term: SavedTerm) {
        val next = raisedStatus(term.status) ?: return
        viewModelScope.launch {
            val result = runCatching { repository.setTermStatus(term.languageCode, term.termKey, next) }
            _state.update {
                it.copy(
                    undo = result.getOrNull()?.let { before -> WordUndo(AppText.get(R.string.word_level_change, term.displayText, next.longLabel().lowercase()), term.copy(status = before), forgotten = false) },
                    message = result.exceptionOrNull()?.let(::describe),
                )
            }
            refresh()
            syncAnki {}
        }
    }

    /** A swipe to the right: the word is forgotten (its Anki card is suspended after the Undo window), with Undo. */
    fun forget(term: SavedTerm) {
        viewModelScope.launch {
            val result = runCatching { repository.forgetTerm(term.languageCode, term.termKey) }
            _state.update {
                it.copy(
                    undo = WordUndo(AppText.get(R.string.word_forgotten, term.displayText), term, forgotten = true).takeIf { result.isSuccess },
                    message = result.exceptionOrNull()?.let(::describe),
                )
            }
            refresh()
        }
    }

    fun undoShown() = _state.update { it.copy(undo = null) }

    /** Puts a swiped word back as it was: its level, or the whole word after a forget. */
    fun undo(undo: WordUndo) {
        val term = undo.term
        viewModelScope.launch {
            runCatching {
                if (undo.forgotten) {
                    // The core kept the whole word: sentence, import badge and card.
                    repository.undoForget(term.languageCode, term.termKey)
                } else {
                    repository.setTermStatus(term.languageCode, term.termKey, term.status)
                }
            }.onFailure { e -> _state.update { it.copy(message = describe(e)) } }
            refresh()
            syncAnki {}
        }
    }
}

/** What a swipe did, for the Undo snackbar: the word as it was before. */
data class WordUndo(val message: String, val term: SavedTerm, val forgotten: Boolean)
