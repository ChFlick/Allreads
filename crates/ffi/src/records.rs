//! The plain records and enums that cross into Kotlin.

use allreads_core::db::card::{Card, CardAnki, CardFields};
use allreads_core::db::term::{Status, Term};

use crate::error::AllreadsError;

/// How hard a book is for the reader: its words against the saved ones.
/// Counts are running words, except the `unique_` ones.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BookDifficulty {
    pub words: u64,
    pub new_words: u64,
    pub learning_words: u64,
    pub unique_words: u64,
    pub unique_new_words: u64,
    /// `new_words` as a share of `words`, 0 to 100.
    pub new_percent: f64,
}

impl From<allreads_core::db::progress::Difficulty> for BookDifficulty {
    fn from(d: allreads_core::db::progress::Difficulty) -> Self {
        BookDifficulty {
            words: d.words,
            new_words: d.new_words,
            learning_words: d.learning_words,
            unique_words: d.unique_words,
            unique_new_words: d.unique_new_words,
            new_percent: d.new_percent(),
        }
    }
}

/// A book's difficulty, with the book it belongs to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BookDifficultyOf {
    pub book_id: i64,
    pub difficulty: BookDifficulty,
}

/// Saved words in a language at the end of a day, for the progress chart.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DayCount {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub known: u32,
    pub learning: u32,
}

/// A language's saved-word counts for every day of the last 90, for the chart.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WordProgress {
    /// One per day up to today, oldest first; empty before any word is saved.
    pub days: Vec<DayCount>,
    pub known_this_week: u32,
}

impl From<allreads_core::db::progress::ProgressSeries> for WordProgress {
    fn from(series: allreads_core::db::progress::ProgressSeries) -> Self {
        WordProgress {
            days: series.days.into_iter().map(DayCount::from).collect(),
            known_this_week: series.known_this_week,
        }
    }
}

impl From<allreads_core::db::progress::DayCount> for DayCount {
    fn from(d: allreads_core::db::progress::DayCount) -> Self {
        DayCount {
            day: d.day,
            known: d.known,
            learning: d.learning,
        }
    }
}

/// Text written as a TXT book in app storage, ready for `import_book` once
/// the user has picked its language.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PreparedText {
    pub path: String,
    /// The book's title (its file name), e.g. the article's headline.
    pub title: String,
    /// The language the source says it is in, e.g. a web page's `fr-FR`.
    pub language: Option<String>,
}

/// Facts read from a book file before it is imported, e.g. to suggest its language.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BookMeta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub chapters: u32,
}

impl From<allreads_core::book::BookMeta> for BookMeta {
    fn from(meta: allreads_core::book::BookMeta) -> Self {
        BookMeta {
            title: meta.title,
            author: meta.author,
            language: meta.language,
            chapters: saturate_u32(meta.chapters),
        }
    }
}

/// One book on the library screen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BookSummary {
    pub id: i64,
    pub title: String,
    pub author: Option<String>,
    pub language_code: String,
    pub cover_path: Option<String>,
    pub chapter_count: u32,
    /// Where the reader stopped.
    pub chapter_index: u32,
    pub paragraph_index: u32,
    /// When the book was last read, in milliseconds since 1970; `None` if never opened.
    pub last_read_at: Option<i64>,
}

/// The result of "mark the rest of this chapter as known": the ids of the
/// words it added (their number is the count), so the marking can be undone.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MarkedKnown {
    pub term_ids: Vec<i64>,
}

/// How well a word is known, for colouring it in the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WordStatus {
    /// Not saved yet.
    New,
    /// Being learned, level 1 to 5.
    Learning {
        level: u8,
    },
    Ignored,
    WellKnown,
}

impl WordStatus {
    /// The stored status, or `None` for `New` (an unsaved word).
    pub(crate) fn to_status(self) -> Result<Option<Status>, AllreadsError> {
        match self {
            WordStatus::New => Ok(None),
            WordStatus::Learning { level } => {
                Status::learning(level)
                    .map(Some)
                    .ok_or_else(|| AllreadsError::InvalidInput {
                        reason: format!("learning level {level} is not 1 to 5"),
                    })
            }
            WordStatus::Ignored => Ok(Some(Status::Ignored)),
            WordStatus::WellKnown => Ok(Some(Status::WellKnown)),
        }
    }
}

