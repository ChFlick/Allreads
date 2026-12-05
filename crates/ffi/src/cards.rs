//! Small rules the screens share, kept in the core so every app follows them:
//! where a word stands in its sentence, the next level, the meanings offered
//! for a new card, an Explain answer as notes, and newer published builds.

use allreads_core::anki;
use allreads_core::db::card::{self as core, MeaningSource};

use crate::app::App;
use crate::error::AllreadsError;
use crate::explain::Explanation;
use crate::records::{DictionaryForm, SavedCard, WordStatus};

/// A range of a sentence, in UTF-16 code units (as Kotlin and Swift count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct TextSpan {
    pub start: u32,
    pub end: u32,
}

/// Where a meaning offered for a new card comes from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum MeaningOrigin {
    /// DeepL's translation in this sentence.
    Machine,
    /// The dictionary form's first meaning.
    DictionaryForm { lemma: String },
    /// A meaning the word already has.
    Saved,
}

/// A meaning offered for a new card.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MeaningChoice {
    pub text: String,
    pub origin: MeaningOrigin,
}

/// The next level up for a double tap or a swipe (5 becomes Known), or
/// `None` for New, Known and Ignored.
#[uniffi::export]
#[must_use]
pub fn raised_status(status: WordStatus) -> Option<WordStatus> {
    status
        .to_status()
        .ok()
        .flatten()
        .and_then(allreads_core::db::term::Status::raised)
        .map(WordStatus::from)
}

/// The meanings to offer for a new card, likeliest first: DeepL's, the
/// dictionary forms', the word's other meanings, its own. No repeats, at most five.
#[uniffi::export]
#[must_use]
#[allow(clippy::needless_pass_by_value)]
pub fn meaning_choices(
    machine: Option<String>,
    dictionary_forms: Vec<DictionaryForm>,
    card_meanings: Vec<String>,
    own: String,
) -> Vec<MeaningChoice> {
    let forms: Vec<(String, String)> = dictionary_forms
        .into_iter()
        .filter_map(|form| form.meaning.map(|meaning| (form.lemma, meaning)))
        .collect();
    core::meaning_choices(machine.as_deref(), &forms, &card_meanings, &own)
        .into_iter()
        .map(|choice| MeaningChoice {
            text: choice.text,
            origin: match choice.source {
                MeaningSource::Machine => MeaningOrigin::Machine,
                MeaningSource::DictionaryForm(lemma) => MeaningOrigin::DictionaryForm { lemma },
                MeaningSource::Saved => MeaningOrigin::Saved,
            },
        })
        .collect()
}

/// An Explain answer as notes text, with the app's headings (literal,
/// natural, why, grammar, expression, in that order; missing ones are blank).
#[uniffi::export]
#[must_use]
#[allow(clippy::needless_pass_by_value)]
pub fn explanation_notes(explanation: Explanation, headings: Vec<String>) -> String {
    let heading = |i: usize| headings.get(i).map_or("", String::as_str);
    let headings = [heading(0), heading(1), heading(2), heading(3), heading(4)];
    allreads_core::assist::Explanation {
        literal: explanation.literal,
        natural: explanation.natural,
        why: explanation.why,
        grammar: explanation.grammar,
        expression: explanation.expression,
        plain: explanation.plain,
    }
    .as_notes(&headings)
}

/// Whether a published dictionary or book list build is newer than the installed one.
#[uniffi::export]
#[must_use]
#[allow(clippy::needless_pass_by_value)]
pub fn is_newer_build(published: String, installed: String) -> bool {
    allreads_core::dictionary::is_newer_build(&published, &installed)
}

