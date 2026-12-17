package io.github.chflick.allreads.ui.reader

import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.SpeechEngine
import io.github.chflick.allreads.ui.AppText
import uniffi.allreads_ffi.CardInput
import uniffi.allreads_ffi.MarkedKnown
import uniffi.allreads_ffi.SavedCard
import uniffi.allreads_ffi.TextSpan
import uniffi.allreads_ffi.raisedStatus
import uniffi.allreads_ffi.PhraseSuggestion
import io.github.chflick.allreads.data.DownloadState
import uniffi.allreads_ffi.DictionaryLookup
import uniffi.allreads_ffi.AvailableDictionary
import io.github.chflick.allreads.speech.SpeakResult
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.reader.ReaderRow
import io.github.chflick.allreads.reader.dictionaryLink
import io.github.chflick.allreads.reader.readerRows
import io.github.chflick.allreads.ui.NO_DEEPL_KEY
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.BookSummary
import uniffi.allreads_ffi.SavedTerm
import uniffi.allreads_ffi.TermInput
import uniffi.allreads_ffi.WordStatus
import uniffi.allreads_ffi.ExplainKind
import uniffi.allreads_ffi.Explanation
import uniffi.allreads_ffi.BookDifficulty

/** A sentence's translation, as shown under it. */
sealed interface SentenceTranslation {
    data object Loading : SentenceTranslation
    data class Shown(val text: String) : SentenceTranslation
    data class Failed(val message: String) : SentenceTranslation
}

/** The word in the drawer, with what the drawer shows. */
data class SelectedWord(
    val text: String,
    val sentence: String,
    /** The [ReaderRow.key] of the sentence, to find its shown translation. */
    val rowKey: String,
    /** The sentence with the ones before and after it, for DeepL's context. */
    val context: String = sentence,
    val status: WordStatus,
    val saved: SavedTerm?,
    /** DeepL's in-context translation, when it has arrived. */
    val machineTranslation: String? = null,
    val translating: Boolean = false,
    val translationError: String? = null,
    val dictionaryUrl: String? = null,
    /** The offline dictionary's entry; `null` when no dictionary is installed for the language. */
    val dictionary: DictionaryLookup? = null,
    /** A dictionary that could be downloaded, when none is installed. */
    val dictionaryOffer: AvailableDictionary? = null,
    /** The word this one's level comes from, when it has none of its own ("lire" for "lisait"). */
    val follows: String? = null,
    /** True while the list of dictionaries is still being fetched, with none installed. */
    val lookingForDictionary: Boolean = false,
    /** True for a phrase of several words. */
    val isPhrase: Boolean = false,
    /** The word's cards, oldest first: the sentence it was met in, and the meanings it has elsewhere. */
    val cards: List<SavedCard> = emptyList(),
    /** Where the word stands in [sentence], found by the core as the Anki card marks it. */
    val marks: List<TextSpan> = emptyList(),
    /**
     * The saved dictionary form an unsaved form belongs to ("lire" for "lisait"):
     * its level is the family's, and [cards] are the family's cards.
     */
    val family: SavedTerm? = null,
    /** Dictionary phrases around a tapped word, e.g. "pierre précieuse", to save instead. */
    val phraseSuggestions: List<PhraseChoice> = emptyList(),
    /** "Explain" for this word or phrase, once asked. */
    val explanation: ExplainState? = null,
)

/** A word's level before and after a double tap. */
data class LevelChange(val text: String, val from: WordStatus, val to: WordStatus)

/** A dictionary phrase in the tapped word's sentence, and the tokens it covers in the row. */
data class PhraseChoice(val suggestion: PhraseSuggestion, val tokens: IntRange, val split: Boolean = false)

data class ReaderState(
    val book: BookSummary? = null,
    val chapterIndex: UInt = 0u,
    val chapterTitle: String? = null,
    /** Every chapter's title, for the table of contents; null for chapters without one. */
    val chapterTitles: List<String?> = emptyList(),
    val rows: List<ReaderRow> = emptyList(),
    /** The block to scroll to when a chapter opens (the saved position). */
    val startBlock: Int = 0,
    /** Translations shown under sentences, by [ReaderRow.key]. */
    val translations: Map<String, SentenceTranslation> = emptyMap(),
    /** "Explain" for whole sentences, by [ReaderRow.key], under their translation. */
    val explanations: Map<String, ExplainState> = emptyMap(),
    val selected: SelectedWord? = null,
    val message: String? = null,
    /** A level just raised by a double tap, offered for undo in a snackbar. */
    val levelChange: LevelChange? = null,
    /** A word just forgotten in the drawer, offered for undo. */
    val forgotten: String? = null,
    /** Words just marked known, offered for undo in a snackbar. */
    val markedKnown: MarkedKnown? = null,
    /** Each word's own level when the chapter was opened, for the chapter-end summary. */
    val openStatuses: Map<String, WordStatus> = emptyMap(),
    /** Each word's own level now (the core's `Chapter.word_statuses`). */
    val wordStatuses: Map<String, WordStatus> = emptyMap(),
    /** The chapter's share of new words, as the core counts it; null before it loads. */
    val chapterDifficulty: BookDifficulty? = null,
    /** Set when read-aloud found no voice for the book's language; the screen offers the TTS settings. */
    val noVoice: Boolean = false,
)

