//! `App`'s calls for saved words and their cards.

use allreads_core::db::card::CardFields;
use allreads_core::db::term::NewTerm;
use allreads_core::dictionary::common_form_in;

use crate::anki::ANKI_DECK;
use crate::app::App;
use crate::error::{lock, AllreadsError};
use crate::records::{CardInput, SavedCard, SavedTerm, TermInput, WordProgress, WordStatus};

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Every saved word in a language, sorted by term key, for the Words
    /// screen, each saying whether it still waits to go to `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn list_terms(&self, language_code: String) -> Result<Vec<SavedTerm>, AllreadsError> {
        // Words only wait for AnkiDroid once a deck is chosen; read before
        // locking the database, as `setting_id` locks it too.
        let anki_in_use = self.setting_id(ANKI_DECK)?.is_some();
        let db = self.db()?;
        let waiting = if anki_in_use {
            db.waiting_for_anki(&language_code)?
        } else {
            Default::default()
        };
        let in_anki = if anki_in_use {
            db.words_in_anki(&language_code)?
        } else {
            Default::default()
        };
        let terms = db.terms(&language_code)?;
        let summaries = db.card_summaries(&language_code)?;
        let listed = terms
            .iter()
            .map(|term| allreads_core::arrange::ListedWord {
                id: term.id,
                term_key: term.text.clone(),
                translation: term.translation.clone(),
                status: term.status,
                lemma: term.lemma.clone(),
                imported_from: term.imported_from.clone(),
                waiting_for_anki: waiting.contains(&term.id),
                in_anki: in_anki.contains(&term.id),
                card_meanings: summaries
                    .get(&term.id)
                    .map(|summary| summary.meanings.clone())
                    .unwrap_or_default(),
            })
            .collect();
        lock(&self.listed_words).insert(language_code, listed);
        Ok(terms
            .into_iter()
            .map(|term| {
                let queued = waiting.contains(&term.id);
                let summary = summaries.get(&term.id).cloned().unwrap_or_default();
                SavedTerm {
                    waiting_for_anki: queued,
                    in_anki: in_anki.contains(&term.id),
                    card_count: u32::try_from(summary.count).unwrap_or(u32::MAX),
                    card_meanings: summary.meanings,
                    ..SavedTerm::from(term)
                }
            })
            .collect())
    }

    /// The languages for the Words tab: those of the books and of the saved
    /// words, the most recently read first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn word_language_codes(&self) -> Result<Vec<String>, AllreadsError> {
        Ok(self.db()?.word_languages()?)
    }

    /// Changes only a saved word's status, e.g. a double tap raising its level;
    /// its translation, notes and card stay. Returns the old status for undo,
    /// or `None` if the word is not saved.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `InvalidInput` for a
    /// learning level outside 1 to 5.
    pub fn set_term_status(
        &self,
        language_code: String,
        text: String,
        status: WordStatus,
    ) -> Result<Option<WordStatus>, AllreadsError> {
        let status = status
            .to_status()?
            .ok_or_else(|| AllreadsError::InvalidInput {
                reason: "use forget_term to un-save a word".into(),
            })?;
        Ok(self
            .db()?
            .set_term_status(&language_code, &text, status)?
            .map(WordStatus::from))
    }

    /// A language's saved-word counts for each of the last 90 days, with the
    /// known words gained this week, for the progress chart.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn word_progress(&self, language_code: String) -> Result<WordProgress, AllreadsError> {
        Ok(self.db()?.word_progress(&language_code, 90)?.into())
    }

    /// Saves a word (or phrase) with its status and translation. Saving a word
    /// that is already saved updates it. Call `open_chapter` again afterwards to
    /// recolour every occurrence.
    ///
    /// # Errors
    /// Returns `InvalidInput` for an empty word, the `New` status or a bad level,
    /// and `Missing` for an unknown language.
    pub fn save_term(&self, input: TermInput) -> Result<SavedTerm, AllreadsError> {
        let status = input
            .status
            .to_status()?
            .ok_or_else(|| AllreadsError::InvalidInput {
                reason: "a saved word cannot be New; use forget_term".into(),
            })?;
        // "Coq" at a sentence start is saved as "coq" when the dictionary knows
        // the common word; names and words it does not know stay as written.
        let text = {
            let key = self
                .db()?
                .term_key(&input.language_code, input.text.trim())?;
            let kinds = match key {
                Some(key) => self.with_dictionary(&input.language_code, |d| d.word_kinds(&key))?,
                None => None,
            };
            // "das Lesen" inside a German sentence keeps its capital.
            let sentence = input
                .first_card
                .as_ref()
                .map(|card| card.sentence.trim())
                .filter(|sentence| !sentence.is_empty());
            common_form_in(
                input.text.trim(),
                kinds.as_ref(),
                &input.language_code,
                sentence,
            )
        };
        let db = self.db()?;
        let first_card = input.first_card.map(CardFields::from);
        // A card made for notes alone has the word's meaning, and the sentence if one was given.
        let notes_card = first_card.clone().unwrap_or_else(|| CardFields {
            meaning: input.translation.clone(),
            ..CardFields::default()
        });
        let id = db.save_term(&NewTerm {
            first_card,
            language_code: input.language_code,
            text,
            lemma: input.lemma,
            status,
            translation: input.translation,
            parent_id: None,
        })?;
        if let Some(notes) = input.notes {
            db.set_sentence_notes(id, &notes_card.sentence, &notes, &notes_card)?;
        }
        let term = db.term(id)?.ok_or_else(|| AllreadsError::Missing {
            what: format!("term {id}"),
        })?;
        Ok(term.into())
    }

    /// The cards of a saved word, oldest first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn cards_for_term(&self, term_id: i64) -> Result<Vec<SavedCard>, AllreadsError> {
        self.cards_with_marks(term_id, "")
    }

    /// Adds a card to a saved word and queues it for `AnkiDroid`. Returns the
    /// card's id.
    ///
    /// # Errors
    /// Returns `Missing` if the word does not exist.
    pub fn add_card(&self, term_id: i64, card: CardInput) -> Result<i64, AllreadsError> {
        Ok(self.db()?.add_card(term_id, &CardFields::from(card))?)
    }

    /// Replaces a card's fields. An edited card is sent to `AnkiDroid` again.
    ///
    /// # Errors
    /// Returns `Missing` if the card does not exist.
    pub fn update_card(&self, card_id: i64, card: CardInput) -> Result<(), AllreadsError> {
        Ok(self.db()?.update_card(card_id, &CardFields::from(card))?)
    }

    /// Deletes a card. A card already sent to `AnkiDroid` has its note suspended.
    ///
    /// # Errors
    /// Returns `Missing` if the card does not exist.
    pub fn delete_card(&self, card_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.delete_card(card_id)?)
    }

    /// The saved term for a word, for the word sheet, or `None` if it is new.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn find_term(
        &self,
        language_code: String,
        text: String,
    ) -> Result<Option<SavedTerm>, AllreadsError> {
        Ok(self
            .db()?
            .find_term(&language_code, &text)?
            .map(SavedTerm::from))
    }

    /// Un-saves a word, so it shows as new again. Returns `false` if it was not
    /// saved. A card Allreads made for it is suspended in `AnkiDroid` after the
    /// Undo window (see `pending_anki_suspends`).
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn forget_term(&self, language_code: String, text: String) -> Result<bool, AllreadsError> {
        let db = self.db()?;
        let Some(term) = db.find_term(&language_code, &text)? else {
            return Ok(false);
        };
        db.delete_term(term.id)?;
        Ok(true)
    }

    /// Undoes [`App::forget_term`] within a day: the word comes back with its
    /// level, meaning, sentence, import badge and `AnkiDroid` card. Returns
    /// `false` when there is nothing to bring back or the word was saved again.
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn undo_forget(&self, language_code: String, text: String) -> Result<bool, AllreadsError> {
        Ok(self
            .db()?
            .restore_forgotten_term(&language_code, &text)?
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use allreads_core::db::term::Status;

    use super::*;
    use crate::test_support::*;

    #[test]
    fn cards_are_added_listed_edited_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        let first = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "bed".into(),
                    sentence: "Il dort dans son lit.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        let second = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "reads".into(),
                    sentence: "Il lit un livre.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        // Listed in the order they were added.
        let cards = app.cards_for_term(word.id).unwrap();
        assert_eq!(
            cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            [first, second]
        );
        assert_eq!(cards[1].meaning, "reads");

        app.update_card(
            second,
            CardInput {
                meaning: "reads".into(),
                sentence: "Il lit un livre.".into(),
                notes: "a verb".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        assert_eq!(app.cards_for_term(word.id).unwrap()[1].notes, "a verb");

        app.delete_card(first).unwrap();
        assert_eq!(app.cards_for_term(word.id).unwrap().len(), 1);
        // Both were queued for AnkiDroid when added; the one left is still waiting.
        assert_eq!(app.pending_anki_count().unwrap(), 1);
    }

    #[test]
    fn a_first_card_is_made_from_the_sentence_when_the_word_is_learned() {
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
        let cards = app.cards_for_term(saved.id).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].sentence, "L’homme s’arrêta.");
        // Saving again with another sentence adds nothing: that is add_card's job.
        app.save_term(TermInput {
            first_card: Some(CardInput {
                meaning: "man".into(),
                sentence: "Un homme dort.".into(),
                ..CardInput::default()
            }),
            ..input("homme", WordStatus::Learning { level: 2 })
        })
        .unwrap();
        assert_eq!(app.cards_for_term(saved.id).unwrap().len(), 1);
    }

    #[test]
    fn the_words_list_shows_each_words_card_count_and_meanings() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        for meaning in ["bed", "reads", "bed"] {
            app.add_card(
                word.id,
                CardInput {
                    meaning: meaning.into(),
                    sentence: format!("Une phrase : {meaning}."),
                    ..CardInput::default()
                },
            )
            .unwrap();
        }
        let listed = app.list_terms("fr".into()).unwrap();
        let row = listed.iter().find(|t| t.term_key == "lit").unwrap();
        assert_eq!(row.card_count, 3);
        // Distinct meanings, in the order the cards were made.
        assert_eq!(row.card_meanings, ["bed", "reads"]);
    }

    #[test]
    fn a_capitalised_common_word_is_saved_and_translated_in_lower_case() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        // Without a dictionary, words stay as written.
        assert_eq!(
            app.save_term(input("Lire", WordStatus::Learning { level: 1 }))
                .unwrap()
                .display_text,
            "Lire"
        );
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let saved = app
            .save_term(input("Lisait", WordStatus::Learning { level: 1 }))
            .unwrap();
        assert_eq!(saved.display_text, "lisait");
        // Unknown to the dictionary: kept, as it may be a name.
        let saved = app
            .save_term(input("Gregor", WordStatus::Learning { level: 1 }))
            .unwrap();
        assert_eq!(saved.display_text, "Gregor");
        let lookup = app
            .lookup_word("fr".into(), "Pierre précieuse".into())
            .unwrap()
            .unwrap();
        assert_eq!(lookup.common_form, "pierre précieuse");
    }

    #[test]
    fn find_term_returns_the_saved_translation_for_any_casing() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("Homme", WordStatus::Learning { level: 1 }))
            .unwrap();
        let found = app.find_term("fr".into(), "HOMME".into()).unwrap().unwrap();
        assert_eq!(
            (found.display_text.as_str(), found.translation.as_str()),
            ("Homme", "man")
        );
        assert_eq!(app.find_term("fr".into(), "femme".into()).unwrap(), None);
    }

    #[test]
    fn forgetting_a_word_makes_it_new_again() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("homme", WordStatus::Ignored)).unwrap();
        assert!(app.forget_term("fr".into(), "homme".into()).unwrap());
        assert!(!app.forget_term("fr".into(), "homme".into()).unwrap());
        assert_eq!(app.find_term("fr".into(), "homme".into()).unwrap(), None);
    }

    #[test]
    fn saving_with_new_or_a_bad_level_is_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        for status in [WordStatus::New, WordStatus::Learning { level: 7 }] {
            assert!(matches!(
                app.save_term(input("homme", status)),
                Err(AllreadsError::InvalidInput { .. })
            ));
        }
        assert!(matches!(
            app.save_term(input("   ", WordStatus::WellKnown)),
            Err(AllreadsError::InvalidInput { .. })
        ));
    }

    #[test]
    fn word_progress_has_today_s_counts() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        save_word(&app, "chat", Status::Learning(1));
        let progress = app.word_progress("fr".into()).unwrap();
        assert_eq!(progress.days.len(), 1);
        assert_eq!((progress.days[0].known, progress.days[0].learning), (0, 1));
    }

    #[test]
    fn list_terms_returns_saved_words_of_one_language() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("Homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.save_term(input("chat", WordStatus::WellKnown)).unwrap();
        let keys: Vec<String> = app
            .list_terms("fr".into())
            .unwrap()
            .into_iter()
            .map(|t| t.term_key)
            .collect();
        assert_eq!(keys, ["chat", "homme"]);
        assert!(app.list_terms("de".into()).unwrap().is_empty());
    }

    #[test]
    fn arrange_words_orders_what_list_terms_listed() {
        use crate::arrange::{WordFilter, WordSort, WordSource, WordView};
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("chat", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.save_term(input("été", WordStatus::WellKnown)).unwrap();
        let terms = app.list_terms("fr".into()).unwrap();
        let view = WordView {
            query: String::new(),
            filter: WordFilter::All,
            source: WordSource::All,
            sort: WordSort::Alphabetical,
            waiting_only: false,
            in_anki_only: false,
            only_keys: None,
        };
        let arranged = app.arrange_words("fr".into(), view.clone()).unwrap();
        let keys: Vec<&str> = arranged
            .ids
            .iter()
            .map(|id| {
                terms
                    .iter()
                    .find(|t| t.id == *id)
                    .unwrap()
                    .term_key
                    .as_str()
            })
            .collect();
        assert_eq!(keys, ["chat", "été"]);
        assert_eq!((arranged.counts.all, arranged.counts.learning), (2, 1));
        let known = WordView {
            filter: WordFilter::Known,
            ..view
        };
        assert_eq!(app.arrange_words("fr".into(), known).unwrap().ids.len(), 1);
    }
}