/// A word to save from the word sheet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TermInput {
    pub language_code: String,
    /// The word or phrase as the reader saw it.
    pub text: String,
    /// Any status but `New`; use `forget_term` to un-save a word.
    pub status: WordStatus,
    pub translation: String,
    pub lemma: Option<String>,
    /// The sentence the word was met in. It becomes the word's first card, but
    /// only when the word has no card yet and is being learned (levels 1 to
    /// 4). Later sentences are added with `add_card`. Give `None` from the
    /// Words screen, where cards are edited one by one.
    pub first_card: Option<CardInput>,
    /// The notes, for the card of `first_card`'s sentence (else the first
    /// card; a card is made for them if there is none). `None` leaves notes alone.
    #[uniffi(default = None)]
    pub notes: Option<String>,
}

/// What a card says: the word's meaning in its sentence, the sentence and its
/// translation, the source and the notes. Every field may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct CardInput {
    pub meaning: String,
    pub sentence: String,
    pub sentence_translation: String,
    pub source_book: String,
    pub source_chapter: String,
    pub notes: String,
    /// The form met in the sentence when it is not the word itself ("lisait"
    /// for a card of "lire"); empty for the word itself.
    #[uniffi(default = "")]
    pub form: String,
}

impl From<CardInput> for CardFields {
    fn from(card: CardInput) -> Self {
        CardFields {
            meaning: card.meaning,
            sentence: card.sentence,
            sentence_translation: card.sentence_translation,
            source_book: card.source_book,
            source_chapter: card.source_chapter,
            notes: card.notes,
            form: card.form,
        }
    }
}

/// A saved card, as the word sheet and the Words editor show it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SavedCard {
    pub id: i64,
    pub term_id: i64,
    pub meaning: String,
    pub sentence: String,
    pub sentence_translation: String,
    pub source_book: String,
    pub source_chapter: String,
    pub notes: String,
    /// Where it stands with `AnkiDroid`.
    pub anki: CardAnkiState,
    /// The form met in the sentence, if it is not the word itself.
    #[uniffi(default = "")]
    pub form: String,
    /// Where its word (or form) stands in its sentence, to mark it.
    #[uniffi(default = [])]
    pub marks: Vec<crate::cards::TextSpan>,
    /// The card the notes of the sentence it was listed for go to.
    #[uniffi(default = false)]
    pub notes_here: bool,
}

/// Where a card stands with `AnkiDroid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CardAnkiState {
    /// Never sent and not waiting (a known word's card, or an imported word's).
    NotSent,
    /// Waiting to be sent, or sent again after an edit.
    Waiting,
    /// In `AnkiDroid` and up to date.
    Sent,
}

impl From<Card> for SavedCard {
    fn from(card: Card) -> Self {
        SavedCard {
            id: card.id,
            term_id: card.term_id,
            meaning: card.fields.meaning,
            sentence: card.fields.sentence,
            sentence_translation: card.fields.sentence_translation,
            source_book: card.fields.source_book,
            source_chapter: card.fields.source_chapter,
            notes: card.fields.notes,
            form: card.fields.form,
            marks: Vec::new(),
            notes_here: false,
            anki: match card.anki {
                CardAnki::NotSent => CardAnkiState::NotSent,
                CardAnki::Waiting => CardAnkiState::Waiting,
                CardAnki::Sent => CardAnkiState::Sent,
            },
        }
    }
}

/// A saved word, as the word sheet shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SavedTerm {
    pub id: i64,
    pub language_code: String,
    /// The term key, matching `Token::term_key`.
    pub term_key: String,
    /// The form as first seen.
    pub display_text: String,
    pub status: WordStatus,
    pub translation: String,
    pub lemma: Option<String>,
    /// Where an imported word came from, for its badge ("Anki · French
    /// vocabulary"); empty for words saved in Allreads.
    pub imported_from: String,
    /// Still waiting to be sent to `AnkiDroid` (filled by `list_terms` only).
    pub waiting_for_anki: bool,
    /// How many cards the word has, and their distinct meanings (filled by
    /// `list_terms` only).
    #[uniffi(default = 0)]
    pub card_count: u32,
    #[uniffi(default = [])]
    pub card_meanings: Vec<String>,
    /// In `AnkiDroid` with nothing waiting (filled by `list_terms` only).
    #[uniffi(default = false)]
    pub in_anki: bool,
}

