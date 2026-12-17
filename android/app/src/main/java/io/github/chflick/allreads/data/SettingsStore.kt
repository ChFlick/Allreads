package io.github.chflick.allreads.data

import androidx.annotation.StringRes
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import uniffi.allreads_ffi.AppPreferences
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

enum class ThemeMode(@StringRes private val labelId: Int) {
    System(R.string.theme_system), Light(R.string.theme_light), Dark(R.string.theme_dark);

    val label: String get() = AppText.get(labelId)
}

/** The reader's font. */
enum class ReadingFont(@StringRes private val labelId: Int) {
    Literata(R.string.font_literata), Serif(R.string.font_serif), Sans(R.string.font_sans);

    val label: String get() = AppText.get(labelId)
}

/** How the library is ordered (a setting, so the choice is remembered). */
enum class BookSort(@StringRes private val labelId: Int) {
    Recent(R.string.sort_recent),
    Added(R.string.sort_added),
    Title(R.string.sort_title),
    Author(R.string.sort_author),
    ;

    val label: String get() = AppText.get(labelId)
}

/**
 * Providers for "Explain"; more can follow behind the core's `AiProvider` trait.
 * Each has its own key, stored under [storageId].
 */
enum class AiProviderChoice(val label: String, val storageId: String, val keyUrl: String) {
    OpenRouter("OpenRouter", "openrouter", "https://openrouter.ai/keys"),
    Google("Google Gemini", "google", "https://aistudio.google.com/apikey"),
}

/**
 * Who reads aloud: the phone's own voices, an online service, or a speech
 * server on the reader's network. [helpId] says how to set up its key.
 */
enum class SpeechEngine(
    val label: String,
    val storageId: String,
    val keyUrl: String?,
    val defaultModel: String,
    @StringRes val helpId: Int? = null,
    /**
     * The usual model for single words, when it differs from [defaultModel]:
     * one that can be told the book's language, so a lone word is not read as
     * English. Null where the sentence model does as well.
     */
    val defaultWordModel: String? = null,
) {
    Phone("Phone voices", "phone", null, ""),
    ElevenLabs("ElevenLabs", "elevenlabs", "https://elevenlabs.io/app/settings/api-keys", "eleven_multilingual_v2", R.string.elevenlabs_permissions, "eleven_flash_v2_5"),
    Gradium("Gradium", "gradium", "https://gradium.ai", "default", R.string.gradium_key_help),
    MiniMax("MiniMax", "minimax", "https://www.minimax.io/platform", "speech-2.8-hd", R.string.minimax_key_help),
    Cartesia("Cartesia", "cartesia", "https://play.cartesia.ai/keys", "sonic-3", R.string.cartesia_key_help),
    OpenRouter("OpenRouter", "openrouter", "https://openrouter.ai/keys", "fish-audio/s2.1-pro-free:free", R.string.openrouter_voice_key_help),
    Local("Local speech server", "local", null, "", R.string.local_key_help),
}

/** Where a sentence's button sits in the reader: before the text, after it, or nowhere. */
enum class ButtonPlace(@StringRes private val labelId: Int) {
    Left(R.string.button_left), Right(R.string.button_right), Off(R.string.button_off);

    val label: String get() = AppText.get(labelId)
}

/** How a word's cards are listed in the Words editor: tiles that open to edit, or one dense row each. */
enum class CardLayout(@StringRes private val labelId: Int) {
    Regular(R.string.card_layout_regular), Dense(R.string.card_layout_dense);

    val label: String get() = AppText.get(labelId)
}

/** How the Words list is ordered (a setting, so the choice is remembered). */
enum class WordSort(@StringRes private val labelId: Int) {
    /** The words saved last first. */
    Recent(R.string.word_sort_recent),
    Alphabetical(R.string.word_sort_alphabetical),
    /** Least known first: level 1 to 5, then known, then ignored. */
    Level(R.string.word_sort_level),
    ;

    val label: String get() = AppText.get(labelId)
}

/** The reader's page colours: the app's light or dark theme, or warm sepia. */
enum class ReaderPage(@StringRes private val labelId: Int) {
    App(R.string.page_app), Sepia(R.string.page_sepia), Black(R.string.page_black);

    val label: String get() = AppText.get(labelId)
}