/**
 * The reader's state. One instance serves every book: [open] starts a fresh
 * session for each book opening, while a rotation keeps the current one.
 */
/** The utterance id for the word in the drawer. */
const val WORD_UTTERANCE = "word"

class ReaderViewModel(private val services: Services) : ViewModel() {
    private val repository = services.repository
    private val _state = MutableStateFlow(ReaderState())
    val state: StateFlow<ReaderState> = _state.asStateFlow()

    /** True when a key for "Explain" is saved, so its buttons are offered. */
    val explainAvailable: StateFlow<Boolean> = services.explainer.available

    private var bookId: Long = -1
    private var openId: Int = -1
    private var titles: List<String?> = emptyList()
    private var dictionaryTemplate: String = ""
    /** The book language's text-to-speech locale, e.g. `fr-FR`. */
    private var ttsLocale: String = ""

    /** What is being read aloud: a row key, [WORD_UTTERANCE], or `null`. */
    val speaking: StateFlow<String?> = services.speech.speaking

    /** Running dictionary downloads, so the drawer can show progress. */
    val dictionaryDownloads: StateFlow<Map<String, DownloadState>> = services.dictionaries.downloads
    private var openJob: Job? = null

    /** Reads the book aloud sentence after sentence; its state is null when not listening. */
    private val listener = ListeningPlayer(services.speech, viewModelScope, object : ListenSource {
        override fun sentences() = _state.value.rows.filter { it.sentence.isNotBlank() }
            .map { ListenItem(it.key, it.sentence, heading = it.headingLevel != null) }

        override suspend fun openNextChapter(): Boolean {
            val index = _state.value.chapterIndex + 1u
            if (index >= (_state.value.book?.chapterCount ?: 0u)) return false
            load(index, startBlock = 0)
            return _state.value.chapterIndex == index
        }

        override fun stopAtChapterEnd() = services.settings.settings.value.listenStopAtChapterEnd
        override fun localeTag() = ttsLocale
        override fun voiceName() = _state.value.book?.let { services.settings.settings.value.voices[it.languageCode] }
        override fun rate() = listeningRate(services.settings.settings.value)
        override fun pauseMillis() = (services.settings.settings.value.listenPause * 1000).toLong()
        override fun twice() = services.settings.settings.value.listenTwice

        override fun chapterAnnouncement(): String? {
            val state = _state.value
            if (state.rows.firstOrNull()?.headingLevel != null) return null
            val number = state.chapterIndex.toInt() + 1
            return state.chapterTitle?.takeIf { it.isNotBlank() }
                ?: chapterWord(state.book?.languageCode.orEmpty())?.let { "$it $number" }
        }

        override fun reached(key: String) {
            _state.value.rows.firstOrNull { it.key == key }?.let { savePosition(it.blockIndex) }
            services.speech.takeNotice()?.let { notice -> _state.update { it.copy(message = notice) } }
        }

        override fun ended(why: ListeningEnd) {
            services.speech.takeNotice()?.let { notice -> _state.update { it.copy(message = notice) } }
            when (why) {
                ListeningEnd.ChapterEnd -> _state.update { it.copy(message = AppText.get(R.string.listening_chapter_end)) }
                ListeningEnd.BookEnd -> _state.update { it.copy(message = AppText.get(R.string.listening_book_end)) }
                ListeningEnd.NoVoice -> _state.update { it.copy(noVoice = true) }
                ListeningEnd.Unavailable -> _state.update { it.copy(message = AppText.get(R.string.text_to_speech_is_not)) }
            }
        }
    })

    /** Listening: the sentence being read and whether it plays; null when off. */
    val listening: StateFlow<ListeningState?> = listener.state

    /** Starts listening at a row (the first one on screen, or the one chosen with "Read from here"). */
    fun listenFrom(row: ReaderRow) {
        val wasListening = listener.state.value != null
        listener.play(row.key)
        if (!wasListening) noteCharacters(row)
    }

    /**
     * Online voices are paid per character and free tiers are small: when
     * listening starts with one, say how much of the chapter is left.
     */
    private fun noteCharacters(from: ReaderRow) {
        val settings = services.settings.settings.value
        if (settings.speechEngine == SpeechEngine.Phone || settings.listenWithPhone) return
        val rows = _state.value.rows
        val start = rows.indexOfFirst { it.key == from.key }.coerceAtLeast(0)
        val characters = rows.drop(start).sumOf { it.sentence.length }
        val rounded = if (characters >= 1000) (characters + 500) / 1000 * 1000 else characters
        val text = java.text.NumberFormat.getIntegerInstance().format(rounded)
        _state.update { it.copy(message = AppText.get(R.string.listening_characters, text, settings.speechEngine.label)) }
    }

