//! The app's preferences (reading, appearance, what the library offers),
//! kept in the database with the reader's data, so a backup holds them too.
//! Stored as one JSON value; a field missing from an older value gets its
//! default, so new preferences need no migration.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Database, DbError};

/// The settings key of the stored preferences.
const PREFERENCES_KEY: &str = "preferences";

/// The app's preferences. Choices among fixed values (theme, font, sort
/// orders) are stored by name, as the app's own enums spell them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The language DeepL translates into, e.g. `en`.
    pub native_language: String,
    pub font_scale: f32,
    pub line_spacing: f32,
    /// `System`, `Light` or `Dark`.
    pub theme: String,
    /// `Literata`, `Serif` or `Sans`.
    pub reading_font: String,
    /// `App`, `Sepia` or `Black`.
    pub reader_page: String,
    /// Android 12+: the wallpaper's colours instead of the app's own.
    pub wallpaper_colors: bool,
    /// A word → meaning card next to the sentence card in new note types.
    pub anki_word_card: bool,
    /// Read-aloud speed, 1.0 is normal.
    pub speech_rate: f32,
    pub speak_on_tap: bool,
    /// The word drawer shows synonyms and hides translations until revealed.
    pub hide_translations: bool,
    /// The drawer's one-time tip about long-press and drag was dismissed.
    pub phrase_hint_seen: bool,
    /// A double tap on a learning word raises its level.
    pub double_tap_raises: bool,
    /// Where the read-aloud button sits next to each sentence: `Left`, `Right` or `Off`.
    pub speak_button: String,
    /// Where the translate button sits next to each sentence: `Left`, `Right` or `Off`.
    pub translate_button: String,
    /// The voice chosen per language code.
    pub voices: BTreeMap<String, String>,
    /// The library's order: `Recent`, `Added`, `Title` or `Author`.
    pub library_sort: String,
    /// The word list's order: `Recent`, `Alphabetical` or `Level`.
    pub word_sort: String,
    /// The library's vocabulary-check card was dismissed.
    pub vocab_check_dismissed: bool,
    /// The library's getting-started card was hidden.
    pub setup_dismissed: bool,
    /// Word forms take their word's level ("lisait" through "lire").
    pub forms_follow_word: bool,
    /// Languages a vocabulary check was finished in.
    pub vocab_checked: Vec<String>,
    /// The provider "Explain" uses: `OpenRouter` or `Google`.
    pub ai_provider: String,
    /// The model chosen for each provider (provider → the model's id), so
    /// switching back keeps the earlier choice.
    pub ai_models: BTreeMap<String, String>,
    /// Models to ask, in order, when a provider's chosen one is busy or down.
    pub ai_fallbacks: BTreeMap<String, Vec<String>>,
    /// The model chosen before models were kept per provider (always an
    /// OpenRouter one); moved into `ai_models` when read.
    #[serde(skip_serializing)]
    pub ai_model: String,
    /// "Explain" answers in the book's language instead of the native one.
    pub explain_in_book_language: bool,
    /// "Explain" waits for the whole answer instead of showing it while it is
    /// written (streaming is the default; the old `stream_explain`, off for
    /// everyone who had it, is no longer read).
    pub explain_whole: bool,
    /// How a word's cards are listed in the Words editor: `Regular` (tiles) or `Dense` (rows).
    pub card_layout: String,
    /// Listening stops at the end of a chapter instead of going on to the next.
    pub listen_stop_at_chapter_end: bool,
    /// Listening uses the phone's voice even when read-aloud uses an online one.
    pub listen_with_phone: bool,
    /// Seconds of silence between sentences while listening.
    pub listen_pause: f32,
    /// Listening says each sentence twice (shadowing).
    pub listen_twice: bool,
    /// Listening speed per book (book id → rate); a book without one uses `speech_rate`.
    pub listen_rates: BTreeMap<String, f32>,
    /// Anki cards carry a recording of their sentence.
    pub anki_audio: bool,
    /// A noun's card shows its article and plural ("das Haus · die Häuser").
    pub anki_noun_articles: bool,
    /// Who records the cards' sentences (a `speech_engine` value); empty for the read-aloud engine.
    pub anki_audio_engine: String,
    /// When that voice cannot record: `Phone` (use the phone's voice) or `Wait` (keep the card queued).
    pub anki_audio_fallback: String,
    /// Who reads aloud: `Phone`, `ElevenLabs`, `Gradium`, `MiniMax`, `Cartesia`,
    /// `OpenRouter` or `Local`.
    pub speech_engine: String,
    /// The phone's text-to-speech engine to use (its package); empty for the default.
    pub phone_engine: String,
    /// The voice chosen per service and language, keyed `ElevenLabs:fr`.
    pub cloud_voices: BTreeMap<String, String>,
    /// The model chosen per service, keyed by its name; empty for its usual one.
    pub speech_models: BTreeMap<String, String>,
    /// The model for single words and short phrases per service (one that can
    /// be told the language); empty for its usual one.
    pub speech_word_models: BTreeMap<String, String>,
    /// The address of a local speech server, e.g. `http://192.168.1.20:8880/v1`.
    pub local_speech_url: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            native_language: "en".into(),
            font_scale: 1.0,
            line_spacing: 1.4,
            theme: "System".into(),
            reading_font: "Literata".into(),
            reader_page: "App".into(),
            wallpaper_colors: false,
            anki_word_card: false,
            speech_rate: 1.0,
            speak_on_tap: false,
            hide_translations: false,
            phrase_hint_seen: false,
            double_tap_raises: true,
            speak_button: "Left".into(),
            translate_button: "Right".into(),
            voices: BTreeMap::new(),
            library_sort: "Recent".into(),
            word_sort: "Recent".into(),
            vocab_check_dismissed: false,
            setup_dismissed: false,
            forms_follow_word: true,
            vocab_checked: Vec::new(),
            ai_provider: "OpenRouter".into(),
            ai_models: BTreeMap::new(),
            ai_fallbacks: BTreeMap::new(),
            ai_model: String::new(),
            explain_in_book_language: false,
            explain_whole: false,
            card_layout: "Regular".into(),
            listen_stop_at_chapter_end: false,
            listen_with_phone: false,
            listen_pause: 0.3,
            listen_twice: false,
            listen_rates: BTreeMap::new(),
            anki_audio: false,
            anki_noun_articles: true,
            anki_audio_engine: String::new(),
            anki_audio_fallback: "Phone".into(),
            speech_engine: "Phone".into(),
            phone_engine: String::new(),
            cloud_voices: BTreeMap::new(),
            speech_models: BTreeMap::new(),
            speech_word_models: BTreeMap::new(),
            local_speech_url: String::new(),
        }
    }
}