impl From<Term> for SavedTerm {
    fn from(term: Term) -> Self {
        SavedTerm {
            id: term.id,
            language_code: term.language_code,
            term_key: term.text,
            display_text: term.display_text,
            status: term.status.into(),
            translation: term.translation,
            lemma: term.lemma,
            imported_from: term.imported_from,
            waiting_for_anki: false,
            in_anki: false,
            card_count: 0,
            card_meanings: Vec::new(),
        }
    }
}

/// Where a card stands in Anki's reviews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CardProgress {
    /// Not studied yet, or still in its first learning steps.
    New,
    /// In review, with this interval in days.
    Interval { days: u32 },
    /// Suspended by the user.
    Suspended,
}

impl From<CardProgress> for allreads_core::import::CardProgress {
    fn from(progress: CardProgress) -> Self {
        match progress {
            CardProgress::New => Self::New,
            CardProgress::Interval { days } => Self::Interval(days),
            CardProgress::Suspended => Self::Suspended,
        }
    }
}

/// A note or row from an import source: its fields, as in the source, and
/// its review progress when the source has one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ImportNote {
    pub fields: Vec<String>,
    pub progress: Option<CardProgress>,
}

/// Notes of one kind in an import source: an Anki note type, or a file's rows.
/// The user picks which of its `fields` holds the word and the meaning.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ImportGroup {
    /// The note type's name, or the file's.
    pub name: String,
    /// Field (or column) names, in the order of each note's fields.
    pub fields: Vec<String>,
    pub notes: Vec<ImportNote>,
}

impl From<allreads_core::import::ImportSource> for ImportGroup {
    fn from(source: allreads_core::import::ImportSource) -> Self {
        ImportGroup {
            name: source.name,
            fields: source.fields,
            notes: source
                .notes
                .into_iter()
                .map(|note| ImportNote {
                    fields: note.fields,
                    progress: note.progress.map(CardProgress::from),
                })
                .collect(),
        }
    }
}

impl From<allreads_core::import::CardProgress> for CardProgress {
    fn from(progress: allreads_core::import::CardProgress) -> Self {
        match progress {
            allreads_core::import::CardProgress::New => Self::New,
            allreads_core::import::CardProgress::Interval(days) => Self::Interval { days },
            allreads_core::import::CardProgress::Suspended => Self::Suspended,
        }
    }
}

/// A saved word whose stored dictionary form differs from the dictionary's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FormCheck {
    pub term_key: String,
    pub display_text: String,
    /// The dictionary form saved with it.
    pub stored: String,
    /// The dictionary's, or `None` when the word is its own.
    pub suggested: Option<String>,
}

