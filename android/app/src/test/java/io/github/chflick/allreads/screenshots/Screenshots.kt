package io.github.chflick.allreads.screenshots

import io.github.chflick.allreads.ui.reader.ExplainState
import uniffi.allreads_ffi.Explanation
import io.github.chflick.allreads.data.CardLayout
import uniffi.allreads_ffi.CardAnkiState
import uniffi.allreads_ffi.SavedCard
import uniffi.allreads_ffi.TextSpan
import io.github.chflick.allreads.ui.AppText
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.cash.paparazzi.DeviceConfig
import app.cash.paparazzi.Paparazzi
import app.cash.paparazzi.detectEnvironment
import com.android.resources.NightMode
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.ButtonPlace
import io.github.chflick.allreads.data.ThemeMode
import io.github.chflick.allreads.reader.readerRows
import io.github.chflick.allreads.ui.library.LibraryContent
import io.github.chflick.allreads.ui.library.LibraryState
import io.github.chflick.allreads.ui.library.SetupSteps
import uniffi.allreads_ffi.AvailableDictionary
import io.github.chflick.allreads.ui.reader.PhraseChoice
import io.github.chflick.allreads.ui.reader.ReaderActions
import io.github.chflick.allreads.ui.reader.ContentsList
import io.github.chflick.allreads.ui.reader.ReaderContent
import io.github.chflick.allreads.ui.reader.ReaderState
import io.github.chflick.allreads.ui.reader.SelectedWord
import io.github.chflick.allreads.ui.reader.SentenceTranslation
import io.github.chflick.allreads.ui.reader.WordSheetContent
import io.github.chflick.allreads.ui.theme.AllreadsTheme
import io.github.chflick.allreads.ui.words.WordsContent
import io.github.chflick.allreads.ui.words.WordsState
import io.github.chflick.allreads.ui.words.WordFilter
import org.junit.After
import io.github.chflick.allreads.ui.books.FindBooksContent
import io.github.chflick.allreads.ui.books.FindBooksState
import io.github.chflick.allreads.ui.vocab.VocabCheckContent
import io.github.chflick.allreads.ui.vocab.VocabCheckState
import uniffi.allreads_ffi.VocabChoice
import uniffi.allreads_ffi.VocabResult
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized
import uniffi.allreads_ffi.BookSummary
import uniffi.allreads_ffi.CatalogBook
import uniffi.allreads_ffi.BookDifficulty
import uniffi.allreads_ffi.DayCount
import uniffi.allreads_ffi.WordProgress
import uniffi.allreads_ffi.ChapterBlock
import uniffi.allreads_ffi.Definition
import uniffi.allreads_ffi.DictionaryEntry
import uniffi.allreads_ffi.DictionaryLookup
import uniffi.allreads_ffi.DictionaryForm
import uniffi.allreads_ffi.FormCheck
import uniffi.allreads_ffi.PhraseMark
import uniffi.allreads_ffi.PhraseSuggestion
import uniffi.allreads_ffi.SavedTerm
import uniffi.allreads_ffi.Token
import uniffi.allreads_ffi.WordStatus

/**
 * Screenshots for the README (step 26a), rendered on the JVM by Paparazzi
 * with sample data. Record them with `./gradlew recordPaparazziDebug`; they
 * land in `app/src/test/snapshots/images`, and the README uses copies in
 * `docs/screenshots`.
 */
@RunWith(Parameterized::class)
class Screenshots(private val dark: Boolean) {
    companion object {
        @JvmStatic
        @Parameterized.Parameters(name = "{0}")
        fun modes() = listOf(arrayOf<Any>(false), arrayOf<Any>(true))
    }

    @get:Rule
    val paparazzi = Paparazzi(
        deviceConfig = DeviceConfig.PIXEL_5.copy(nightMode = if (dark) NightMode.NIGHT else NightMode.NOTNIGHT),
        // Paparazzi 1.3 renders with Android 14's layout engine; compiling for
        // 15 would make Compose call drawing methods it does not have.
        environment = detectEnvironment().copy(compileSdkVersion = 34),
        maxPercentDifference = 0.1,
    )

