//! `App`'s calls for sending cards to `AnkiDroid`: the queue, what was sent,
//! and the deck and note types used.

use std::collections::HashMap;

use allreads_core::text::LanguageRules;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{saturate_u32, AnkiNote, AnkiNoteType};

pub(crate) const ANKI_DECK: &str = "anki.deck";

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// The Anki note type for a language. Kotlin creates it in `AnkiDroid`
    /// once and stores its id with `set_anki_model_id`.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language.
    pub fn anki_note_type(
        &self,
        language_code: String,
        include_word_card: bool,
        version: u8,
    ) -> Result<AnkiNoteType, AllreadsError> {
        let language =
            self.db()?
                .language(&language_code)?
                .ok_or_else(|| AllreadsError::Missing {
                    what: format!("language {language_code}"),
                })?;
        Ok(allreads_core::anki::note_type_version(&language, include_word_card, version).into())
    }

    /// Every note waiting to go to `AnkiDroid`, oldest first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_notes(&self) -> Result<Vec<AnkiNote>, AllreadsError> {
        // A card met as a form ("lisait" of "lire") describes the form: its
        // grammar from the offline dictionary, with the base form behind a tap.
        let describe = |form: &allreads_core::anki::FormOnCard| -> Option<String> {
            let base = form.base.trim().to_lowercase();
            let readings = self
                .with_dictionary(&form.language_code, |dict| dict.lookup(&form.form_key))
                .ok()
                .flatten()
                .and_then(|lookup| {
                    lookup
                        .forms
                        .into_iter()
                        .find(|f| f.lemma.trim().to_lowercase() == base)
                        .map(|f| allreads_core::dictionary::describe_readings(&f.tags))
                })
                .unwrap_or_default();
            Some(allreads_core::anki::form_field(&readings, &form.base))
        };
        // A noun shows its article and plural ("das Haus · die Häuser"), if switched on.
        let articles = self.db()?.preferences()?.anki_noun_articles;
        // Rules read before the queue, which holds the database lock while it runs.
        let rules: HashMap<String, LanguageRules> = self
            .db()?
            .languages()?
            .iter()
            .filter_map(|l| Some((l.code.clone(), LanguageRules::new(l).ok()?)))
            .collect();
        let noun = |word: &str, language_code: &str| -> Option<(String, String)> {
            if !articles {
                return None;
            }
            let key = rules.get(language_code)?.key(word);
            self.with_dictionary(language_code, |dict| dict.noun(word, &key))
                .ok()
                .flatten()
                .flatten()
        };
        // A word's dictionary forms, so a split verb's parts are bold ("kam … zurück").
        let lemmas = |key: &str, language_code: &str| -> Vec<String> {
            self.with_dictionary(language_code, |dict| dict.word_kinds(key))
                .ok()
                .flatten()
                .map(|kinds| kinds.lemmas)
                .unwrap_or_default()
        };
        Ok(allreads_core::anki::pending_notes_with_dictionary(
            &*self.db()?,
            &describe,
            &noun,
            &lemmas,
        )?
        .into_iter()
        .map(AnkiNote::from)
        .collect())
    }

    /// Records that a note reached `AnkiDroid`, so it leaves the queue and
    /// later edits update the same note. Pass the note's `queue_id`: a word
    /// edited during the push stays queued.
    ///
    /// # Errors
    /// Returns `Missing` if the term no longer exists.
    pub fn record_anki_push(
        &self,
        card_id: i64,
        queue_id: i64,
        note_id: i64,
        deck_id: i64,
        version: u8,
    ) -> Result<(), AllreadsError> {
        Ok(self
            .db()?
            .record_anki_push(card_id, queue_id, note_id, deck_id, version)?)
    }

    /// Saves the `[sound:…]` text `AnkiDroid` gave for a card's recording; the
    /// card is never recorded again.
    ///
    /// # Errors
    /// Returns `Missing` if the card no longer exists.
    pub fn set_card_audio(&self, card_id: i64, audio: String) -> Result<(), AllreadsError> {
        Ok(self.db()?.set_card_audio(card_id, &audio)?)
    }

    /// Queued cards still waiting for their recording.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn cards_waiting_for_audio(&self) -> Result<u32, AllreadsError> {
        Ok(self.db()?.cards_waiting_for_audio()?)
    }

    /// Lets the cards waiting for a recording go without one.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn send_waiting_without_audio(&self) -> Result<(), AllreadsError> {
        Ok(self.db()?.send_waiting_without_audio()?)
    }

    /// How many notes Allreads has in `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_note_count(&self) -> Result<u32, AllreadsError> {
        Ok(self.db()?.anki_note_count()?)
    }

    /// Forgets every note Allreads sent to `AnkiDroid` and queues their cards
    /// again as new notes with audio. Returns the note ids to delete in `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn recreate_anki_notes(&self) -> Result<Vec<i64>, AllreadsError> {
        Ok(self.db()?.recreate_anki_notes()?)
    }

    /// Note ids of forgotten words whose cards should now be suspended in
    /// `AnkiDroid`: forgotten at least `min_age_seconds` ago, after the Undo window.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_suspends(&self, min_age_seconds: u32) -> Result<Vec<i64>, AllreadsError> {
        Ok(self.db()?.pending_anki_suspends(min_age_seconds)?)
    }

    /// The cards of `note_id` were suspended (or the note is gone): done.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn record_anki_suspended(&self, note_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.record_anki_suspended(note_id)?)
    }

    /// How many words are waiting to go to `AnkiDroid`, for Settings.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_count(&self) -> Result<u32, AllreadsError> {
        Ok(saturate_u32(self.db()?.anki_queue()?.len()))
    }

    /// Records a failed push of a card; the card stays queued for the next try.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn record_anki_failure(&self, card_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.record_anki_attempt(card_id)?)
    }

    /// The `AnkiDroid` deck chosen in Settings, if any.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_deck_id(&self) -> Result<Option<i64>, AllreadsError> {
        self.setting_id(ANKI_DECK)
    }

    /// Stores the `AnkiDroid` deck chosen in Settings.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_anki_deck_id(&self, deck_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.set_setting(ANKI_DECK, &deck_id.to_string())?)
    }

    /// The `AnkiDroid` note type id made for a language, if any.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_model_id(&self, language_code: String) -> Result<Option<i64>, AllreadsError> {
        self.setting_id(&model_key(&language_code))
    }

    /// Stores the `AnkiDroid` note type id made for a language.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_anki_model_id(
        &self,
        language_code: String,
        model_id: i64,
    ) -> Result<(), AllreadsError> {
        Ok(self
            .db()?
            .set_setting(&model_key(&language_code), &model_id.to_string())?)
    }
}