    fun pauseListening() = listener.pause()
    fun resumeListening() = listener.resume()
    fun skipListening(by: Int) = listener.skip(by)
    fun stopListening() = listener.stop()

    fun setStopAtChapterEnd(stop: Boolean) = services.settings.update { it.copy(listenStopAtChapterEnd = stop) }

    fun setListenPause(seconds: Float) = services.settings.update { it.copy(listenPause = seconds) }

    fun setListenWithPhone(phone: Boolean) = services.settings.update { it.copy(listenWithPhone = phone) }

    fun setListenTwice(twice: Boolean) = services.settings.update { it.copy(listenTwice = twice) }

    fun repeatSentence() = listener.repeatSentence()

    /** The listening speed for this book: its own once changed in the bar, else the read-aloud speed. */
    fun listeningRate(settings: AppSettings): Float = settings.listenRates[bookId.toString()] ?: settings.speechRate

    /** Changes this book's listening speed; the next sentence uses it. */
    fun setSpeechRate(rate: Float) = services.settings.update {
        val clamped = rate.coerceIn(AppSettings.speechRates.start, AppSettings.speechRates.endInclusive)
        it.copy(listenRates = it.listenRates + (bookId.toString() to clamped))
    }
    private var selectJob: Job? = null

    /**
     * Opens a book at its saved position. `openId` identifies one opening of
     * the reader: calling again with the same id (after a rotation) does nothing.
     * Returns true when a new opening started.
     */
    fun open(bookId: Long, openId: Int): Boolean {
        if (this.bookId == bookId && this.openId == openId) return false
        this.bookId = bookId
        this.openId = openId
        openJob?.cancel()
        selectJob?.cancel()
        titles = emptyList()
        dictionaryTemplate = ""
        ttsLocale = ""
        listener.stop()
        services.speech.stop()
        _state.value = ReaderState()
        openJob = viewModelScope.launch {
            val book = repository.book(bookId)
            if (book == null) {
                _state.update { it.copy(message = AppText.get(R.string.this_book_is_no_longer)) }
                return@launch
            }
            titles = runCatching { repository.chapterTitles(bookId) }.getOrDefault(emptyList())
            val language = runCatching { repository.languageInfo(book.languageCode) }.getOrNull()
            dictionaryTemplate = language?.dictionaryUrl.orEmpty()
            ttsLocale = language?.ttsLocale?.ifBlank { null } ?: book.languageCode
            _state.update { it.copy(book = book, chapterTitles = titles) }
            load(book.chapterIndex, startBlock = book.paragraphIndex.toInt())
            // A book not counted yet (just imported, or a new dictionary) gets its
            // names and word forms in the background; the marks follow once done.
            if (runCatching { repository.ensureBookCounted(bookId) }.getOrDefault(false)) reloadStatuses()
        }
        return true
    }

    private suspend fun load(index: UInt, startBlock: Int) {
        runCatching { repository.openChapter(bookId, index) }
            .onSuccess { chapter ->
                _state.update {
                    it.copy(
                        chapterIndex = index,
                        chapterTitle = titles.getOrNull(index.toInt()),
                        rows = readerRows(chapter.blocks),
                        openStatuses = chapter.wordStatuses,
                        wordStatuses = chapter.wordStatuses,
                        chapterDifficulty = chapter.difficulty,
                        startBlock = startBlock,
                        translations = emptyMap(),
                        explanations = emptyMap(),
                    )
                }
            }
            .onFailure { e -> _state.update { it.copy(message = describe(e)) } }
    }

    fun nextChapter() = openChapter(_state.value.chapterIndex + 1u)

    fun previousChapter() {
        val index = _state.value.chapterIndex
        if (index > 0u) openChapter(index - 1u)
    }

    /** Opens chapter `index` at its start, e.g. from the table of contents. */
    fun openChapter(index: UInt) {
        val count = _state.value.book?.chapterCount ?: return
        if (index >= count) return
        viewModelScope.launch {
            load(index, startBlock = 0)
            savePosition(0)
        }
    }

    /** Remembers the first visible block, so reopening the book resumes there. */
    fun savePosition(block: Int) {
        val chapter = _state.value.chapterIndex
        viewModelScope.launch { runCatching { repository.savePosition(bookId, chapter, block.toUInt()) } }
    }

    /** Asks DeepL again for a sentence whose translation failed. */
    fun retryTranslation(row: ReaderRow) {
        _state.update { it.copy(translations = it.translations - row.key) }
        toggleTranslation(row)
    }

    /** Shows the sentence's translation under it, or hides it if shown. */
    fun toggleTranslation(row: ReaderRow) {
        val key = row.key
        if (_state.value.translations.containsKey(key)) {
            _state.update { it.copy(translations = it.translations - key, explanations = it.explanations - key) }
            return
        }
        _state.update { it.copy(translations = it.translations + (key to SentenceTranslation.Loading)) }
        viewModelScope.launch {
            val result = translate(row.sentence, context = null)
            val shown = result.fold(
                { SentenceTranslation.Shown(it) },
                { SentenceTranslation.Failed(it.message ?: describe(it)) },
            )
            _state.update { state ->
                if (state.translations.containsKey(key)) state.copy(translations = state.translations + (key to shown))
                else state
            }
        }
    }