/// The app's preferences, kept in the database (see
/// `allreads_core::db::preferences`). Choices among fixed values are names
/// the app's own enums spell ("Dark", "Literata").
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AppPreferences {
    pub native_language: String,
    pub font_scale: f32,
    pub line_spacing: f32,
    pub theme: String,
    pub reading_font: String,
    pub reader_page: String,
    pub wallpaper_colors: bool,
    pub anki_word_card: bool,
    pub speech_rate: f32,
    pub speak_on_tap: bool,
    pub hide_translations: bool,
    pub phrase_hint_seen: bool,
    pub double_tap_raises: bool,
    pub speak_button: String,
    pub translate_button: String,
    pub voices: std::collections::HashMap<String, String>,
    pub library_sort: String,
    pub word_sort: String,
    pub vocab_check_dismissed: bool,
    pub setup_dismissed: bool,
    pub forms_follow_word: bool,
    pub vocab_checked: Vec<String>,
    #[uniffi(default = "OpenRouter")]
    pub ai_provider: String,
    /// The model chosen for each provider, by provider name.
    pub ai_models: std::collections::HashMap<String, String>,
    /// Models to ask, in order, when a provider's chosen one is busy or down.
    pub ai_fallbacks: std::collections::HashMap<String, Vec<String>>,
    #[uniffi(default = false)]
    pub explain_in_book_language: bool,
    /// "Explain" waits for the whole answer instead of streaming it.
    #[uniffi(default = false)]
    pub explain_whole: bool,
    /// How a word's cards are listed in the Words editor: `Regular` or `Dense`.
    #[uniffi(default = "Regular")]
    pub card_layout: String,
    /// Listening stops at the end of a chapter.
    #[uniffi(default = false)]
    pub listen_stop_at_chapter_end: bool,
    /// Listening uses the phone's voice even when read-aloud uses an online one.
    #[uniffi(default = false)]
    pub listen_with_phone: bool,
    /// Seconds of silence between sentences while listening.
    #[uniffi(default = 0.3)]
    pub listen_pause: f32,
    /// Listening says each sentence twice.
    #[uniffi(default = false)]
    pub listen_twice: bool,
    /// Listening speed per book id.
    pub listen_rates: std::collections::HashMap<String, f32>,
    /// Anki cards carry a recording of their sentence.
    #[uniffi(default = false)]
    pub anki_audio: bool,
    /// A noun's card shows its article and plural ("das Haus · die Häuser").
    pub anki_noun_articles: bool,
    /// Who records the cards; empty for the read-aloud engine.
    #[uniffi(default = "")]
    pub anki_audio_engine: String,
    /// `Phone` or `Wait`, when that voice cannot record.
    #[uniffi(default = "Phone")]
    pub anki_audio_fallback: String,
    /// Who reads aloud: `Phone`, `ElevenLabs`, `Gradium`, `MiniMax`, `Cartesia`,
    /// `OpenRouter` or `Local`.
    #[uniffi(default = "Phone")]
    pub speech_engine: String,
    /// The phone's text-to-speech engine (its package); empty for the default.
    #[uniffi(default = "")]
    pub phone_engine: String,
    /// The voice chosen per service and language, keyed `ElevenLabs:fr`.
    pub cloud_voices: std::collections::HashMap<String, String>,
    /// The model chosen per service; empty for its usual one.
    pub speech_models: std::collections::HashMap<String, String>,
    /// The model for single words per service; empty for its usual one.
    pub speech_word_models: std::collections::HashMap<String, String>,
    /// The address of a local speech server.
    #[uniffi(default = "")]
    pub local_speech_url: String,
}

impl From<allreads_core::db::preferences::Preferences> for AppPreferences {
    fn from(p: allreads_core::db::preferences::Preferences) -> Self {
        AppPreferences {
            native_language: p.native_language,
            font_scale: p.font_scale,
            line_spacing: p.line_spacing,
            theme: p.theme,
            reading_font: p.reading_font,
            reader_page: p.reader_page,
            wallpaper_colors: p.wallpaper_colors,
            anki_word_card: p.anki_word_card,
            speech_rate: p.speech_rate,
            speak_on_tap: p.speak_on_tap,
            hide_translations: p.hide_translations,
            phrase_hint_seen: p.phrase_hint_seen,
            double_tap_raises: p.double_tap_raises,
            speak_button: p.speak_button,
            translate_button: p.translate_button,
            voices: p.voices.into_iter().collect(),
            library_sort: p.library_sort,
            word_sort: p.word_sort,
            vocab_check_dismissed: p.vocab_check_dismissed,
            setup_dismissed: p.setup_dismissed,
            forms_follow_word: p.forms_follow_word,
            vocab_checked: p.vocab_checked,
            ai_provider: p.ai_provider,
            ai_models: p.ai_models.into_iter().collect(),
            ai_fallbacks: p.ai_fallbacks.into_iter().collect(),
            explain_in_book_language: p.explain_in_book_language,
            explain_whole: p.explain_whole,
            card_layout: p.card_layout,
            listen_stop_at_chapter_end: p.listen_stop_at_chapter_end,
            listen_with_phone: p.listen_with_phone,
            listen_pause: p.listen_pause,
            listen_twice: p.listen_twice,
            listen_rates: p.listen_rates.into_iter().collect(),
            anki_audio: p.anki_audio,
            anki_noun_articles: p.anki_noun_articles,
            anki_audio_engine: p.anki_audio_engine,
            anki_audio_fallback: p.anki_audio_fallback,
            speech_engine: p.speech_engine,
            phone_engine: p.phone_engine,
            cloud_voices: p.cloud_voices.into_iter().collect(),
            speech_models: p.speech_models.into_iter().collect(),
            speech_word_models: p.speech_word_models.into_iter().collect(),
            local_speech_url: p.local_speech_url,
        }
    }
}