fn model_key(language_code: &str) -> String {
    format!("anki.model.{}", language_code.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{CardInput, TermInput, WordStatus};
    use crate::test_support::*;

    #[test]
    fn a_card_made_from_a_form_is_described_on_its_note() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lire", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.add_card(
            word.id,
            CardInput {
                meaning: "was reading".into(),
                sentence: "Elle lisait chaque papier.".into(),
                form: "lisait".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!(note.fields[0], "lisait");
        // Without the offline dictionary there is no grammar, only the base form behind the tap.
        assert!(note.fields[1].contains("<summary>Base form</summary><b>lire</b>"));
        assert_eq!(app.cards_for_term(word.id).unwrap()[0].form, "lisait");
    }

    #[test]
    fn an_edited_or_deleted_card_reaches_the_anki_queue() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        let card = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "bed".into(),
                    sentence: "Il dort dans son lit.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        let queued = app.pending_anki_notes().unwrap();
        app.record_anki_push(card, queued[0].queue_id, 900, 1, 1)
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());

        // Edited in the Words editor: its note is updated.
        app.update_card(
            card,
            CardInput {
                meaning: "bunk".into(),
                sentence: "Il dort dans son lit.".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].note_id, Some(900));
        assert_eq!(notes[0].fields[2], "bunk");

        // Deleted: its note is suspended after the Undo window.
        app.delete_card(card).unwrap();
        assert!(app.cards_for_term(word.id).unwrap().is_empty());
        assert_eq!(app.pending_anki_suspends(0).unwrap(), [900]);
    }

    #[test]
    fn a_new_card_goes_as_version_two_with_its_recording() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(TermInput {
            first_card: Some(CardInput {
                meaning: "bed".into(),
                sentence: "Il dort dans son lit.".into(),
                ..CardInput::default()
            }),
            ..input("lit", WordStatus::Learning { level: 2 })
        })
        .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!((note.version, note.needs_audio), (2, true));
        assert_eq!(note.audio_text, "Il dort dans son lit.");
        assert_eq!(app.cards_waiting_for_audio().unwrap(), 1);
        app.set_card_audio(note.card_id, "[sound:lit.mp3]".into())
            .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!(
            note.fields.last().map(String::as_str),
            Some("[sound:lit.mp3]")
        );
        assert!(!note.needs_audio);
        app.record_anki_push(note.card_id, note.queue_id, 901, 1, 2)
            .unwrap();

        assert_eq!(app.recreate_anki_notes().unwrap(), [901]);
        let again = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!((again.note_id, again.needs_audio), (None, true));
        let v2 = app.anki_note_type("fr".into(), false, 2).unwrap();
        assert_eq!(v2.name, "Allreads v2 (French)");
        assert_eq!(v2.fields.last().map(String::as_str), Some("Audio"));
    }

    #[test]
    fn saved_words_wait_for_anki_with_their_sentence() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let saved = app
            .save_term(TermInput {
                first_card: Some(CardInput {
                    meaning: "man".into(),
                    sentence: "L’homme s’arrêta.".into(),
                    sentence_translation: "The man stopped.".into(),
                    source_book: "Le Livre".into(),
                    source_chapter: "Un".into(),
                    ..CardInput::default()
                }),
                ..input("homme", WordStatus::Learning { level: 1 })
            })
            .unwrap();
        app.save_term(input("le", WordStatus::WellKnown)).unwrap();
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(app.pending_anki_count().unwrap(), 1);
        assert_eq!(notes[0].term_id, saved.id);
        assert_eq!(notes[0].fields[3], "L’<b>homme</b> s’arrêta.");
        assert_eq!(notes[0].fields[5], "Le Livre — Un");

        app.record_anki_push(notes[0].card_id, notes[0].queue_id, 55, 1, 1)
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());
        // Re-saving from the Words screen keeps the sentence and leaves the card alone.
        app.save_term(input("homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());
        // Editing the card sends its note again, as an update of note 55.
        let db = app.db().unwrap();
        let card = db.cards_for_term(saved.id).unwrap()[0].id;
        let mut fields = db.card(card).unwrap().unwrap().fields;
        fields.notes = "edited".into();
        db.update_card(card, &fields).unwrap();
        drop(db);
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes[0].note_id, Some(55));
        assert_eq!(notes[0].fields[4], "The man stopped.");
        app.record_anki_failure(notes[0].card_id).unwrap();
    }

    #[test]
    fn anki_note_types_and_ids_are_per_language() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let note_type = app.anki_note_type("fr".into(), true, 1).unwrap();
        assert_eq!(note_type.name, "Allreads (French)");
        assert_eq!(note_type.cards.len(), 2);
        assert!(matches!(
            app.anki_note_type("xx".into(), false, 1),
            Err(AllreadsError::Missing { .. })
        ));

        assert_eq!(app.anki_deck_id().unwrap(), None);
        app.set_anki_deck_id(12).unwrap();
        app.set_anki_model_id("fr".into(), 34).unwrap();
        let app = new_app(&dir);
        assert_eq!(app.anki_deck_id().unwrap(), Some(12));
        assert_eq!(app.anki_model_id("FR".into()).unwrap(), Some(34));
        assert_eq!(app.anki_model_id("de".into()).unwrap(), None);
    }
}
