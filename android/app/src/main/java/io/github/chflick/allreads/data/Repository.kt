package io.github.chflick.allreads.data

import io.github.chflick.allreads.anki.NoteTypeStore
import io.github.chflick.allreads.anki.SyncStore
import uniffi.allreads_ffi.MarkedKnown
import uniffi.allreads_ffi.BookDifficulty
import uniffi.allreads_ffi.ImportGroup
import uniffi.allreads_ffi.AppPreferences
import uniffi.allreads_ffi.FormCheck
import uniffi.allreads_ffi.ImportRow
import uniffi.allreads_ffi.ImportSourceCount
import uniffi.allreads_ffi.ImportFieldGuess
import uniffi.allreads_ffi.ImportOptions
import uniffi.allreads_ffi.ImportStatus
import uniffi.allreads_ffi.ImportSummary
import uniffi.allreads_ffi.BookDifficultyOf
import uniffi.allreads_ffi.WordProgress
import uniffi.allreads_ffi.PreparedText
import uniffi.allreads_ffi.WordStatus
import uniffi.allreads_ffi.AnkiNote
import uniffi.allreads_ffi.CardInput
import uniffi.allreads_ffi.SavedCard
import uniffi.allreads_ffi.AvailableCatalog
import uniffi.allreads_ffi.AvailableDictionary
import uniffi.allreads_ffi.CatalogBook
import uniffi.allreads_ffi.CatalogWord
import uniffi.allreads_ffi.InstalledCatalog
import uniffi.allreads_ffi.VocabApplied
import uniffi.allreads_ffi.VocabCheckSession
import uniffi.allreads_ffi.VocabMeaningQuestion
import uniffi.allreads_ffi.VocabStats
import uniffi.allreads_ffi.DictionaryLookup
import uniffi.allreads_ffi.InstalledDictionary
import uniffi.allreads_ffi.PhraseSuggestion
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AnkiNoteType
import uniffi.allreads_ffi.App
import uniffi.allreads_ffi.BookMeta
import uniffi.allreads_ffi.BookSummary
import uniffi.allreads_ffi.Chapter
import uniffi.allreads_ffi.DeepLKeyStatus
import uniffi.allreads_ffi.LanguageInfo
import uniffi.allreads_ffi.SavedTerm
import uniffi.allreads_ffi.TermInput
import uniffi.allreads_ffi.Translation
import uniffi.allreads_ffi.readBookMeta

/**
 * The app's only way into Rust. Every call runs on [Dispatchers.IO], so
 * screens never block the main thread. The Rust library (database, migrations,
 * presets) is opened on the first call, which is also on [Dispatchers.IO].
 */
class Repository(val dataDir: File) : NoteTypeStore, SyncStore, DictionaryFiles, CatalogFiles, BookCatalog {
    private val app: App by lazy { App(dataDir.absolutePath) }

    /** Where imported book files are copied. */
    val booksDir: File get() = File(dataDir, "books").apply { mkdirs() }

    suspend fun library(): List<BookSummary> = io { app.library() }

    suspend fun book(bookId: Long): BookSummary? = io { app.book(bookId) }

    suspend fun languageCodes(): List<String> = io { app.languageCodes() }

    suspend fun readMeta(path: String): BookMeta = io { readBookMeta(path) }

    override suspend fun importBook(path: String, languageCode: String): BookSummary =
        io { app.importBook(path, languageCode) }

    /** A free path in the books folder named after a picked file (`name`), for its copy. */
    override suspend fun newBookPath(name: String?, extension: String): String = io { app.newBookPath(name, extension) }

    /** Writes pasted or shared text as a TXT book; its first words title it if `title` is null. */
    suspend fun prepareText(title: String?, text: String): PreparedText = io { app.prepareText(title, text) }

    /** Decodes a fetched page, picks out its article and writes it as a TXT book. */
    suspend fun prepareArticle(page: ByteArray, contentType: String?): PreparedText =
        io { app.prepareArticle(page, contentType) }