impl App {
    /// The cards with where their word stands in their sentence, and the one
    /// the notes of `sentence` go to marked.
    pub(crate) fn cards_with_marks(
        &self,
        term_id: i64,
        sentence: &str,
    ) -> Result<Vec<SavedCard>, AllreadsError> {
        let (cards, term) = {
            let db = self.db()?;
            (db.cards_for_term(term_id)?, db.term(term_id)?)
        };
        let Some(term) = term else {
            return Ok(Vec::new());
        };
        let rules = self.rules(&term.language_code).ok();
        let notes_card = core::notes_card(&cards, sentence);
        Ok(cards
            .into_iter()
            .map(|card| {
                let word = if card.fields.form.trim().is_empty() {
                    term.display_text.clone()
                } else {
                    card.fields.form.clone()
                };
                let marks = rules
                    .as_ref()
                    .map(|rules| {
                        self.spans(&term.language_code, &card.fields.sentence, &word, rules)
                    })
                    .unwrap_or_default();
                let notes_here = notes_card == Some(card.id);
                SavedCard {
                    marks,
                    notes_here,
                    ..SavedCard::from(card)
                }
            })
            .collect())
    }
}

#[uniffi::export]
impl App {
    /// Where `text` stands in `sentence`, by term key: "a" is not found inside
    /// "La", and "Coq" or "l'" are found as the card would bold them.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language.
    pub fn mark_word(
        &self,
        language_code: String,
        sentence: String,
        text: String,
    ) -> Result<Vec<TextSpan>, AllreadsError> {
        let rules = self.rules(&language_code)?;
        Ok(self.spans(&language_code, &sentence, &text, &rules))
    }

    /// A word's cards as met in `sentence`: oldest first, each with its word
    /// marked in its sentence, and the one this sentence's notes go to.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn cards_in_sentence(
        &self,
        term_id: i64,
        sentence: String,
    ) -> Result<Vec<SavedCard>, AllreadsError> {
        self.cards_with_marks(term_id, &sentence)
    }
}

impl App {
    /// Where `word` stands in `sentence`, a split verb's parts found through
    /// the dictionary's forms ("kam … zurück").
    fn spans(
        &self,
        language_code: &str,
        sentence: &str,
        word: &str,
        rules: &allreads_core::text::LanguageRules,
    ) -> Vec<TextSpan> {
        let lemmas = |key: &str| -> Vec<String> {
            self.with_dictionary(language_code, |dict| dict.word_kinds(key))
                .ok()
                .flatten()
                .map(|kinds| kinds.lemmas)
                .unwrap_or_default()
        };
        anki::word_spans_with(sentence, word, rules, &lemmas)
            .into_iter()
            .map(|(start, end)| TextSpan {
                start: u32::try_from(start).unwrap_or(u32::MAX),
                end: u32::try_from(end).unwrap_or(u32::MAX),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{CardInput, TermInput};

    #[test]
    fn words_are_marked_and_notes_find_their_card() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().display().to_string()).unwrap();
        assert_eq!(
            app.mark_word("fr".into(), "La maison a deux portes.".into(), "a".into())
                .unwrap(),
            [TextSpan { start: 10, end: 11 }]
        );
        let saved = app
            .save_term(TermInput {
                language_code: "fr".into(),
                text: "lit".into(),
                status: WordStatus::Learning { level: 2 },
                translation: "bed".into(),
                lemma: None,
                first_card: Some(CardInput {
                    meaning: "bed".into(),
                    sentence: "Il dort dans son lit.".into(),
                    ..CardInput::default()
                }),
                notes: Some("a sleeping place".into()),
            })
            .unwrap();
        let cards = app
            .cards_in_sentence(saved.id, "Il dort dans son lit.".into())
            .unwrap();
        assert_eq!(cards[0].notes, "a sleeping place");
        assert!(cards[0].notes_here);
        assert_eq!(cards[0].marks, [TextSpan { start: 17, end: 20 }]);
    }

    #[test]
    fn the_next_level_and_newer_builds() {
        assert_eq!(
            raised_status(WordStatus::Learning { level: 5 }),
            Some(WordStatus::WellKnown)
        );
        assert_eq!(
            raised_status(WordStatus::Learning { level: 2 }),
            Some(WordStatus::Learning { level: 3 })
        );
        assert_eq!(raised_status(WordStatus::WellKnown), None);
        assert_eq!(raised_status(WordStatus::New), None);
        assert!(is_newer_build("2026-12-02".into(), "2026-11-30".into()));
        assert!(!is_newer_build("2026-11-30".into(), "2026-11-30".into()));
    }
}