impl From<AppPreferences> for allreads_core::db::preferences::Preferences {
    fn from(p: AppPreferences) -> Self {
        allreads_core::db::preferences::Preferences {
            native_language: p.native_language,
            font_scale: p.font_scale,
            line_spacing: p.line_spacing,
            theme: p.theme,
            reading_font: p.reading_font,
            reader_page: p.reader_page,
            wallpaper_colors: p.wallpaper_colors,
            anki_word_card: p.anki_word_card,
            speech_rate: p.speech_rate,
            speak_on_tap: p.speak_on_tap,
            hide_translations: p.hide_translations,
            phrase_hint_seen: p.phrase_hint_seen,
            double_tap_raises: p.double_tap_raises,
            speak_button: p.speak_button,
            translate_button: p.translate_button,
            voices: p.voices.into_iter().collect(),
            library_sort: p.library_sort,
            word_sort: p.word_sort,
            vocab_check_dismissed: p.vocab_check_dismissed,
            setup_dismissed: p.setup_dismissed,
            forms_follow_word: p.forms_follow_word,
            vocab_checked: p.vocab_checked,
            ai_provider: p.ai_provider,
            ai_models: p.ai_models.into_iter().collect(),
            ai_fallbacks: p.ai_fallbacks.into_iter().collect(),
            ai_model: String::new(),
            explain_in_book_language: p.explain_in_book_language,
            explain_whole: p.explain_whole,
            card_layout: p.card_layout,
            listen_stop_at_chapter_end: p.listen_stop_at_chapter_end,
            listen_with_phone: p.listen_with_phone,
            listen_pause: p.listen_pause,
            listen_twice: p.listen_twice,
            listen_rates: p.listen_rates.into_iter().collect(),
            anki_audio: p.anki_audio,
            anki_noun_articles: p.anki_noun_articles,
            anki_audio_engine: p.anki_audio_engine,
            anki_audio_fallback: p.anki_audio_fallback,
            speech_engine: p.speech_engine,
            phone_engine: p.phone_engine,
            cloud_voices: p.cloud_voices.into_iter().collect(),
            speech_models: p.speech_models.into_iter().collect(),
            speech_word_models: p.speech_word_models.into_iter().collect(),
            local_speech_url: p.local_speech_url,
        }
    }
}

/// How an import treats its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ImportOptions {
    /// From Anki: the words have cards there already, so none are made.
    pub from_anki: bool,
    /// Their forms take their level in the reader ("lire" colours "lisait").
    pub forms_follow: bool,
    /// Words saved before take the import's level and meaning (redoing an import).
    pub replace: bool,
}

/// The fields an import most likely wants, as field indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ImportFieldGuess {
    pub word: Option<u32>,
    pub meaning: Option<u32>,
}

/// An import source and how many words it still has, e.g. "Anki · Refold FR1K", 1,002.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ImportSourceCount {
    pub source: String,
    pub words: u32,
}

/// A word to import, as picked from a note: the raw word and meaning fields.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ImportRow {
    pub word: String,
    pub meaning: Option<String>,
    pub progress: Option<CardProgress>,
}

/// How an import decides each word's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ImportStatus {
    /// The same status for every word, e.g. known.
    Fixed { status: WordStatus },
    /// From the card's review progress (see `import::status_for`); a row
    /// without progress gets level 1.
    FollowReviews,
}

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ImportSummary {
    pub added: u32,
    pub upgraded: u32,
    pub unchanged: u32,
    /// Rows without a usable word, and suspended cards.
    pub skipped: u32,
}