    /** Running sentence explanations by row key, so asking again replaces the earlier request. */
    private val sentenceExplains = mutableMapOf<String, Job>()

    /** The running explanation of the word in the drawer. */
    private var wordExplain: Job? = null

    /** Explains a whole sentence, under its translation; [fresh] asks the model again. */
    fun explainSentence(row: ReaderRow, fresh: Boolean) {
        val key = row.key
        val language = _state.value.book?.languageCode ?: return
        _state.update { it.copy(explanations = it.explanations + (key to ExplainState.Loading)) }
        sentenceExplains.remove(key)?.cancel()
        sentenceExplains[key] = viewModelScope.launch {
            /** Shows [explain] under the sentence, unless it was hidden or another chapter opened meanwhile. */
            fun show(explain: ExplainState) = _state.update { state ->
                // Row keys repeat between chapters, so the sentence must match too.
                val stillShown = state.explanations.containsKey(key) &&
                    state.rows.any { it.key == key && it.sentence == row.sentence }
                if (!stillShown) return@update state
                state.copy(explanations = state.explanations + (key to explain))
            }
            val result = services.explainer.explain(
                ExplainKind.SENTENCE, row.sentence, row.sentence, contextAround(row), language, fresh,
            ) { partial -> show(ExplainState.Streaming(partial)) }
            show(result.toExplainState())
        }
    }

    /** Explains the word or phrase in the drawer; [fresh] asks the model again. */
    fun explainSelected(fresh: Boolean) {
        val word = _state.value.selected ?: return
        val language = _state.value.book?.languageCode ?: return
        _state.update { it.copy(selected = word.copy(explanation = ExplainState.Loading)) }
        wordExplain?.cancel()
        wordExplain = viewModelScope.launch {
            val kind = if (word.isPhrase) ExplainKind.PHRASE else ExplainKind.WORD
            /** Shows [explain] in the drawer, unless another word is open there now. */
            fun show(explain: ExplainState) = _state.update { state ->
                val current = state.selected?.takeIf { it.text == word.text && it.rowKey == word.rowKey } ?: return@update state
                state.copy(selected = current.copy(explanation = explain))
            }
            val result = services.explainer.explain(kind, word.text, word.sentence, word.context, language, fresh) { partial ->
                show(ExplainState.Streaming(partial))
            }
            show(result.toExplainState())
        }
    }

    private fun Result<Explanation>.toExplainState(): ExplainState =
        fold({ ExplainState.Shown(it) }, { ExplainState.Failed(describe(it)) })

    /** Opens the drawer for a tapped word, or for the saved phrase it is part of. */
    fun select(row: ReaderRow, tokenIndex: Int) {
        // The drawer opens: listening pauses, and stays paused when it closes.
        listener.pause()
        val token = row.content.tokens.getOrNull(tokenIndex) ?: return
        // A saved verb in two parts ("fängt … an"): the drawer shows the whole verb.
        row.content.splitTokens(tokenIndex)?.let {
            val phrase = token.phrase ?: return@let
            open(row, phrase.termKey, phrase.status, isPhrase = false) {}
            return
        }
        row.content.phraseRange(tokenIndex)?.let { phrase ->
            selectRange(row, phrase)
            return
        }
        open(row, token.text, token.status ?: WordStatus.New, isPhrase = false, follows = token.follows) { language ->
            suggestPhrases(row, tokenIndex, language)
        }
    }

    /** Opens the drawer for the words in `tokens` (a phrase), e.g. after a long-press and drag. */
    fun selectRange(row: ReaderRow, tokens: IntRange) {
        val words = tokens.filter { row.content.tokens[it].termKey != null }
        if (words.size <= 1) {
            words.firstOrNull()?.let { select(row, it) }
            return
        }
        // They found the gesture; the drawer's tip about it can go.
        phraseHintSeen()
        val status = row.content.tokens[tokens.first].phrase?.status ?: WordStatus.New
        open(row, row.content.textOf(tokens), status, isPhrase = true) {}
    }