/** Reading and app preferences. API keys are kept apart, in [ApiKeyStore]. */
data class AppSettings(
    /** The language DeepL translates into, e.g. `en`. */
    val nativeLanguage: String = "en",
    val fontScale: Float = 1.0f,
    val lineSpacing: Float = 1.4f,
    val theme: ThemeMode = ThemeMode.System,
    val readingFont: ReadingFont = ReadingFont.Literata,
    val readerPage: ReaderPage = ReaderPage.App,
    /** Android 12+: use the wallpaper's colours instead of the app's own. */
    val wallpaperColors: Boolean = false,
    /** Adds a word → meaning card next to the sentence card in new note types. */
    val ankiWordCard: Boolean = false,
    /** Read-aloud speed, 1.0 is normal. */
    val speechRate: Float = 1.0f,
    /** Say a word as soon as it is tapped. */
    val speakOnTap: Boolean = false,
    /** The word drawer shows synonyms in the book's language and hides translations until revealed. */
    val hideTranslations: Boolean = false,
    /** The word drawer's one-time tip about long-press and drag was dismissed. */
    val phraseHintSeen: Boolean = false,
    /** A double tap on a learning word raises its level without opening the drawer. */
    val doubleTapRaises: Boolean = true,
    /** Where each sentence's read-aloud button sits. */
    val speakButton: ButtonPlace = ButtonPlace.Left,
    /** Where each sentence's translate button sits. */
    val translateButton: ButtonPlace = ButtonPlace.Right,
    /** The voice chosen per language code; a missing language uses the best installed voice. */
    val voices: Map<String, String> = emptyMap(),
    val librarySort: BookSort = BookSort.Recent,
    val wordSort: WordSort = WordSort.Recent,
    /** The library's vocabulary-check card was dismissed. */
    val vocabCheckDismissed: Boolean = false,
    /** The library's getting-started card was hidden. */
    val setupDismissed: Boolean = false,
    /** Word forms take their word's level in the reader ("lisait" through "lire"). */
    val formsFollowWord: Boolean = true,
    /** Languages a vocabulary check was finished in, so the library stops offering it. */
    val vocabChecked: Set<String> = emptySet(),
    /** The provider "Explain" uses. */
    val aiProvider: AiProviderChoice = AiProviderChoice.OpenRouter,
    /** The model chosen for each provider; a provider without one has none picked yet. */
    val aiModels: Map<AiProviderChoice, String> = emptyMap(),
    /** Models to ask, in order, when a provider's chosen one is busy or down. */
    val aiFallbacks: Map<AiProviderChoice, List<String>> = emptyMap(),
    /** "Explain" answers in the book's language instead of [nativeLanguage]. */
    val explainInBookLanguage: Boolean = false,
    /** "Explain" shows the answer while it is written; off waits for the whole answer. */
    val streamExplain: Boolean = true,
    val cardLayout: CardLayout = CardLayout.Regular,
    /** Listening stops at the end of a chapter instead of going on. */
    val listenStopAtChapterEnd: Boolean = false,
    /** Listening uses the phone's voice even when read-aloud uses an online one. */
    val listenWithPhone: Boolean = false,
    /** Seconds of silence between sentences while listening. */
    val listenPause: Float = 0.3f,
    /** Listening says each sentence twice (shadowing). */
    val listenTwice: Boolean = false,
    /** Listening speed per book id; a book without one uses [speechRate]. */
    val listenRates: Map<String, Float> = emptyMap(),
    /** Anki cards carry a recording of their sentence. */
    val ankiAudio: Boolean = false,
    /** A noun's card shows its article and plural ("das Haus · die Häuser"). */
    val ankiNounArticles: Boolean = true,
    /** Who records cards (a [SpeechEngine] name); empty for the read-aloud engine. */
    val ankiAudioEngine: String = "",
    /** `Phone` or `Wait`: what happens when that voice cannot record. */
    val ankiAudioFallback: String = "Phone",
    val speechEngine: SpeechEngine = SpeechEngine.Phone,
    /** The phone's text-to-speech engine (its package, e.g. Maise); empty for the phone's default. */
    val phoneEngine: String = "",
    /** The voice chosen per service and language, keyed `ElevenLabs:fr`. */
    val cloudVoices: Map<String, String> = emptyMap(),
    /** The model chosen per service, keyed by its name; empty for its usual one. */
    val speechModels: Map<String, String> = emptyMap(),
    /** The model for single words per service, keyed by its name; empty for its usual one. */
    val speechWordModels: Map<String, String> = emptyMap(),
    /** A local speech server's address, e.g. `http://192.168.1.20:8880/v1`. */
    val localSpeechUrl: String = "",
) {
    /** The model "Explain" uses with the chosen provider; empty until one is picked. */
    val aiModel: String get() = aiModels[aiProvider].orEmpty()

    /** The chosen provider's fallback models, in order. */
    val aiFallbackModels: List<String> get() = aiFallbacks[aiProvider].orEmpty()

    /** The models Explain asks, in order: the chosen one, then its fallbacks. */
    val aiModelsToAsk: List<String> get() = (listOf(aiModel) + aiFallbackModels).filter { it.isNotBlank() }.distinct()

    /** These settings with [id] as the chosen provider's model. */
    fun withAiModel(id: String) = copy(aiModels = aiModels + (aiProvider to id))

    /** These settings with fallback number [index] (0 or 1) set to [id], or removed when null. */
    fun withAiFallback(index: Int, id: String?): AppSettings {
        val slots = MutableList<String?>(MAX_FALLBACKS) { aiFallbackModels.getOrNull(it) }
        slots[index] = id
        return copy(aiFallbacks = aiFallbacks + (aiProvider to slots.filterNotNull().distinct()))
    }

    companion object {
        /** How many fallback models can be chosen per provider. */
        const val MAX_FALLBACKS = 2

        /** DeepL target languages offered in Settings. */
        val nativeLanguages = listOf("en", "de", "fr", "es", "it", "nl", "pl", "pt", "ru", "ja", "zh")
        val fontScales = 0.8f..1.6f
        val lineSpacings = 1.0f..2.0f
        val speechRates = 0.5f..1.5f
    }
}