    @After
    fun forgetText() = AppText.init(null)

    private fun shot(content: @Composable () -> Unit) = paparazzi.snapshot(name = if (dark) "dark" else "light") {
        AppText.init(LocalContext.current.resources)
        AllreadsTheme(if (dark) ThemeMode.Dark else ThemeMode.Light, wallpaperColors = false) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { content() }
        }
    }

    @Test
    fun library() = shot {
        LibraryContent(
            state = LibraryState(books = Samples.books, loading = false, difficulty = Samples.difficulty),
            snackbar = SnackbarHostState(),
            onImport = {},
            onOpen = {},
            onLongPress = {},
        )
    }

    @Test
    fun contents() = shot {
        ContentsList(
            titles = listOf(null, "I. Le château", "II. La pierre précieuse", "III. Une longue nuit au bord de la rivière, sous la pluie", "IV. Le départ", null),
            current = 2,
            onOpen = {},
        )
    }

    @Test
    fun reader() = shot {
        ReaderContent(
            state = Samples.reader,
            settings = AppSettings(),
            speaking = null,
            listState = LazyListState(),
            snackbar = SnackbarHostState(),
            actions = ReaderActions(),
        )
    }

    @Test
    fun readerButtonsRight() = shot {
        ReaderContent(
            state = Samples.reader,
            settings = AppSettings(speakButton = ButtonPlace.Right, translateButton = ButtonPlace.Right),
            speaking = null,
            listState = LazyListState(),
            snackbar = SnackbarHostState(),
            actions = ReaderActions(),
        )
    }

    @Test
    fun readerButtonsOff() = shot {
        ReaderContent(
            state = Samples.reader,
            settings = AppSettings(speakButton = ButtonPlace.Off, translateButton = ButtonPlace.Off),
            speaking = null,
            listState = LazyListState(),
            snackbar = SnackbarHostState(),
            actions = ReaderActions(),
        )
    }

    @Test
    fun readerListening() = shot {
        ReaderContent(
            state = Samples.reader,
            settings = AppSettings(),
            speaking = null,
            listState = LazyListState(),
            snackbar = SnackbarHostState(),
            actions = ReaderActions(),
            listening = io.github.chflick.allreads.ui.reader.ListeningState(Samples.reader.rows[2].key, playing = true),
        )
    }

    @Test
    fun wordDrawerCards() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "lit",
                    sentence = "Il lit un livre.",
                    marks = marks("Il lit un livre.", "lit"),
                    rowKey = "",
                    status = WordStatus.Learning(2u),
                    saved = SavedTerm(1, "fr", "lit", "lit", WordStatus.Learning(2u), "bed", null, "", false),
                    machineTranslation = "reads",
                    cards = listOf(SavedCard(1, 1, "bed", "Il dort dans son lit.", "", "Le Livre", "I", "", CardAnkiState.SENT, marks = marks("Il dort dans son lit.", "lit"))),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
            )
        }
    }

    @Test
    fun wordDrawerFamily() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "lisait",
                    sentence = "Elle lisait chaque papier.",
                    marks = marks("Elle lisait chaque papier.", "lisait"),
                    rowKey = "",
                    status = WordStatus.Learning(2u),
                    saved = null,
                    follows = "lire",
                    machineTranslation = "was reading",
                    family = SavedTerm(3, "fr", "lire", "lire", WordStatus.Learning(2u), "to read", null, "", false),
                    cards = listOf(SavedCard(5, 3, "reads", "Il lit un livre.", "", "Le Livre", "I", "", CardAnkiState.SENT, marks = marks("Il lit un livre.", "lit"))),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
            )
        }
    }

    @Test
    fun wordDrawerSentenceCard() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "lit",
                    sentence = "Il dort dans son lit.",
                    marks = marks("Il dort dans son lit.", "lit"),
                    rowKey = "",
                    status = WordStatus.Learning(2u),
                    saved = SavedTerm(1, "fr", "lit", "lit", WordStatus.Learning(2u), "bed", null, "", false),
                    cards = listOf(
                        SavedCard(1, 1, "bed", "Il dort dans son lit.", "", "Le Livre", "I", "a sleeping place", CardAnkiState.SENT, marks = marks("Il dort dans son lit.", "lit")),
                        SavedCard(2, 1, "reads", "Il lit un livre.", "", "", "", "", CardAnkiState.WAITING, marks = marks("Il lit un livre.", "lit")),
                    ),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
            )
        }
    }

    @Test
    fun wordDrawerFollows() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "crois",
                    sentence = Samples.pierre.sentence,
                    marks = marks(Samples.pierre.sentence, "crois"),
                    rowKey = Samples.pierre.rowKey,
                    status = WordStatus.Learning(4u),
                    saved = null,
                    machineTranslation = "believe",
                    follows = "croire",
                    dictionary = DictionaryLookup(
                        entries = emptyList(),
                        forms = listOf(
                            DictionaryForm("croire", "verb", "first-person indicative present singular", "present indicative, 1st sg.", "to believe"),
                            DictionaryForm("croître", "verb", "first-person indicative present singular", "present indicative, 1st sg.", "to grow"),
                        ),
                        suggestedLemma = "croire",
                        commonForm = "crois",
                        compound = emptyList(),
                        definitions = emptyList(),
                    ),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
            )
        }
    }

    @Test
    fun wordDrawer() = shot {
        Box(Modifier.fillMaxSize()) {
            // The reader dimmed behind the drawer, as on the phone.
            ReaderContent(Samples.reader, AppSettings(), null, LazyListState(), SnackbarHostState(), ReaderActions())
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
                Surface(
                    Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLow,
                    tonalElevation = 1.dp,
                ) {
                    Column(Modifier.padding(top = 20.dp)) {
                        WordSheetContent(
                            word = Samples.pierre,
                            onTranslate = {},
                            speakingWord = false,
                            onSpeak = {},
                            onDownloadDictionary = {},
                            dictionaryDownload = null,
                            onChoosePhrase = {},
                            onSave = {},
                        )
                    }
                }
            }
        }
    }

    /** Translations hidden: definitions in the book's language first, synonyms below. */
    @Test
    fun wordDrawerDefinitions() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = Samples.pierre.copy(machineTranslation = null),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
                hideTranslations = true,
            )
        }
    }

    @Test
    fun wordDrawerExplained() = shot {
        Box(Modifier.fillMaxSize()) {
            // The reader dimmed behind the drawer, as on the phone.
            ReaderContent(Samples.reader, AppSettings(), null, LazyListState(), SnackbarHostState(), ReaderActions())
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
                Surface(
                    Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLow,
                    tonalElevation = 1.dp,
                ) {
                    Column(Modifier.padding(top = 20.dp)) {
                        WordSheetContent(
                            word = Samples.pierre.copy(
                                explanation = ExplainState.Shown(
                                    Explanation(
                                        literal = "pearl",
                                        natural = "pearl",
                                        why = "",
                                        grammar = "• *une perle* is feminine: *la perle*, *une belle perle*.\n" +
                                            "• Capitalised here, as *Perle* is a character of the fable.",
                                        expression = "Also a gem or treasure: *une perle rare* is a rare find.",
                                        plain = "",
                                    ),
                                ),
                            ),
                            explainAvailable = true,
                            onTranslate = {},
                            speakingWord = false,
                            onSpeak = {},
                            onDownloadDictionary = {},
                            dictionaryDownload = null,
                            onChoosePhrase = {},
                            onSave = {},
                        )
                    }
                }
            }
        }
    }

    @Test
    fun words() = shot {
        WordsContent(
            state = WordsState(languages = listOf("fr"), language = "fr", terms = Samples.terms, progress = Samples.progress),
            snackbar = SnackbarHostState(),
            onLanguage = {},
            onSearch = {},
            onFilter = {},
            onEdit = {},
        )
    }

    @Test
    fun wordsWithCards() = shot {
        val withCards = listOf(
            SavedTerm(40, "fr", "lit", "lit", WordStatus.Learning(2u), "bed", null, "", false, cardCount = 2u, cardMeanings = listOf("bed", "reads")),
            SavedTerm(41, "fr", "lire", "lire", WordStatus.Learning(4u), "to read", null, "", false, cardCount = 1u, cardMeanings = listOf("to read")),
        )
        WordsContent(
            state = WordsState(languages = listOf("fr"), language = "fr", terms = withCards + Samples.terms, filter = WordFilter.All),
            snackbar = SnackbarHostState(),
            onLanguage = {},
            onSearch = {},
            onFilter = {},
            onEdit = {},
        )
    }

    @Test
    fun wordsEditorCards() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "lit",
                    sentence = "Il lit un livre.",
                    marks = marks("Il lit un livre.", "lit"),
                    rowKey = "",
                    status = WordStatus.Learning(2u),
                    saved = SavedTerm(40, "fr", "lit", "lit", WordStatus.Learning(2u), "bed", null, "", false, cardCount = 2u, cardMeanings = listOf("bed", "reads")),
                    cards = listOf(
                        SavedCard(1, 40, "bed", "Il dort dans son lit.", "He sleeps in his bed.", "Le Livre", "I", "a sleeping place", CardAnkiState.SENT, marks = marks("Il dort dans son lit.", "lit")),
                        SavedCard(2, 40, "reads", "Il lit un livre.", "He reads a book.", "Le Livre", "II", "", CardAnkiState.WAITING, marks = marks("Il lit un livre.", "lit")),
                    ),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
                editCards = true,
            )
        }
    }

    @Test
    fun wordsEditorCardsDense() = shot {
        Column(Modifier.padding(top = 20.dp)) {
            WordSheetContent(
                word = SelectedWord(
                    text = "lit",
                    sentence = "Il lit un livre.",
                    marks = marks("Il lit un livre.", "lit"),
                    rowKey = "",
                    status = WordStatus.Learning(2u),
                    saved = SavedTerm(40, "fr", "lit", "lit", WordStatus.Learning(2u), "bed", null, "", false, cardCount = 2u, cardMeanings = listOf("bed", "reads")),
                    cards = listOf(
                        SavedCard(1, 40, "bed", "Il dort dans son lit.", "He sleeps in his bed.", "Le Livre", "I", "a sleeping place", CardAnkiState.SENT, marks = marks("Il dort dans son lit.", "lit")),
                        SavedCard(2, 40, "reads", "Il lit un livre.", "He reads a book.", "Le Livre", "II", "", CardAnkiState.WAITING, marks = marks("Il lit un livre.", "lit")),
                    ),
                ),
                onTranslate = {},
                speakingWord = false,
                onSpeak = {},
                onDownloadDictionary = {},
                dictionaryDownload = null,
                onChoosePhrase = {},
                onSave = {},
                editCards = true,
                cardLayout = CardLayout.Dense,
            )
        }
    }

    @Test
    fun wordsCheckForms() = shot {
        val check = "Vocabulary check"
        val marked = listOf(
            SavedTerm(20, "fr", "lire", "lire", WordStatus.WellKnown, "", null, check, false),
            SavedTerm(21, "fr", "lisait", "lisait", WordStatus.WellKnown, "", "lire", check, false),
            SavedTerm(22, "fr", "lu", "lu", WordStatus.WellKnown, "", "lire", check, false),
        )
        WordsContent(
            state = WordsState(languages = listOf("fr"), language = "fr", terms = Samples.terms + marked, filter = WordFilter.Known),
            snackbar = SnackbarHostState(),
            onLanguage = {},
            onSearch = {},
            onFilter = {},
            onEdit = {},
        )
    }

    @Test
    fun wordsCheckingForms() = shot {
        val saved = listOf(
            SavedTerm(30, "fr", "il", "il", WordStatus.WellKnown, "he", "ils", "", false),
            SavedTerm(31, "fr", "est", "est", WordStatus.WellKnown, "is", "estre", "", false),
        )
        WordsContent(
            state = WordsState(
                languages = listOf("fr"),
                language = "fr",
                terms = Samples.terms + saved,
                formChecks = mapOf(
                    "il" to FormCheck("il", "il", "ils", null),
                    "est" to FormCheck("est", "est", "estre", "être"),
                ),
                checkingForms = true,
            ),
            snackbar = SnackbarHostState(),
            onLanguage = {},
            onSearch = {},
            onFilter = {},
            onEdit = {},
        )
    }

    @Test
    fun vocabQuestion() = shot {
        VocabCheckContent(VocabCheckState.Asking("chuchoter", 0.4f), language = "French")
    }

    @Test
    fun vocabMeaning() = shot {
        VocabCheckContent(
            VocabCheckState.Meaning(
                word = "chuchoter",
                choices = listOf("to shout", "to whisper", "to wander", "to sweep"),
                right = 1,
                progress = 0.9f,
                picked = 1,
            ),
            language = "French",
        )
    }

    @Test
    fun vocabResult() = shot {
        VocabCheckContent(
            VocabCheckState.Result(
                VocabResult(
                    reliable = true,
                    estimatedKnown = 2_430u,
                    choices = listOf(VocabChoice(820u, 0.983), VocabChoice(1_570u, 0.952)),
                ),
            ),
            language = "French",
        )
    }

    @Test
    fun vocabNeedsDictionary() = shot {
        VocabCheckContent(VocabCheckState.NeedsDictionary(11_081_203), language = "French")
    }

    @Test
    fun vocabDone() = shot {
        VocabCheckContent(VocabCheckState.Done(words = 820, forms = 2_950), language = "French")
    }

    @Test
    fun libraryVocabCard() = shot {
        LibraryContent(
            state = LibraryState(books = Samples.books.take(2), loading = false, vocabCheckOffer = "fr"),
            snackbar = SnackbarHostState(),
            onImport = {},
            onOpen = {},
            onLongPress = {},
        )
    }

    @Test
    fun librarySetupCard() = shot {
        LibraryContent(
            state = LibraryState(
                books = Samples.books.take(2),
                loading = false,
                setup = SetupSteps(
                    deeplKey = true,
                    ankiDeck = false,
                    dictionaryLanguage = "fr",
                    dictionary = false,
                    dictionaryOffer = AvailableDictionary(
                        pair = "fr-en", languageCode = "fr", url = "https://example.org/fr-en.sqlite.xz",
                        built = "2026-11-28", downloadBytes = 11_200_000u, installedBytes = 43_000_000u, sha256 = "",
                    ),
                ),
            ),
            snackbar = SnackbarHostState(),
            onImport = {},
            onOpen = {},
            onLongPress = {},
        )
    }

    @Test
    fun findBooks() = shot {
        FindBooksContent(
            state = FindBooksState(
                languages = listOf("fr"),
                language = "fr",
                loading = false,
                books = Samples.catalog,
                imported = mapOf(3L to 9L),
                getting = setOf(4L),
            ),
            snackbar = SnackbarHostState(),
        )
    }
}