impl Database {
    /// The stored preferences, or `None` if none were ever stored (a new
    /// install, or one from before preferences moved into the database).
    ///
    /// # Errors
    /// Returns a database error if the setting cannot be read.
    pub fn stored_preferences(&self) -> Result<Option<Preferences>, DbError> {
        let Some(json) = self.setting(PREFERENCES_KEY)? else {
            return Ok(None);
        };
        // A damaged value falls back to the defaults rather than failing the app.
        let mut preferences: Preferences = serde_json::from_str(&json).unwrap_or_default();
        let old = std::mem::take(&mut preferences.ai_model);
        if !old.is_empty() {
            preferences
                .ai_models
                .entry("OpenRouter".to_string())
                .or_insert(old);
        }
        Ok(Some(preferences))
    }

    /// The preferences, with defaults when none were stored.
    ///
    /// # Errors
    /// Returns a database error if the setting cannot be read.
    pub fn preferences(&self) -> Result<Preferences, DbError> {
        Ok(self.stored_preferences()?.unwrap_or_default())
    }

    /// Stores the preferences.
    ///
    /// # Errors
    /// Returns a database error if the setting cannot be written.
    pub fn set_preferences(&self, preferences: &Preferences) -> Result<(), DbError> {
        let json =
            serde_json::to_string(preferences).map_err(|e| DbError::InvalidValue(e.to_string()))?;
        self.set_setting(PREFERENCES_KEY, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests_support::test_database;

    #[test]
    fn a_model_chosen_before_is_kept_for_openrouter() {
        let db = test_database();
        db.set_setting(PREFERENCES_KEY, r#"{"ai_model":"some/model:free"}"#)
            .unwrap();
        let read = db.preferences().unwrap();
        assert_eq!(read.ai_models["OpenRouter"], "some/model:free");
        assert!(read.ai_model.is_empty());
        db.set_preferences(&read).unwrap();
        assert!(!db
            .setting(PREFERENCES_KEY)
            .unwrap()
            .unwrap()
            .contains("\"ai_model\""));
    }

    #[test]
    fn preferences_round_trip_and_missing_fields_get_defaults() {
        let db = test_database();
        assert_eq!(db.stored_preferences().unwrap(), None);
        assert_eq!(db.preferences().unwrap(), Preferences::default());
        let changed = Preferences {
            theme: "Dark".into(),
            voices: [("fr".to_string(), "fr-fr-x-vlf".to_string())].into(),
            vocab_checked: vec!["fr".into()],
            ..Preferences::default()
        };
        db.set_preferences(&changed).unwrap();
        assert_eq!(db.preferences().unwrap(), changed);
        // An older value without newer fields: the rest are defaults.
        db.set_setting(PREFERENCES_KEY, r#"{"theme":"Light"}"#)
            .unwrap();
        let read = db.preferences().unwrap();
        assert_eq!(read.theme, "Light");
        assert!(read.forms_follow_word);
        assert_eq!(read.speak_button, "Left");
        assert_eq!(read.translate_button, "Right");
    }
}