    private fun open(
        row: ReaderRow,
        text: String,
        status: WordStatus,
        isPhrase: Boolean,
        follows: String? = null,
        more: suspend (language: String) -> Unit,
    ) {
        val language = _state.value.book?.languageCode ?: return
        // A newer tap wins: an older lookup that finishes later must not replace it.
        selectJob?.cancel()
        selectJob = viewModelScope.launch {
            val saved = runCatching { repository.findTerm(language, text) }.getOrNull()
            // An unsaved form coloured through its word belongs to that word's family.
            val family = follows?.takeIf { saved == null }?.let { lemma -> runCatching { repository.findTerm(language, lemma) }.getOrNull() }
            val owner = saved ?: family
            val cards = owner?.let { runCatching { repository.cardsInSentence(it.id, row.sentence) }.getOrNull() }.orEmpty()
            val marks = runCatching { repository.markWord(language, row.sentence, text) }.getOrNull().orEmpty()
            val selected = SelectedWord(
                text = text,
                sentence = row.sentence,
                rowKey = row.key,
                context = contextAround(row),
                status = saved?.status ?: status,
                saved = saved,
                dictionaryUrl = dictionaryLink(dictionaryTemplate, text),
                isPhrase = isPhrase,
                follows = follows.takeIf { saved == null },
                cards = cards,
                family = family,
                marks = marks,
            )
            _state.update { it.copy(selected = selected) }
            if (services.settings.settings.value.speakOnTap) speakWord()
            // Phrase suggestions come in on their own, so they don't hold back the translation.
            launch { more(language) }
            lookUpSelected(language, text)
            // Unsaved (or untranslated) words get DeepL's translation in context, and so does a
            // saved word met in a sentence it has no card for: its saved meaning may not fit here
            // ("lit" saved as "bed", read in "il lit un livre").
            val hasCardHere = cards.any { it.sentence.trim() == row.sentence.trim() }
            if (owner?.translation.isNullOrBlank() || (owner != null && !hasCardHere)) translateSelected()
        }
    }

    /**
     * The row's sentence with its neighbours, so DeepL sees who speaks in
     * "rigole Geoffroy." DeepL neither translates nor bills the context.
     */
    private fun contextAround(row: ReaderRow): String {
        val rows = _state.value.rows
        val index = rows.indexOfFirst { it.key == row.key }.takeIf { it >= 0 } ?: return row.sentence
        return listOfNotNull(rows.getOrNull(index - 1)?.sentence, row.sentence, rows.getOrNull(index + 1)?.sentence)
            .filter { it.isNotBlank() }
            .joinToString(" ")
    }

    /** Adds the dictionary's phrases around the tapped word to the drawer. */
    private suspend fun suggestPhrases(row: ReaderRow, tokenIndex: Int, language: String) {
        val wordTokens = row.content.wordIndexes
        val position = wordTokens.indexOf(tokenIndex).takeIf { it >= 0 } ?: return
        val words = wordTokens.map { row.content.tokens[it].text }
        val suggestions = runCatching {
            repository.phraseSuggestions(language, words, position.toUInt())
        }.getOrDefault(emptyList())
        val tokens = row.content.tokens
        // A separable verb around the word ("fängt … an" → anfangen) comes first.
        val split = runCatching {
            repository.splitVerbSuggestion(language, tokens.map { it.termKey }, tokens.map { it.text }, tokenIndex.toUInt())
        }.getOrNull()
        val choices = listOfNotNull(split?.let { PhraseChoice(it, it.firstWord.toInt()..it.lastWord.toInt(), split = true) }) +
            suggestions.map {
                PhraseChoice(it, wordTokens[it.firstWord.toInt()]..wordTokens[it.lastWord.toInt()])
            }
        val text = row.content.tokens[tokenIndex].text
        _state.update { state ->
            val current = state.selected?.takeIf { it.text == text } ?: return@update state
            state.copy(selected = current.copy(phraseSuggestions = choices))
        }
    }

    /** Switches the drawer from the tapped word to a suggested phrase. */
    fun choosePhrase(choice: PhraseChoice) {
        val rowKey = _state.value.selected?.rowKey ?: return
        val row = _state.value.rows.firstOrNull { it.key == rowKey } ?: return
        if (choice.split) {
            open(row, choice.suggestion.text, WordStatus.New, isPhrase = false) {}
            return
        }
        selectRange(row, choice.tokens)
    }

    /** Adds the offline dictionary's entry, or a download offer, to the drawer. */
    private suspend fun lookUpSelected(language: String, text: String) {
        val lookup = runCatching { repository.lookupWord(language, text) }.getOrNull()
        val dictionaries = services.dictionaries
        // A word missing from an installed dictionary gets no download offer.
        val installed = dictionaries.list.value.installed.any { it.pair == "$language-en" }
        val looking = lookup == null && !installed && dictionaries.list.value.available == null
        if (looking) {
            // Fetch the list in the background, so the tap's translation never waits on it.
            viewModelScope.launch {
                runCatching { dictionaries.ensureListed() }
                val offer = dictionaries.availableFor(language)
                _state.update { state ->
                    val current = state.selected?.takeIf { it.text == text && it.dictionary == null }
                        ?: return@update state
                    state.copy(selected = current.copy(dictionaryOffer = offer, lookingForDictionary = false))
                }
            }
        }
        val offer = if (lookup == null && !installed) dictionaries.availableFor(language) else null
        _state.update { state ->
            val current = state.selected?.takeIf { it.text == text } ?: return@update state
            state.copy(
                selected = current.copy(dictionary = lookup, dictionaryOffer = offer, lookingForDictionary = looking && offer == null),
            )
        }
    }