/** Sample data: La Fontaine's fable "Le Coq et la Perle", in the public domain. */
private object Samples {
    /** Public-domain French books as a catalog lists them, against a learner's words. */
    val catalog = listOf(
        catalogBook(1, "Le Petit Chose", "Alphonse Daudet", 1868, 78_000, 3.2, 140),
        catalogBook(2, "Lettres de mon moulin", "Alphonse Daudet", 1869, 61_000, 4.6, 210),
        catalogBook(3, "La Guerre des boutons", "Louis Pergaud", 1912, 72_000, 7.8, 390),
        catalogBook(4, "L’Aiguille creuse", "Maurice Leblanc", 1909, 68_000, 9.4, 460),
        catalogBook(5, "Le Comte de Monte-Cristo", "Alexandre Dumas", 1844, 464_000, 11.1, 1_380),
        catalogBook(6, "Germinal", "Émile Zola", 1885, 175_000, 14.3, 1_020),
    )

    private fun catalogBook(id: Long, title: String, author: String, year: Int, words: Long, percent: Double, worth: Int) =
        CatalogBook(
            id = id, title = title, author = author, subjects = emptyList(),
            url = "https://ws-export.wmcloud.org/?format=epub&page=$id", year = year, popularity = 0u,
            difficulty = BookDifficulty(
                words = words.toULong(), newWords = (words * percent / 100).toLong().toULong(), learningWords = 0u,
                uniqueWords = 1u, uniqueNewWords = 1u, newPercent = percent,
            ),
            worthLearning = worth.toUInt(),
        )