impl From<Status> for WordStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Learning(level) => WordStatus::Learning { level },
            Status::Ignored => WordStatus::Ignored,
            Status::WellKnown => WordStatus::WellKnown,
        }
    }
}

/// A word, or the spaces and punctuation between words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Token {
    pub text: String,
    /// The term key, for words only. Pass it back when saving the word.
    pub term_key: Option<String>,
    /// For words only.
    pub status: Option<WordStatus>,
    /// Sentence index within the block.
    pub sentence: u32,
    pub italic: bool,
    pub bold: bool,
    /// The saved phrase this token is part of, if any. Every token of the
    /// phrase, spaces and punctuation between its words too, carries it.
    pub phrase: Option<PhraseMark>,
    /// Taken for a name ("Gregor"): not marked as new, left out of the difficulty.
    pub name: bool,
    /// A form whose dictionary form is saved ("lisait" with "lire" saved):
    /// counted as known in the chapter's share of new words.
    pub form_of_saved: bool,
    /// The dictionary form this word's level comes from, when it has none of
    /// its own and word forms follow their word ("lire" for "lisait").
    #[uniffi(default = None)]
    pub follows: Option<String>,
}

/// One occurrence of a saved phrase in a chapter.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PhraseMark {
    /// Unique within the chapter, so two occurrences side by side stay apart.
    pub id: u32,
    /// The phrase's term key, for looking it up or saving it again.
    pub term_key: String,
    pub status: WordStatus,
}

/// A phrase from the offline dictionary around a tapped word.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PhraseSuggestion {
    /// Its first and last word, as indexes into the words passed in.
    pub first_word: u32,
    pub last_word: u32,
    /// As the dictionary writes it, e.g. "pierre précieuse".
    pub text: String,
    pub term_key: String,
    /// Its first meaning, e.g. "gemstone".
    pub gloss: String,
}

/// A heading or paragraph.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChapterBlock {
    /// 1 to 6 for a heading, `None` for a paragraph.
    pub heading_level: Option<u8>,
    pub tokens: Vec<Token>,
}

/// A chapter ready to render.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Chapter {
    pub book_id: i64,
    pub index: u32,
    pub blocks: Vec<ChapterBlock>,
    /// The chapter's share of new words, as the reader shows it (names left
    /// out unless saved; phrases and forms coloured through their word count
    /// as known).
    pub difficulty: BookDifficulty,
    /// Each word's own level, by term key (names and forms coloured through
    /// their word left out), to compare with later for the chapter-end card.
    pub word_statuses: std::collections::HashMap<String, WordStatus>,
}

/// What changed in a chapter since it was opened (see `chapter_summary`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ChapterSummary {
    pub saved: u32,
    pub raised: u32,
    pub still_new: u32,
}

/// What the app needs to know about a language.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LanguageInfo {
    pub code: String,
    pub name: String,
    /// A web dictionary with `{term}` for the word, or empty for none.
    pub dictionary_url: String,
    /// The text-to-speech locale, e.g. `fr-FR`.
    pub tts_locale: String,
    pub right_to_left: bool,
}

/// A working DeepL key, with its monthly usage when DeepL shares it. A key
/// that may translate but not read usage (a scoped key) has no usage numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct DeepLKeyStatus {
    pub characters_used: Option<u64>,
    pub character_limit: Option<u64>,
}

/// A machine translation, and whether it came from the cache (free and instant).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Translation {
    pub text: String,
    pub from_cache: bool,
}

/// Converts a count to `u32`, clamping instead of wrapping.
pub(crate) fn saturate_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// One card of an Anki note type.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AnkiCardTemplate {
    pub name: String,
    pub front: String,
    pub back: String,
}

/// The Anki note type for one language, to create in `AnkiDroid` once.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AnkiNoteType {
    pub name: String,
    pub fields: Vec<String>,
    pub cards: Vec<AnkiCardTemplate>,
    pub css: String,
}

impl From<allreads_core::anki::NoteType> for AnkiNoteType {
    fn from(note_type: allreads_core::anki::NoteType) -> Self {
        AnkiNoteType {
            name: note_type.name,
            fields: note_type.fields,
            cards: note_type
                .cards
                .into_iter()
                .map(|card| AnkiCardTemplate {
                    name: card.name,
                    front: card.front,
                    back: card.back,
                })
                .collect(),
            css: note_type.css,
        }
    }
}