    suspend fun bookDifficulty(bookId: Long): BookDifficulty = io { app.bookDifficulty(bookId) }

    /** Counts a book's words if needed; true if it counted now. */
    suspend fun ensureBookCounted(bookId: Long): Boolean = io { app.ensureBookCounted(bookId) }

    suspend fun wordLanguageCodes(): List<String> = io { app.wordLanguageCodes() }

    /** The word an import would take from a field ("le chat (m.)" → "chat"), for samples. */
    suspend fun cleanImportWord(languageCode: String, raw: String): String? = io { app.cleanImportWord(languageCode, raw) }

    /** An `.apkg` deck or a text/CSV export, read into groups of notes. */
    suspend fun readImportFile(path: String, name: String): List<ImportGroup> = io { app.readImportFile(path, name) }

    suspend fun importWords(
        languageCode: String,
        source: String,
        rows: List<ImportRow>,
        status: ImportStatus,
        options: ImportOptions,
    ): ImportSummary = io { app.importWords(languageCode, source, rows, status, options) }

    /** A meaning field as the import would store it. */
    suspend fun cleanImportMeaning(raw: String): String? = io { app.cleanImportMeaning(raw) }

    /** The word and meaning fields an import of `group` most likely wants. */
    suspend fun guessImportFields(languageCode: String, group: ImportGroup): ImportFieldGuess =
        io { app.guessImportFields(languageCode, group) }

    /** Where the language's words were imported from, with their counts. */
    suspend fun importSources(languageCode: String): List<ImportSourceCount> = io { app.importSources(languageCode) }

    /** Removes the words imported from `source`; returns how many. */
    suspend fun removeImported(languageCode: String, source: String): UInt = io { app.removeImported(languageCode, source) }

    /** Saved words whose stored dictionary form differs from the dictionary's. */
    suspend fun dictionaryFormChecks(languageCode: String): List<FormCheck> = io { app.dictionaryFormChecks(languageCode) }

    /** Sets (or with null clears) a saved word's dictionary form. */
    suspend fun setDictionaryForm(languageCode: String, termKey: String, form: String?): Boolean =
        io { app.setDictionaryForm(languageCode, termKey, form) }

    /**
     * The app's preferences. Read and written right away, not on the IO
     * dispatcher: the theme is needed before the first frame, and the
     * settings store writes on its own background thread.
     */
    fun preferencesNow(): AppPreferences = app.preferences()

    fun hasStoredPreferencesNow(): Boolean = app.hasStoredPreferences()

    fun setPreferencesNow(preferences: AppPreferences) = app.setPreferences(preferences)

    suspend fun countedDifficulties(): List<BookDifficultyOf> = io { app.countedDifficulties() }

    /** Changes only a saved word's status; returns the old one, or null if the word is not saved. */
    suspend fun setTermStatus(languageCode: String, text: String, status: WordStatus): WordStatus? =
        io { app.setTermStatus(languageCode, text, status) }

    suspend fun wordProgress(languageCode: String): WordProgress = io { app.wordProgress(languageCode) }



    suspend fun deleteBook(bookId: Long) = io { app.deleteBook(bookId) }

    suspend fun chapterTitles(bookId: Long): List<String?> = io { app.chapterTitles(bookId) }

    suspend fun openChapter(bookId: Long, index: UInt): Chapter = io { app.openChapter(bookId, index) }

    suspend fun savePosition(bookId: Long, chapter: UInt, block: UInt) =
        io { app.savePosition(bookId, chapter, block) }

    suspend fun findTerm(languageCode: String, text: String): SavedTerm? =
        io { app.findTerm(languageCode, text) }

    suspend fun saveTerm(input: TermInput): SavedTerm = io { app.saveTerm(input) }

    /**
     * Saves a word and its notes. The core puts the notes on the card of the
     * sentence the word was met in (`input.firstCard`), else its first card,
     * and makes a card for them when the word has none.
     */
    suspend fun saveTermWithNotes(input: TermInput, notes: String): SavedTerm = saveTerm(input.copy(notes = notes))