    val books = listOf(
        // In the library's order: recently read first, then unread, newest first.
        BookSummary(1, "Fables", "Jean de La Fontaine", "fr", null, 12u, 3u, 0u, 1_764_100_000_000),
        BookSummary(3, "Vingt mille lieues sous les mers", "Jules Verne", "fr", null, 47u, 14u, 0u, 1_763_900_000_000),
        BookSummary(4, "Die Verwandlung", "Franz Kafka", "de", null, 3u, 1u, 0u, 1_763_000_000_000),
        BookSummary(2, "Le Petit Prince", "Antoine de Saint-Exupéry", "fr", null, 27u, 0u, 0u, null),
    )

    private val levels = mapOf(
        "coq" to WordStatus.Learning(2u), "trouva" to WordStatus.Learning(1u), "perle" to WordStatus.Learning(3u),
        "un" to WordStatus.WellKnown, "une" to WordStatus.WellKnown, "et" to WordStatus.WellKnown,
        "d'" to WordStatus.WellKnown, "le" to WordStatus.WellKnown, "la" to WordStatus.WellKnown,
        "il" to WordStatus.WellKnown, "au" to WordStatus.WellKnown, "je" to WordStatus.WellKnown,
        "crois" to WordStatus.Learning(4u), "fine" to WordStatus.Learning(2u), "lapidaire" to WordStatus.Learning(1u),
        "mais" to WordStatus.WellKnown, "le" to WordStatus.WellKnown, "moindre" to WordStatus.Learning(5u),
    )