    /** Downloads the offered dictionary in the background; the drawer updates when it is installed. */
    fun downloadDictionary() {
        val offer = _state.value.selected?.dictionaryOffer ?: return
        services.dictionaries.download(offer)
        viewModelScope.launch {
            // Wait for this download to end, whether it worked or not.
            services.dictionaries.awaitDownload(offer.pair)
            if (services.dictionaries.list.value.installed.none { it.pair == offer.pair }) return@launch
            val word = _state.value.selected ?: return@launch
            val language = _state.value.book?.languageCode ?: return@launch
            lookUpSelected(language, word.text)
        }
    }

    /** Fetches DeepL's translation of the selected word, with its sentence as context. */
    fun translateSelected() {
        val word = _state.value.selected ?: return
        _state.update { it.copy(selected = word.copy(translating = true, translationError = null)) }
        viewModelScope.launch {
            // The dictionary's entry was added before this runs, when one is installed.
            // The core's common form: "coq" for a capitalised "Coq", so DeepL does not read it as a name.
            val text = _state.value.selected?.dictionary?.commonForm ?: word.text
            val result = translate(text, context = word.context)
            _state.update { state ->
                val current = state.selected?.takeIf { it.text == word.text } ?: return@update state
                state.copy(
                    selected = current.copy(
                        translating = false,
                        machineTranslation = result.getOrNull(),
                        translationError = result.exceptionOrNull()?.let { it.message ?: describe(it) },
                    ),
                )
            }
        }
    }

    private suspend fun translate(text: String, context: String?): Result<String> {
        val book = _state.value.book ?: return Result.failure(IllegalStateException(AppText.get(R.string.no_book)))
        // Decrypting goes through the Android Keystore, so keep it off the main thread.
        val key = withContext(Dispatchers.IO) { services.apiKeys.deeplKey() }
            ?: return Result.failure(IllegalStateException(NO_DEEPL_KEY))
        val target = services.settings.settings.value.nativeLanguage
        return runCatching { repository.translate(text, context, book.languageCode, target, key).text }
            .recoverCatching { throw IllegalStateException(describe(it)) }
    }

    fun dismissWord() = _state.update { it.copy(selected = null) }

    /**
     * Saves the selected word (or forgets it for New), then recolours the chapter.
     * A status chip saves with the drawer open; closing it saves late edits and closes.
     */
    fun saveWord(fields: WordFields, close: Boolean) {
        val (status, translation, notes, lemma) = fields
        val selected = _state.value.selected ?: return
        val state = _state.value
        val book = state.book ?: return
        val language = book.languageCode
        // The card reuses the sentence translation already on screen, so saving costs no quota.
        val sentenceTranslation = (state.translations[selected.rowKey] as? SentenceTranslation.Shown)?.text
        viewModelScope.launch {
            val result = runCatching {
                if (status == WordStatus.New) {
                    repository.forgetTerm(language, selected.text)
                } else {
                    repository.saveTermWithNotes(
                        TermInput(
                            languageCode = language,
                            // The core saves "Coq" at a sentence start as "coq" when the dictionary knows the common word.
                            text = selected.text,
                            status = status,
                            translation = translation.trim(),
                            lemma = lemma.trim().ifEmpty { null },
                            // Only used when the word has no card yet: the sentence it was met in.
                            firstCard = CardInput(
                                meaning = translation.trim(),
                                sentence = selected.sentence,
                                sentenceTranslation = sentenceTranslation.orEmpty(),
                                sourceBook = book.title,
                                sourceChapter = state.chapterTitle.orEmpty(),
                                notes = "",
                            ),
                        ),
                        notes,
                    )
                }
            }
            // Forgetting a saved word can be taken back, as in Words.
            val forgot = status == WordStatus.New && result.getOrNull() == true
            // A form saved on its own ("Only this form") leaves its family: the drawer
            // now shows it as the saved word, so its cards are its own.
            val split = (result.getOrNull() as? SavedTerm)?.takeIf { selected.saved == null && selected.family != null }
            val splitCards = split?.let { runCatching { repository.cardsInSentence(it.id, selected.sentence) }.getOrNull() }.orEmpty()
            _state.update { state ->
                val current = state.selected
                state.copy(
                    selected = when {
                        close -> null
                        split != null && current?.text == selected.text -> current.copy(saved = split, family = null, cards = splitCards)
                        else -> current
                    },
                    message = result.exceptionOrNull()?.let(::describe),
                    forgotten = if (forgot) selected.text else state.forgotten,
                )
            }
            reloadStatuses()
            if (result.isSuccess) services.syncAnki()
        }
    }

    /**
     * Sets the level of the family the drawer's form belongs to ("lire" for
     * "lisait"): the form and all the family's forms take it in the reader.
     */
    fun saveFamilyLevel(status: WordStatus) {
        val selected = _state.value.selected ?: return
        val family = selected.family ?: return
        val language = _state.value.book?.languageCode ?: return
        viewModelScope.launch {
            val result = runCatching { repository.setTermStatus(language, family.termKey, status) }
            _state.update { state ->
                val current = state.selected?.takeIf { it.text == selected.text } ?: return@update state
                state.copy(
                    selected = if (result.isSuccess) current.copy(status = status, family = family.copy(status = status)) else current,
                    message = result.exceptionOrNull()?.let(::describe),
                )
            }
            reloadStatuses()
            if (result.isSuccess) services.syncAnki { reloadCards() }
        }
    }