    /** A word's cards as met in [sentence]: each with its word marked, and the one this sentence's notes go to. */
    suspend fun cardsInSentence(termId: Long, sentence: String): List<SavedCard> = io { app.cardsInSentence(termId, sentence) }

    /** Where [text] stands in [sentence], found by its key as the Anki card marks it. */
    suspend fun markWord(languageCode: String, sentence: String, text: String): List<uniffi.allreads_ffi.TextSpan> =
        io { app.markWord(languageCode, sentence, text) }

    /** The cards of a saved word, oldest first. */
    suspend fun cardsForTerm(termId: Long): List<SavedCard> = io { app.cardsForTerm(termId) }

    suspend fun addCard(termId: Long, card: CardInput): Long = io { app.addCard(termId, card) }

    suspend fun updateCard(cardId: Long, card: CardInput) = io { app.updateCard(cardId, card) }

    suspend fun deleteCard(cardId: Long) = io { app.deleteCard(cardId) }

    /** The same card as this one, with the given meaning or notes. */
    fun SavedCard.asInput(meaning: String = this.meaning, notes: String = this.notes): CardInput =
        CardInput(meaning, sentence, sentenceTranslation, sourceBook, sourceChapter, notes, form)

    suspend fun forgetTerm(languageCode: String, text: String): Boolean =
        io { app.forgetTerm(languageCode, text) }

    /** Brings back a word just forgotten, whole; false when there is nothing to bring back. */
    suspend fun undoForget(languageCode: String, text: String): Boolean =
        io { app.undoForget(languageCode, text) }

    suspend fun languageInfo(languageCode: String): LanguageInfo? = io { app.languageInfo(languageCode) }

    suspend fun listTerms(languageCode: String): List<SavedTerm> = io { app.listTerms(languageCode) }

    /** Arranges the words [listTerms] listed last for the Words screen. */
    suspend fun arrangeWords(languageCode: String, view: uniffi.allreads_ffi.WordView): uniffi.allreads_ffi.WordArrangement =
        io { app.arrangeWords(languageCode, view) }

    /** Translates with DeepL; `context` is the sentence around a word. Repeats come from the cache. */
    suspend fun translate(
        text: String,
        context: String?,
        sourceLanguage: String,
        targetLanguage: String,
        deeplKey: String,
    ): Translation = io { app.translate(text, context, sourceLanguage, targetLanguage, deeplKey) }

    /** Checks a DeepL key by reading its usage, which costs no quota. */
    suspend fun checkDeeplKey(key: String): DeepLKeyStatus = io { uniffi.allreads_ffi.checkDeeplKey(key) }

    suspend fun markRestKnown(bookId: Long, chapter: UInt, fromBlock: UInt): MarkedKnown =
        io { app.markRestKnown(bookId, chapter, fromBlock) }

    suspend fun undoMarkKnown(termIds: List<Long>): UInt = io { app.undoMarkKnown(termIds) }

    /** The AnkiDroid deck chosen in Settings, if any. */
    suspend fun ankiDeckId(): Long? = io { app.ankiDeckId() }

    override suspend fun deckId(): Long? = ankiDeckId()

    override suspend fun pendingNotes(): List<AnkiNote> = io { app.pendingAnkiNotes() }

    override suspend fun waitingCount(): Int = io { app.pendingAnkiCount().toInt() }

    override suspend fun recordPush(note: AnkiNote, noteId: Long, deckId: Long) =
        io { app.recordAnkiPush(note.cardId, note.queueId, noteId, deckId, note.version) }

    override suspend fun setCardAudio(cardId: Long, audio: String) = io { app.setCardAudio(cardId, audio) }

    override suspend fun recreateNotes(): List<Long> = io { app.recreateAnkiNotes() }

    suspend fun cardsWaitingForAudio(): Int = io { app.cardsWaitingForAudio().toInt() }

    suspend fun sendWaitingWithoutAudio() = io { app.sendWaitingWithoutAudio() }