    private val gemstone = PhraseMark(0u, "pierre précieuse", WordStatus.Learning(2u))

    /** Splits a sentence into word and gap tokens, colouring words from [levels]. */
    private fun sentence(text: String, index: UInt, phrase: IntRange? = null): List<Token> =
        Regex("""[\p{L}]+'?|[^\p{L}]+""").findAll(text).mapIndexed { i, match ->
            val part = match.value
            val isWord = part.first().isLetter()
            val key = part.lowercase()
            Token(
                text = part,
                termKey = if (isWord) key else null,
                status = if (isWord) levels[key] ?: WordStatus.New else null,
                sentence = index,
                italic = false,
                bold = false,
                // `phrase` is the token range of the saved phrase, spaces between its words included.
                phrase = if (phrase != null && i in phrase) gemstone else null,
                name = false,
                formOfSaved = false,
            )
        }.toList()

    private val blocks = listOf(
        ChapterBlock(1u, sentence("Le Coq et la Perle", 0u)),
        ChapterBlock(
            null,
            sentence("Un jour un Coq détourna une Perle, qu'il donna au beau premier lapidaire.", 0u) +
                sentence(" « Je la crois fine, dit-il ; mais le moindre grain de mil serait bien mieux mon affaire. »", 1u),
        ),
        ChapterBlock(
            null,
            sentence("Un ignorant hérita d'un manuscrit, qu'il porta chez son voisin le libraire.", 0u) +
                sentence(" « Je crois, dit-il, qu'il est bon ; mais le moindre ducaton serait bien mieux mon affaire. »", 1u),
        ),
        ChapterBlock(null, sentence("Une Pierre précieuse vaut mieux qu'un grain de mil.", 0u, phrase = 2..4)),
    )