    /** Changes a card's notes, for a family's card shown on one of its forms. */
    fun saveCardNotes(card: SavedCard, notes: String) {
        val owner = _state.value.selected?.let { it.saved ?: it.family } ?: return
        viewModelScope.launch {
            val result = runCatching {
                repository.updateCard(card.id, with(repository) { card.asInput(notes = notes.trim()) })
                repository.cardsInSentence(owner.id, _state.value.selected?.sentence.orEmpty())
            }
            showCards(result)
        }
    }

    /**
     * Adds a card for the drawer's sentence, with `meaning`. The drawer then
     * shows that card; it is sent to AnkiDroid like any card added by hand.
     */
    fun addSentenceCard(meaning: String) {
        val state = _state.value
        val selected = state.selected ?: return
        val saved = selected.saved ?: selected.family ?: return
        val book = state.book ?: return
        val sentenceTranslation = (state.translations[selected.rowKey] as? SentenceTranslation.Shown)?.text.orEmpty()
        viewModelScope.launch {
            val result = runCatching {
                repository.addCard(
                    saved.id,
                    CardInput(
                        meaning = meaning.trim(),
                        sentence = selected.sentence,
                        sentenceTranslation = sentenceTranslation,
                        sourceBook = book.title,
                        sourceChapter = state.chapterTitle.orEmpty(),
                        notes = "",
                        // A card of the family made from this form: the note teaches the form.
                        form = if (selected.saved == null) selected.text else "",
                    ),
                )
                repository.cardsInSentence(saved.id, _state.value.selected?.sentence.orEmpty())
            }
            showCards(result)
        }
    }

    /** Changes a card's meaning, from the drawer's pencil. */
    fun saveCardMeaning(card: SavedCard, meaning: String) {
        val saved = _state.value.selected?.let { it.saved ?: it.family } ?: return
        viewModelScope.launch {
            val result = runCatching {
                repository.updateCard(card.id, with(repository) { card.asInput(meaning = meaning.trim()) })
                repository.cardsInSentence(saved.id, _state.value.selected?.sentence.orEmpty())
            }
            showCards(result)
        }
    }

    /** Shows the word's cards after a change, and syncs what was queued. */
    private fun showCards(result: Result<List<SavedCard>>) {
        _state.update { state ->
            val selected = state.selected
            state.copy(
                selected = if (selected != null && result.isSuccess) selected.copy(cards = result.getOrDefault(emptyList())) else selected,
                message = result.exceptionOrNull()?.let(::describe),
            )
        }
        if (result.isSuccess) services.syncAnki { reloadCards() }
    }

    /** Reads the drawer word's cards again, so their AnkiDroid state shows after a send. */
    private suspend fun reloadCards() {
        val saved = _state.value.selected?.let { it.saved ?: it.family } ?: return
        val cards = runCatching { repository.cardsInSentence(saved.id, _state.value.selected?.sentence.orEmpty()) }.getOrNull() ?: return
        _state.update { state ->
            val current = state.selected?.takeIf { (it.saved ?: it.family)?.id == saved.id } ?: return@update state
            state.copy(selected = current.copy(cards = cards))
        }
    }

    /** PRD F8: marks every new word from `fromBlock` to the chapter's end as known. */
    fun markRestKnown(fromBlock: Int) {
        viewModelScope.launch {
            val result = runCatching { repository.markRestKnown(bookId, _state.value.chapterIndex, fromBlock.toUInt()) }
            _state.update { state ->
                result.fold(
                    // Nothing to undo when no word was new.
                    { marked -> if (marked.termIds.isEmpty()) state.copy(message = AppText.get(R.string.no_new_words_left_in)) else state.copy(markedKnown = marked) },
                    { state.copy(message = describe(it)) },
                )
            }
            reloadStatuses()
        }
    }

    fun markedKnownShown() = _state.update { it.copy(markedKnown = null) }

    /**
     * A double tap on a learning word (or saved phrase) raises it one level,
     * from 5 to known, without opening the drawer. Other words, and forms whose
     * level comes from their word, open the drawer, as a single tap would.
     */
    fun raiseLevel(row: ReaderRow, tokenIndex: Int) {
        val token = row.content.tokens.getOrNull(tokenIndex) ?: return
        val phrase = row.content.phraseRange(tokenIndex)
        val text = phrase?.let { row.content.textOf(it) } ?: token.text
        // A form coloured through its word ("lisait" through "lire") has no level of
        // its own to raise: it opens the drawer, which says where the level comes from.
        val status = token.phrase?.status ?: token.status
        val raised = status?.takeIf { canRaise(row, tokenIndex) }?.let { raisedStatus(it) }
        if (raised == null) {
            select(row, tokenIndex)
            return
        }
        changeLevel(LevelChange(text, from = status, to = raised))
    }

    fun levelChangeShown() = _state.update { it.copy(levelChange = null) }

    fun forgottenShown() = _state.update { it.copy(forgotten = null) }