    suspend fun ankiNoteCount(): Int = io { app.ankiNoteCount().toInt() }

    override suspend fun recordFailure(note: AnkiNote) = io { app.recordAnkiFailure(note.cardId) }

    override suspend fun pendingSuspends(minAgeSeconds: Int): List<Long> = io { app.pendingAnkiSuspends(minAgeSeconds.toUInt()) }

    override suspend fun recordSuspended(noteId: Long) = io { app.recordAnkiSuspended(noteId) }

    suspend fun setAnkiDeckId(deckId: Long) = io { app.setAnkiDeckId(deckId) }

    override suspend fun modelId(languageCode: String): Long? = io { app.ankiModelId(languageCode) }

    override suspend fun setModelId(languageCode: String, modelId: Long) =
        io { app.setAnkiModelId(languageCode, modelId) }

    override suspend fun noteType(languageCode: String, includeWordCard: Boolean, version: Int): AnkiNoteType =
        io { app.ankiNoteType(languageCode, includeWordCard, version.toUByte()) }

    override suspend fun installed(): List<InstalledDictionary> = io { app.installedDictionaries() }

    override suspend fun install(download: File, sha256: String, pair: String): InstalledDictionary =
        io { app.installDictionary(download.absolutePath, sha256, pair) }

    override suspend fun remove(pair: String) {
        io { app.removeDictionary(pair) }
    }

    override fun parseManifest(json: String): List<AvailableDictionary> =
        uniffi.allreads_ffi.parseDictionaryManifest(json)

    /** The offline dictionary's entry for a word; `null` if no dictionary is installed for its language. */
    suspend fun lookupWord(languageCode: String, text: String): DictionaryLookup? =
        io { app.lookupWord(languageCode, text) }

    suspend fun phraseSuggestions(languageCode: String, words: List<String>, index: UInt): List<PhraseSuggestion> =
        io { app.phraseSuggestions(languageCode, words, index) }

    /** The separable verb ("anfangen") token [index] is part of, from the offline dictionary. */
    suspend fun splitVerbSuggestion(languageCode: String, keys: List<String?>, texts: List<String>, index: UInt): PhraseSuggestion? =
        io { app.splitVerbSuggestion(languageCode, keys, texts, index) }

    override suspend fun installedCatalogs(): List<InstalledCatalog> = io { app.installedCatalogs() }

    override suspend fun installCatalog(download: File, sha256: String, languageCode: String): InstalledCatalog =
        io { app.installCatalog(download.absolutePath, sha256, languageCode) }

    override suspend fun removeCatalog(languageCode: String) {
        io { app.removeCatalog(languageCode) }
    }

    override fun parseCatalogManifest(json: String): List<AvailableCatalog> =
        uniffi.allreads_ffi.parseCatalogManifest(json)

    override suspend fun catalogBooks(languageCode: String): List<CatalogBook> = io { app.catalogBooks(languageCode) }

    override suspend fun arrangeCatalog(languageCode: String, view: uniffi.allreads_ffi.CatalogView): List<Long> =
        io { app.arrangeCatalog(languageCode, view) }

    override suspend fun catalogNewWords(languageCode: String, bookId: Long, limit: Int): List<CatalogWord> =
        io { app.catalogNewWords(languageCode, bookId, limit.toUInt()) }

    /** Whether the language's dictionary has the word frequencies the vocabulary check needs. */
    suspend fun vocabularyCheckAvailable(languageCode: String): Boolean =
        io { app.vocabularyCheckAvailable(languageCode) }

    suspend fun startVocabularyCheck(languageCode: String): VocabCheckSession =
        io { app.startVocabularyCheck(languageCode) }

    /** The meaning questions to ask after the yes/no words; empty to go straight to the result. */
    suspend fun vocabularyMeaningQuestions(session: VocabCheckSession): List<VocabMeaningQuestion> =
        io { app.vocabularyMeaningQuestions(session) }