    private val rows = readerRows(blocks)

    val reader = ReaderState(
        book = books[0],
        chapterIndex = 2u,
        chapterTitle = "Le Coq et la Perle",
        rows = rows,
        translations = mapOf(
            rows[1].key to SentenceTranslation.Shown(
                "One day a rooster turned up a pearl, which he gave to the first jeweller he met.",
            ),
        ),
    )

    val pierre = SelectedWord(
        text = "Perle",
        sentence = rows[1].sentence,
        marks = marks(rows[1].sentence, "Perle"),
        rowKey = rows[1].key,
        status = WordStatus.Learning(3u),
        saved = SavedTerm(1, "fr", "perle", "perle", WordStatus.Learning(3u), "pearl", null, "", false),
        machineTranslation = "pearl",
        dictionary = DictionaryLookup(
            entries = listOf(
                DictionaryEntry("perle", "noun", "/pɛʁl/", listOf("pearl", "bead", "gem, treasure (a person or thing of great value)"), listOf("joyau", "gemme"), "la perle"),
            ),
            forms = emptyList(),
            suggestedLemma = null,
            commonForm = "perle",
            compound = emptyList(),
            definitions = listOf(
                Definition(
                    "perle", "noun",
                    listOf(
                        "Globule d’un blanc argentin, à reflets irisés, qui se forme dans certaines coquilles.",
                        "(Figuré) Personne ou chose excellente en son genre.",
                        "Petite boule percée d’un trou, qu’on enfile.",
                    ),
                ),
            ),
        ),
        phraseSuggestions = listOf(
            PhraseChoice(PhraseSuggestion(firstWord = 4u, lastWord = 5u, text = "perle rare", termKey = "perle rare", gloss = "rare gem, treasure"), 0..0),
        ),
    )