    /** Brings back a word forgotten in the drawer, with its meaning, card and (for the check) its forms. */
    fun undoForget(text: String) {
        val language = _state.value.book?.languageCode ?: return
        viewModelScope.launch {
            runCatching { repository.undoForget(language, text) }
                .onFailure { e -> _state.update { it.copy(message = describe(e)) } }
            reloadStatuses()
            services.syncAnki()
        }
    }

    fun undoLevelChange(change: LevelChange) = changeLevel(change.copy(from = change.to, to = change.from), offerUndo = false)

    /** Saves a word at a new level, keeping its translation, notes and card sentence. */
    private fun changeLevel(change: LevelChange, offerUndo: Boolean = true) {
        val language = _state.value.book?.languageCode ?: return
        viewModelScope.launch {
            val result = runCatching {
                repository.setTermStatus(language, change.text, change.to) ?: error(AppText.get(R.string.is_not_saved, change.text))
            }
            _state.update { state ->
                result.fold(
                    { if (offerUndo) state.copy(levelChange = change) else state },
                    { state.copy(message = describe(it)) },
                )
            }
            reloadStatuses()
            if (result.isSuccess) services.syncAnki()
        }
    }

    /** Puts the words from the last "mark the rest as known" back to new. */
    fun undoMarkKnown(marked: MarkedKnown) {
        viewModelScope.launch {
            val result = runCatching { repository.undoMarkKnown(marked.termIds) }
            result.exceptionOrNull()?.let { error -> _state.update { it.copy(message = describe(error)) } }
            reloadStatuses()
        }
    }

    /** The drawer's long-press tip was dismissed, or a phrase was selected: don't show it again. */
    fun phraseHintSeen() {
        if (!services.settings.settings.value.phraseHintSeen) services.settings.update { it.copy(phraseHintSeen = true) }
    }

    fun messageShown() = _state.update { it.copy(message = null) }

    fun noVoiceShown() = _state.update { it.copy(noVoice = false) }

    /** Reads a sentence aloud, or stops it if it is the one playing. */
    fun toggleSpeaking(row: ReaderRow) {
        listener.stop()
        if (speaking.value == row.key) {
            services.speech.stop()
        } else {
            speak(spokenText(row.sentence), row.key)
        }
    }

    /** Says the word in the drawer. */
    fun speakWord() {
        val word = _state.value.selected ?: return
        // The sentence goes along, so an online voice says the word as it sounds there.
        speak(word.saved?.displayText ?: word.text, WORD_UTTERANCE, context = word.sentence)
    }

    fun stopSpeaking() = services.speech.stop()

    private fun speak(text: String, id: String, context: String = "") {
        val book = _state.value.book ?: return
        val settings = services.settings.settings.value
        viewModelScope.launch {
            val result = services.speech.speak(
                text = text,
                localeTag = ttsLocale,
                voiceName = settings.voices[book.languageCode],
                rate = settings.speechRate,
                id = id,
                context = context,
            )
            // An online voice that could not speak fell back to the phone's: say why, once.
            services.speech.takeNotice()?.let { notice -> _state.update { it.copy(message = notice) } }
            when (result) {
                SpeakResult.Started -> Unit
                SpeakResult.NoVoice -> _state.update { it.copy(noVoice = true) }
                SpeakResult.Unavailable -> _state.update { it.copy(message = AppText.get(R.string.text_to_speech_is_not)) }
            }
        }
    }

    override fun onCleared() {
        listener.stop()
        services.speech.stop()
    }

    /** Reopens the chapter: the parse is cached, so only the statuses change. */
    private suspend fun reloadStatuses() {
        runCatching { repository.openChapter(bookId, _state.value.chapterIndex) }
            .onSuccess { chapter ->
                _state.update {
                    it.copy(
                        rows = readerRows(chapter.blocks),
                        wordStatuses = chapter.wordStatuses,
                        chapterDifficulty = chapter.difficulty,
                    )
                }
            }
    }
}

/** "Chapter" in a book's language, to announce a chapter without a title; null for languages not listed. */
internal fun chapterWord(languageCode: String): String? = when (languageCode.substringBefore('-').lowercase()) {
    "fr" -> "Chapitre"
    "de" -> "Kapitel"
    "es", "pt" -> "Capítulo"
    "it" -> "Capitolo"
    "nl" -> "Hoofdstuk"
    "en" -> "Chapter"
    "sv" -> "Kapitel"
    "pl" -> "Rozdział"
    "ru" -> "Глава"
    else -> null
}

/**
 * Whether a double tap on the token raises its level. Otherwise a double tap
 * only opens the drawer, so the reader opens it on the first tap without waiting.
 * A form coloured through its word ("lisait" through "lire") has no level of its own.
 */
internal fun canRaise(row: ReaderRow, tokenIndex: Int): Boolean {
    val token = row.content.tokens.getOrNull(tokenIndex) ?: return false
    if (row.content.phraseRange(tokenIndex) == null && token.follows != null) return false
    val status = token.phrase?.status ?: token.status ?: return false
    return raisedStatus(status) != null
}