/**
 * Keeps [AppSettings] in the core's database (so a backup holds them) and
 * publishes changes. A change shows at once; it is written in the background,
 * in order. Settings from before they moved into the database (Android's
 * `SharedPreferences`) are copied in once, on the first start.
 */
class SettingsStore(
    context: Context,
    private val repository: Repository,
    private val scope: CoroutineScope,
) {
    private val oldPrefs: SharedPreferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val _settings = MutableStateFlow(load())
    val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    /** One write at a time, in the order the changes were made. */
    private val writer = Dispatchers.IO.limitedParallelism(1)

    fun update(change: (AppSettings) -> AppSettings) {
        val next = change(_settings.value)
        _settings.value = next
        scope.launch(writer) { runCatching { repository.setPreferencesNow(next.toPreferences()) } }
    }

    /** The stored settings; the old Android-side ones are moved in on the first start. */
    private fun load(): AppSettings {
        val stored = runCatching { repository.hasStoredPreferencesNow() }.getOrDefault(false)
        // Settings from the old store, if any (the screenshot tests' stand-in has none at all).
        val hasOld = runCatching { oldPrefs.all.isNotEmpty() }.getOrDefault(false)
        if (!stored && hasOld) {
            val moved = readOld()
            if (runCatching { repository.setPreferencesNow(moved.toPreferences()) }.isSuccess) {
                oldPrefs.edit().clear().apply()
            }
            return moved
        }
        return runCatching { repository.preferencesNow().toAppSettings() }.getOrDefault(AppSettings())
    }

    /** The settings as `SharedPreferences` held them before they moved into the database. */
    private fun readOld(): AppSettings {
        val prefs = oldPrefs
        val defaults = AppSettings()
        return AppSettings(
            nativeLanguage = prefs.getString("native_language", null) ?: defaults.nativeLanguage,
            fontScale = prefs.getFloat("font_scale", defaults.fontScale),
            lineSpacing = prefs.getFloat("line_spacing", defaults.lineSpacing),
            theme = prefs.getEnum("theme", defaults.theme),
            wallpaperColors = prefs.getBoolean("wallpaper_colors", defaults.wallpaperColors),
            librarySort = prefs.getEnum("library_sort", defaults.librarySort),
            wordSort = prefs.getEnum("word_sort", defaults.wordSort),
            vocabCheckDismissed = prefs.getBoolean("vocab_check_dismissed", defaults.vocabCheckDismissed),
            setupDismissed = prefs.getBoolean("setup_dismissed", defaults.setupDismissed),
            formsFollowWord = prefs.getBoolean("forms_follow_word", defaults.formsFollowWord),
            vocabChecked = prefs.getString("vocab_checked", null)?.split(',')?.filter { it.isNotBlank() }?.toSet()
                ?: defaults.vocabChecked,
            readingFont = prefs.getEnum("reading_font", defaults.readingFont),
            readerPage = prefs.getEnum("reader_page", defaults.readerPage),
            ankiWordCard = prefs.getBoolean("anki_word_card", defaults.ankiWordCard),
            speechRate = prefs.getFloat("speech_rate", defaults.speechRate),
            speakOnTap = prefs.getBoolean("speak_on_tap", defaults.speakOnTap),
            hideTranslations = prefs.getBoolean("hide_translations", defaults.hideTranslations),
            phraseHintSeen = prefs.getBoolean("phrase_hint_seen", defaults.phraseHintSeen),
            doubleTapRaises = prefs.getBoolean("double_tap_raises", defaults.doubleTapRaises),
            voices = prefs.getString("voices", null).orEmpty().split(';')
                .mapNotNull { entry -> entry.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }
                .toMap(),
        )
    }
}