    val difficulty = mapOf(
        1L to difficulty(4.2),
        3L to difficulty(11.0),
        4L to difficulty(23.0),
        2L to difficulty(2.6),
    )

    private fun difficulty(percent: Double) = BookDifficulty(
        words = 10_000u, newWords = (percent * 100).toULong(), learningWords = 300u,
        uniqueWords = 2_000u, uniqueNewWords = 400u, newPercent = percent,
    )

    /** Known words rising over five weeks, for the Words chart. */
    val progress = WordProgress(
        days = (0..34).map { day ->
            DayCount(
                java.time.LocalDate.parse("2026-10-23").plusDays(day.toLong()).toString(),
                (180 + day * day / 3 + day * 4).toUInt(),
                (40 + (day % 7) * 3 + day / 2).toUInt(),
            )
        },
        knownThisWeek = 170u,
    )

    val terms = listOf(
        SavedTerm(1, "fr", "coq", "coq", WordStatus.Learning(2u), "rooster", null, "", false),
        SavedTerm(2, "fr", "crois", "crois", WordStatus.Learning(4u), "believe", "croire", "", false),
        SavedTerm(3, "fr", "lapidaire", "lapidaire", WordStatus.Learning(1u), "jeweller, gem cutter", null, "", false),
        SavedTerm(4, "fr", "moindre", "moindre", WordStatus.Learning(5u), "least, smallest", null, "Anki · Vocabulaire", false),
        SavedTerm(5, "fr", "perle", "perle", WordStatus.Learning(3u), "pearl", null, "", false),
        SavedTerm(6, "fr", "pierre précieuse", "pierre précieuse", WordStatus.Learning(2u), "gemstone", null, "", false),
        SavedTerm(7, "fr", "trouva", "trouva", WordStatus.Learning(1u), "found", "trouver", "", true),
        SavedTerm(8, "fr", "un", "un", WordStatus.WellKnown, "a, one", null, "Anki · Vocabulaire", false),
    )
}

/** Where [word] stands in [sentence], as the core would mark it (the samples are simple enough for a search). */
internal fun marks(sentence: String, word: String): List<TextSpan> {
    val at = sentence.indexOf(word, ignoreCase = true)
    return if (at < 0) emptyList() else listOf(TextSpan(at.toUInt(), (at + word.length).toUInt()))
}