    /** Marks the words of a check's choice known; returns how many were added. */
    suspend fun applyVocabularyCheck(session: VocabCheckSession, choice: Int): VocabApplied =
        io { app.applyVocabularyCheck(session, choice.toUInt()) }

    suspend fun undoVocabularyCheck(languageCode: String): Int = io { app.undoVocabularyCheck(languageCode).toInt() }

    /** How the checks held up: word forms marked and how many were set back since. */
    suspend fun vocabularyCheckStats(languageCode: String): VocabStats = io { app.vocabularyCheckStats(languageCode) }

    /** Words a check marked that are still as it left them. */
    suspend fun vocabularyCheckCount(languageCode: String): Int = io { app.vocabularyCheckCount(languageCode).toInt() }

    /** Writes a backup to [out]; without books it holds only words, settings and the like. */
    suspend fun createBackup(out: File, includeBooks: Boolean, appVersion: String): uniffi.allreads_ffi.BackupInfo =
        io { app.createBackup(out.absolutePath, includeBooks, appVersion, System.currentTimeMillis()) }

    /** What the backup at [file] holds; throws for a file that is not one. */
    suspend fun inspectBackup(file: File): uniffi.allreads_ffi.BackupInfo =
        io { uniffi.allreads_ffi.inspectBackup(file.absolutePath) }

    /** Replaces the words, books and settings with the backup at [file]. Restart the app after. */
    suspend fun restoreBackup(file: File): uniffi.allreads_ffi.BackupInfo = io { app.restoreBackup(file.absolutePath) }

    /** Explains a word, phrase or sentence with the chosen model, or a fallback if it is busy; the key is used for this call only. */
    suspend fun explain(
        input: uniffi.allreads_ffi.ExplainInput,
        provider: uniffi.allreads_ffi.AiProviderKind,
        models: List<String>,
        key: String,
        fresh: Boolean,
    ): uniffi.allreads_ffi.Explanation = io { app.explain(input, provider, models, key, fresh) }

    /** As [explain], passing the answer to [listener] while it is written. */
    suspend fun explainStreaming(
        input: uniffi.allreads_ffi.ExplainInput,
        provider: uniffi.allreads_ffi.AiProviderKind,
        models: List<String>,
        key: String,
        fresh: Boolean,
        listener: uniffi.allreads_ffi.ExplainListener,
    ): uniffi.allreads_ffi.Explanation = io { app.explainStreaming(input, provider, models, key, fresh, listener) }

    /** Speaks [text] with a voice service; the audio file's path (from the cache when spoken before). */
    suspend fun speakToFile(
        service: uniffi.allreads_ffi.VoiceService,
        key: String,
        input: uniffi.allreads_ffi.SpeechInput,
    ): String = io { app.speakToFile(service, key, input) }

    /** A voice service's speech models; none for a service without a list. */
    suspend fun voiceModels(service: uniffi.allreads_ffi.VoiceService, key: String): List<uniffi.allreads_ffi.VoiceModelOption> =
        io { uniffi.allreads_ffi.voiceModels(service, key) }

    /** A voice service's voices for a language, the most fitting first. */
    suspend fun voiceList(service: uniffi.allreads_ffi.VoiceService, key: String, languageCode: String): List<uniffi.allreads_ffi.VoiceOption> =
        io { app.voiceList(service, key, languageCode) }

    /** Checks a voice service's key (for a local server: that it answers), before it is saved. */
    suspend fun checkVoiceKey(service: uniffi.allreads_ffi.VoiceService, key: String) =
        io { uniffi.allreads_ffi.checkVoiceKey(service, key) }

    /** Checks that the provider accepts [key], before it is saved. */
    suspend fun checkAiKey(provider: uniffi.allreads_ffi.AiProviderKind, key: String) =
        io { app.checkAiKey(provider, key) }

    /** The provider's models, free ones first. */
    suspend fun aiModels(provider: uniffi.allreads_ffi.AiProviderKind, key: String): List<uniffi.allreads_ffi.AiModel> =
        io { app.aiModels(provider, key) }

    private suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) { block() }

}