/** The core's record of these settings; choices are stored by their enum names. */
internal fun AppSettings.toPreferences() = AppPreferences(
    nativeLanguage = nativeLanguage,
    fontScale = fontScale,
    lineSpacing = lineSpacing,
    theme = theme.name,
    readingFont = readingFont.name,
    readerPage = readerPage.name,
    wallpaperColors = wallpaperColors,
    ankiWordCard = ankiWordCard,
    speechRate = speechRate,
    speakOnTap = speakOnTap,
    hideTranslations = hideTranslations,
    phraseHintSeen = phraseHintSeen,
    doubleTapRaises = doubleTapRaises,
    speakButton = speakButton.name,
    translateButton = translateButton.name,
    voices = voices,
    librarySort = librarySort.name,
    wordSort = wordSort.name,
    vocabCheckDismissed = vocabCheckDismissed,
    setupDismissed = setupDismissed,
    formsFollowWord = formsFollowWord,
    vocabChecked = vocabChecked.sorted(),
    aiProvider = aiProvider.name,
    aiModels = aiModels.mapKeys { it.key.name },
    aiFallbacks = aiFallbacks.mapKeys { it.key.name },
    explainInBookLanguage = explainInBookLanguage,
    explainWhole = !streamExplain,
    cardLayout = cardLayout.name,
    listenStopAtChapterEnd = listenStopAtChapterEnd,
    listenWithPhone = listenWithPhone,
    listenPause = listenPause,
    listenTwice = listenTwice,
    listenRates = listenRates,
    ankiAudio = ankiAudio,
    ankiNounArticles = ankiNounArticles,
    ankiAudioEngine = ankiAudioEngine,
    ankiAudioFallback = ankiAudioFallback,
    speechEngine = speechEngine.name,
    phoneEngine = phoneEngine,
    cloudVoices = cloudVoices,
    speechModels = speechModels,
    speechWordModels = speechWordModels,
    localSpeechUrl = localSpeechUrl,
)

/** These settings from the core's record; an unknown name gets the default. */
internal fun AppPreferences.toAppSettings(): AppSettings {
    val defaults = AppSettings()
    return AppSettings(
        nativeLanguage = nativeLanguage,
        fontScale = fontScale,
        lineSpacing = lineSpacing,
        theme = enumByName(theme, defaults.theme),
        readingFont = enumByName(readingFont, defaults.readingFont),
        readerPage = enumByName(readerPage, defaults.readerPage),
        wallpaperColors = wallpaperColors,
        ankiWordCard = ankiWordCard,
        speechRate = speechRate,
        speakOnTap = speakOnTap,
        hideTranslations = hideTranslations,
        phraseHintSeen = phraseHintSeen,
        doubleTapRaises = doubleTapRaises,
        speakButton = enumByName(speakButton, defaults.speakButton),
        translateButton = enumByName(translateButton, defaults.translateButton),
        voices = voices,
        librarySort = enumByName(librarySort, defaults.librarySort),
        wordSort = enumByName(wordSort, defaults.wordSort),
        vocabCheckDismissed = vocabCheckDismissed,
        setupDismissed = setupDismissed,
        formsFollowWord = formsFollowWord,
        vocabChecked = vocabChecked.toSet(),
        aiProvider = enumByName(aiProvider, defaults.aiProvider),
        aiModels = aiModels.mapNotNull { (name, id) ->
            AiProviderChoice.entries.firstOrNull { it.name == name }?.let { it to id }
        }.toMap(),
        aiFallbacks = aiFallbacks.mapNotNull { (name, ids) ->
            AiProviderChoice.entries.firstOrNull { it.name == name }?.let { it to ids }
        }.toMap(),
        explainInBookLanguage = explainInBookLanguage,
        streamExplain = !explainWhole,
        cardLayout = enumByName(cardLayout, defaults.cardLayout),
        listenStopAtChapterEnd = listenStopAtChapterEnd,
        listenWithPhone = listenWithPhone,
        listenPause = listenPause.coerceIn(0f, 2f),
        listenTwice = listenTwice,
        listenRates = listenRates,
        ankiAudio = ankiAudio,
        ankiNounArticles = ankiNounArticles,
        ankiAudioEngine = ankiAudioEngine,
        ankiAudioFallback = ankiAudioFallback,
        speechEngine = enumByName(speechEngine, defaults.speechEngine),
        phoneEngine = phoneEngine,
        cloudVoices = cloudVoices,
        speechModels = speechModels,
        speechWordModels = speechWordModels,
        localSpeechUrl = localSpeechUrl,
    )
}

private inline fun <reified E : Enum<E>> enumByName(name: String, default: E): E =
    enumValues<E>().firstOrNull { it.name == name } ?: default

/** A stored enum by its name; `default` when missing or no longer a value. */
private inline fun <reified E : Enum<E>> SharedPreferences.getEnum(key: String, default: E): E =
    getString(key, null)?.let { name -> enumValues<E>().firstOrNull { it.name == name } } ?: default