/// A note waiting to go to `AnkiDroid`: add it when `note_id` is `None`,
/// otherwise update that note. Fields follow `AnkiNoteType::fields`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AnkiNote {
    pub term_id: i64,
    /// The card the note is made from.
    pub card_id: i64,
    /// Pass back to `record_anki_push`.
    pub queue_id: i64,
    pub language_code: String,
    pub note_id: Option<i64>,
    pub fields: Vec<String>,
    pub tags: Vec<String>,
    /// The note type version it goes as (1, or 2 with the Audio field last);
    /// pass back to `record_anki_push`.
    pub version: u8,
    /// The sentence as plain text, to record.
    pub audio_text: String,
    /// A version 2 note whose card has no recording yet.
    pub needs_audio: bool,
}

impl From<allreads_core::anki::AnkiNote> for AnkiNote {
    fn from(note: allreads_core::anki::AnkiNote) -> Self {
        AnkiNote {
            term_id: note.term_id,
            card_id: note.card_id,
            queue_id: note.queue_id,
            language_code: note.language_code,
            note_id: note.note_id,
            fields: note.fields,
            tags: note.tags,
            version: note.version,
            audio_text: note.audio_text,
            needs_audio: note.needs_audio,
        }
    }
}

/// A dictionary offered for download, from the published manifest.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AvailableDictionary {
    /// e.g. `fr-en`.
    pub pair: String,
    /// The book language it is for, e.g. `fr`.
    pub language_code: String,
    pub url: String,
    pub built: String,
    pub download_bytes: u64,
    pub installed_bytes: u64,
    /// Pass back to `install_dictionary`.
    pub sha256: String,
    /// The word-frequency source in the file, if any: it supports the vocabulary check.
    #[uniffi(default = None)]
    pub frequency_source: Option<String>,
}

impl From<allreads_core::dictionary::AvailableDictionary> for AvailableDictionary {
    fn from(d: allreads_core::dictionary::AvailableDictionary) -> Self {
        AvailableDictionary {
            pair: d.pair,
            language_code: d.language,
            url: d.url,
            built: d.built,
            download_bytes: d.download_bytes,
            installed_bytes: d.installed_bytes,
            sha256: d.sha256,
            frequency_source: d.frequencies,
        }
    }
}

/// An installed dictionary, for Settings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InstalledDictionary {
    pub pair: String,
    pub built: String,
    pub bytes: u64,
}

impl From<allreads_core::dictionary::InstalledDictionary> for InstalledDictionary {
    fn from(d: allreads_core::dictionary::InstalledDictionary) -> Self {
        InstalledDictionary {
            pair: d.pair,
            built: d.built,
            bytes: d.bytes,
        }
    }
}

/// A headword: "lit" (noun), /li/, with its meanings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictionaryEntry {
    pub word: String,
    pub part_of_speech: String,
    pub ipa: String,
    pub senses: Vec<String>,
    /// Words in the book's language with the same meaning.
    pub synonyms: Vec<String>,
    /// A noun with its article and plural, e.g. "das Haus · die Häuser";
    /// empty for other words or when the dictionary has no gender.
    pub noun_line: String,
}

/// One part of a compound the dictionary does not know, e.g. "Bahnhof" in
/// "Bahnhofsuhr", with its first meaning.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CompoundPart {
    pub word: String,
    pub meaning: String,
}

/// The word is a form of `lemma`, e.g. "lisait" of "lire".
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictionaryForm {
    pub lemma: String,
    pub part_of_speech: String,
    /// Readings separated by "; ", e.g. "imperfect indicative singular third-person".
    pub tags: String,
    /// The readings as a reader would write them: "imperfect indicative, 3rd sg.".
    #[uniffi(default = "")]
    pub readings: String,
    /// The dictionary form's first meaning ("to read"), if the dictionary has one.
    #[uniffi(default = None)]
    pub meaning: Option<String>,
}

/// What the offline dictionary says about a word.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictionaryLookup {
    pub entries: Vec<DictionaryEntry>,
    pub forms: Vec<DictionaryForm>,
    /// The dictionary form to prefill the Lemma field with, if any.
    pub suggested_lemma: Option<String>,
    /// The form to send to a translator: "coq" for a capitalised "Coq" the
    /// dictionary knows as a common word, else the word as looked up.
    pub common_form: String,
    /// The parts of a compound the dictionary does not know ("Bahnhof",
    /// "Uhr"); empty otherwise.
    pub compound: Vec<CompoundPart>,
    /// Definitions in the book's language, from the separate definitions
    /// file (`fr-fr`): the word's own, then its dictionary forms'. Empty
    /// when that file is not installed.
    pub definitions: Vec<Definition>,
}

/// A word's definitions in its own language, e.g. "lit" (noun): "Meuble sur
/// lequel on se couche pour dormir…".
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Definition {
    pub word: String,
    pub part_of_speech: String,
    pub senses: Vec<String>,
}

impl DictionaryLookup {
    /// A lookup as the word drawer shows it, with the form to translate.
    pub(crate) fn new(
        lookup: allreads_core::dictionary::Lookup,
        common_form: String,
        language_code: &str,
        compound: Vec<CompoundPart>,
    ) -> Self {
        let suggested_lemma = lookup.suggested_lemma().map(str::to_string);
        DictionaryLookup {
            entries: lookup
                .entries
                .into_iter()
                .map(|e| DictionaryEntry {
                    noun_line: allreads_core::nouns::noun_line(
                        &e.word,
                        &e.gender,
                        &e.plural,
                        language_code,
                    )
                    .unwrap_or_default(),
                    word: e.word,
                    part_of_speech: e.pos,
                    ipa: e.ipa,
                    senses: e.senses,
                    synonyms: e.synonyms,
                })
                .collect(),
            forms: lookup
                .forms
                .into_iter()
                .map(|f| DictionaryForm {
                    lemma: f.lemma,
                    part_of_speech: f.pos,
                    readings: allreads_core::dictionary::describe_readings(&f.tags),
                    tags: f.tags,
                    meaning: f.meaning,
                })
                .collect(),
            suggested_lemma,
            common_form,
            compound,
            definitions: Vec::new(),
        }
    }
}

/// A book in a downloaded catalog, with how well it fits the saved words.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CatalogBook {
    /// The source's number for the book.
    pub id: i64,
    pub title: String,
    pub author: String,
    pub subjects: Vec<String>,
    /// Where `Get` downloads the EPUB from.
    pub url: String,
    pub year: Option<i32>,
    pub popularity: u32,
    /// The same numbers as a library book's difficulty.
    pub difficulty: BookDifficulty,
    /// New words (by dictionary form) met five times or more in the book.
    pub worth_learning: u32,
}

/// A new word of a catalog book and how often it occurs there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CatalogWord {
    /// The word's dictionary form, as a term key.
    pub word: String,
    pub count: u32,
}

/// A book catalog offered for download.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AvailableCatalog {
    pub language_code: String,
    pub url: String,
    pub built: String,
    pub books: u32,
    pub download_bytes: u64,
    pub installed_bytes: u64,
    /// Pass back to `install_catalog`.
    pub sha256: String,
}

impl From<allreads_core::catalog::AvailableCatalog> for AvailableCatalog {
    fn from(c: allreads_core::catalog::AvailableCatalog) -> Self {
        AvailableCatalog {
            language_code: c.language,
            url: c.url,
            built: c.built,
            books: c.books,
            download_bytes: c.download_bytes,
            installed_bytes: c.installed_bytes,
            sha256: c.sha256,
        }
    }
}

/// An installed book catalog, for Settings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct InstalledCatalog {
    pub language_code: String,
    pub built: String,
    pub books: u32,
    pub bytes: u64,
}

impl From<allreads_core::catalog::InstalledCatalog> for InstalledCatalog {
    fn from(c: allreads_core::catalog::InstalledCatalog) -> Self {
        InstalledCatalog {
            language_code: c.language,
            built: c.built,
            books: c.books,
            bytes: c.bytes,
        }
    }
}
