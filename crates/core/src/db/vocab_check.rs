//! Saving and undoing the words a vocabulary check marks known (see
//! [`crate::vocab_check`]).

use rusqlite::{params, OptionalExtension};

use super::term::{Status, NOW_MS};
use super::{Database, DbError};
use crate::vocab_check::MarkedWord;

/// The source marked words carry, shown as their badge and used to undo.
pub const VOCABULARY_CHECK_SOURCE: &str = "Vocabulary check";

/// How a language's vocabulary checks have held up while reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VocabCheckStats {
    /// Word forms the checks marked known.
    pub marked: usize,
    /// Of those, how many the reader set back (another level, or forgotten):
    /// the marks that were wrong, as far as the app can tell.
    pub corrected: usize,
}

fn marked_key(language_code: &str) -> String {
    format!("vocab_check_marked:{language_code}")
}

fn corrected_key(language_code: &str) -> String {
    format!("vocab_check_corrected:{language_code}")
}

impl Database {
    /// Saves `words` as known in `language_code`, with the source
    /// [`VOCABULARY_CHECK_SOURCE`] and, for a form, its dictionary form as
    /// the lemma (so the word list shows "lisait" under "lire"). Words already saved are left exactly as
    /// they are, so a word being learned keeps its level. Known words get no
    /// Anki cards. Returns how many words were added.
    ///
    /// # Errors
    /// Returns `NotFound` for an unknown language and a database error if a
    /// statement fails (then nothing is saved).
    pub fn mark_known_from_check(
        &self,
        language_code: &str,
        words: &[MarkedWord],
    ) -> Result<usize, DbError> {
        if self.language(language_code)?.is_none() {
            return Err(DbError::NotFound {
                what: format!("language {language_code}"),
            });
        }
        let transaction = self.conn().unchecked_transaction()?;
        let mut added = 0;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO term (language_code, text, display_text, lemma, status, imported_from)
                 VALUES (?1, ?2, ?2, ?3, ?4, ?5)
                 ON CONFLICT (language_code, text) DO NOTHING",
            )?;
            for word in words.iter().filter(|word| !word.key.trim().is_empty()) {
                // A dictionary form is its own lemma: stored as none, like a saved word's.
                let lemma = Some(&word.dictionary_form).filter(|form| **form != word.key);
                added += insert.execute(params![
                    language_code,
                    word.key,
                    lemma,
                    Status::WellKnown.code(),
                    VOCABULARY_CHECK_SOURCE
                ])?;
            }
        }
        self.add_to_counter(&marked_key(language_code), added)?;
        self.record_word_counts(Some(language_code))?;
        transaction.commit()?;
        Ok(added)
    }

    /// How the checks in `language_code` have held up: words marked, and how
    /// many of them the reader set back since.
    ///
    /// # Errors
    /// Returns a database error if a setting cannot be read.
    pub fn vocabulary_check_stats(&self, language_code: &str) -> Result<VocabCheckStats, DbError> {
        Ok(VocabCheckStats {
            marked: self.counter(&marked_key(language_code))?,
            corrected: self.counter(&corrected_key(language_code))?,
        })
    }

    /// Called before term `id` changes to `status` (`None`: deleted). A word
    /// the check marked known that leaves "known" counts as a correction, and
    /// becomes the reader's own word: no longer from the check, so undo and
    /// the badge leave it alone.
    pub(crate) fn note_vocabulary_check_change(
        &self,
        id: i64,
        status: Option<Status>,
    ) -> Result<(), DbError> {
        let found: Option<(String, String, String, i64)> = self
            .conn()
            .query_row(
                "SELECT language_code, text, imported_from, status FROM term WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((language_code, text, source, code)) = found else {
            return Ok(());
        };
        let marked_known =
            source == VOCABULARY_CHECK_SOURCE && code == i64::from(Status::WellKnown.code());
        if !marked_known || status == Some(Status::WellKnown) {
            return Ok(());
        }
        // Its forms the check marked with it ("lisait" under "lire") go back to
        // new too, unless the reader has touched them: they are listed under
        // this word, so they would otherwise stay known out of sight. When the
        // word itself is forgotten, they are kept with its copy, for Undo.
        if status.is_none() {
            self.conn().execute(
                &format!(
                    "INSERT OR REPLACE INTO forgotten_term
                         (language_code, text, term_id, display_text, lemma, status, translation,
                          parent_id, imported_from, card_elsewhere, note_id, deck_id,
                          was_queued, forgotten_at, forms_follow, forgotten_with,
                          context_sentence, context_translation, source_book, source_chapter, notes)
                     SELECT t.language_code, t.text, t.id, t.display_text, t.lemma, t.status,
                            t.translation, t.parent_id, t.imported_from,
                            t.card_elsewhere, NULL, NULL, 0, {NOW_MS}, t.forms_follow, ?2,
                            '', '', '', '', ''
                     FROM term t
                     WHERE t.language_code = ?1 AND t.lemma = ?2 AND t.imported_from = ?3
                       AND t.status = ?4 AND t.translation = '' AND t.id NOT IN (SELECT term_id FROM card)
                       AND t.id NOT IN (SELECT c.term_id FROM anki_note n JOIN card c ON c.id = n.card_id)"
                ),
                params![
                    language_code,
                    text,
                    VOCABULARY_CHECK_SOURCE,
                    Status::WellKnown.code()
                ],
            )?;
        }
        let forms = self.conn().execute(
            "DELETE FROM term
             WHERE language_code = ?1 AND lemma = ?2 AND imported_from = ?3 AND status = ?4
               AND translation = '' AND id NOT IN (SELECT term_id FROM card)
               AND id NOT IN (SELECT c.term_id FROM anki_note n JOIN card c ON c.id = n.card_id)",
            params![
                language_code,
                text,
                VOCABULARY_CHECK_SOURCE,
                Status::WellKnown.code()
            ],
        )?;
        self.add_to_counter(&corrected_key(&language_code), 1 + forms)?;
        if status.is_some() {
            self.conn()
                .execute("UPDATE term SET imported_from = '' WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    /// Undo of forgetting `key` (restored as `id`): when it was a word the
    /// check marked, its marked forms kept with it come back, and the
    /// correction its forgetting counted is taken back.
    pub(crate) fn restore_check_forms(
        &self,
        language_code: &str,
        key: &str,
        id: i64,
    ) -> Result<(), DbError> {
        let marked_known: bool = self.conn().query_row(
            "SELECT imported_from = ?2 AND status = ?3 FROM term WHERE id = ?1",
            params![id, VOCABULARY_CHECK_SOURCE, Status::WellKnown.code()],
            |row| row.get(0),
        )?;
        let forms = self.conn().execute(
            "INSERT INTO term (language_code, text, display_text, lemma, status, imported_from,
                               forms_follow)
             SELECT f.language_code, f.text, f.display_text, f.lemma, f.status, f.imported_from,
                    f.forms_follow
             FROM forgotten_term f
             WHERE f.language_code = ?1 AND f.forgotten_with = ?2
             ON CONFLICT (language_code, text) DO NOTHING",
            params![language_code, key],
        )?;
        self.conn().execute(
            "DELETE FROM forgotten_term WHERE language_code = ?1 AND forgotten_with = ?2",
            params![language_code, key],
        )?;
        if marked_known {
            let corrected = self.counter(&corrected_key(language_code))?;
            let value = corrected.saturating_sub(1 + forms);
            self.set_setting(&corrected_key(language_code), &value.to_string())?;
        }
        Ok(())
    }

    fn counter(&self, key: &str) -> Result<usize, DbError> {
        Ok(self.setting(key)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    fn add_to_counter(&self, key: &str, amount: usize) -> Result<(), DbError> {
        let value = self.counter(key)? + amount;
        self.set_setting(key, &value.to_string())
    }

    /// Takes back a vocabulary check in `language_code`: deletes the words it
    /// marked that are still known and untouched (no meaning, notes or Anki
    /// card added since). Returns how many were deleted.
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn undo_vocabulary_check(&self, language_code: &str) -> Result<usize, DbError> {
        let transaction = self.conn().unchecked_transaction()?;
        let deleted = transaction.execute(
            "DELETE FROM term
             WHERE language_code = ?1 AND imported_from = ?2 AND status = ?3
               AND translation = '' AND id NOT IN (SELECT term_id FROM card)
               AND id NOT IN (SELECT c.term_id FROM anki_note n JOIN card c ON c.id = n.card_id)",
            params![
                language_code,
                VOCABULARY_CHECK_SOURCE,
                Status::WellKnown.code()
            ],
        )?;
        // The marked words kept (a meaning, a note or a card was added) are the
        // reader's own from now on, so nothing later counts against this check.
        transaction.execute(
            "UPDATE term SET imported_from = '' WHERE language_code = ?1 AND imported_from = ?2",
            params![language_code, VOCABULARY_CHECK_SOURCE],
        )?;
        // Starting over: the counts are about marks that no longer exist.
        self.set_setting(&marked_key(language_code), "0")?;
        self.set_setting(&corrected_key(language_code), "0")?;
        self.record_word_counts(Some(language_code))?;
        transaction.commit()?;
        Ok(deleted)
    }

    /// How many words a vocabulary check marked in `language_code` that are
    /// still as it left them (the ones [`Database::undo_vocabulary_check`]
    /// would delete), for Settings ("Undo vocabulary check (1,820 words)").
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn vocabulary_check_count(&self, language_code: &str) -> Result<usize, DbError> {
        let count: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM term
             WHERE language_code = ?1 AND imported_from = ?2 AND status = ?3
               AND translation = '' AND id NOT IN (SELECT term_id FROM card)
               AND id NOT IN (SELECT c.term_id FROM anki_note n JOIN card c ON c.id = n.card_id)",
            params![
                language_code,
                VOCABULARY_CHECK_SOURCE,
                Status::WellKnown.code()
            ],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::card::CardFields;
    use crate::db::tests_support::{french_db, new_term};

    /// Words marked on their own, each its own dictionary form.
    fn keys(words: &[&str]) -> Vec<MarkedWord> {
        words
            .iter()
            .map(|w| MarkedWord {
                key: (*w).to_string(),
                dictionary_form: (*w).to_string(),
            })
            .collect()
    }

    #[test]
    fn setting_a_marked_word_back_takes_its_marked_forms_with_it() {
        let db = french_db();
        let word = |key: &str, form: &str| MarkedWord {
            key: key.into(),
            dictionary_form: form.into(),
        };
        db.mark_known_from_check(
            "fr",
            &[
                word("lire", "lire"),
                word("lisait", "lire"),
                word("lu", "lire"),
                word("le", "le"),
            ],
        )
        .unwrap();
        // "lu" got a note: the reader's now, it stays.
        let mut lu = new_term("lu", Status::WellKnown);
        lu.lemma = Some("lire".into());
        let lu_id = db.save_term(&lu).unwrap();
        db.add_card(
            lu_id,
            &CardFields {
                notes: "past participle".into(),
                ..CardFields::default()
            },
        )
        .unwrap();

        db.set_term_status("fr", "lire", Status::Learning(1))
            .unwrap();
        assert!(db.find_term("fr", "lisait").unwrap().is_none());
        assert!(db.find_term("fr", "lu").unwrap().is_some());
        assert!(db.find_term("fr", "le").unwrap().is_some());
        // "lire" and "lisait" were set back.
        assert_eq!(db.vocabulary_check_stats("fr").unwrap().corrected, 2);
    }

    #[test]
    fn undo_after_forgetting_a_marked_word_brings_back_its_forms_and_counts() {
        let db = french_db();
        let word = |key: &str, form: &str| MarkedWord {
            key: key.into(),
            dictionary_form: form.into(),
        };
        db.mark_known_from_check(
            "fr",
            &[
                word("lire", "lire"),
                word("lisait", "lire"),
                word("lu", "lire"),
            ],
        )
        .unwrap();
        let lire = db.find_term("fr", "lire").unwrap().unwrap().id;
        db.delete_term(lire).unwrap();
        assert!(db.find_term("fr", "lisait").unwrap().is_none());
        assert_eq!(db.vocabulary_check_stats("fr").unwrap().corrected, 3);

        db.restore_forgotten_term("fr", "lire").unwrap().unwrap();
        let lisait = db.find_term("fr", "lisait").unwrap().unwrap();
        assert_eq!(lisait.lemma.as_deref(), Some("lire"));
        assert_eq!(lisait.imported_from, VOCABULARY_CHECK_SOURCE);
        assert!(db.find_term("fr", "lu").unwrap().is_some());
        assert_eq!(
            db.vocabulary_check_stats("fr").unwrap(),
            VocabCheckStats {
                marked: 3,
                corrected: 0
            }
        );
        assert_eq!(db.vocabulary_check_count("fr").unwrap(), 3);
    }

    #[test]
    fn words_kept_by_undo_are_the_readers_own() {
        let db = french_db();
        db.mark_known_from_check("fr", &keys(&["le", "la"]))
            .unwrap();
        let la = new_term("la", Status::WellKnown);
        let la_id = db.save_term(&la).unwrap();
        db.add_card(
            la_id,
            &CardFields {
                notes: "article".into(),
                ..CardFields::default()
            },
        )
        .unwrap();
        db.undo_vocabulary_check("fr").unwrap();
        assert_eq!(db.find_term("fr", "la").unwrap().unwrap().imported_from, "");
        // Changing it later is no correction of any check.
        db.set_term_status("fr", "la", Status::Learning(1)).unwrap();
        assert_eq!(db.vocabulary_check_stats("fr").unwrap().corrected, 0);
    }

    #[test]
    fn a_marked_form_remembers_its_dictionary_form() {
        let db = french_db();
        let word = |key: &str, form: &str| MarkedWord {
            key: key.into(),
            dictionary_form: form.into(),
        };
        db.mark_known_from_check("fr", &[word("lire", "lire"), word("lisait", "lire")])
            .unwrap();
        assert_eq!(db.find_term("fr", "lire").unwrap().unwrap().lemma, None);
        assert_eq!(
            db.find_term("fr", "lisait")
                .unwrap()
                .unwrap()
                .lemma
                .as_deref(),
            Some("lire")
        );
    }

    #[test]
    fn marked_words_are_known_and_saved_words_keep_their_level() {
        let db = french_db();
        db.save_term(&new_term("chat", Status::Learning(2)))
            .unwrap();
        let added = db
            .mark_known_from_check(
                "fr",
                &keys(&["le", "la", "chat", "lire", "lisait", "", "le"]),
            )
            .unwrap();
        assert_eq!(added, 4);
        let status = |key: &str| db.find_term("fr", key).unwrap().map(|t| t.status);
        assert_eq!(status("lisait"), Some(Status::WellKnown));
        assert_eq!(status("chat"), Some(Status::Learning(2)));
        let le = db.find_term("fr", "le").unwrap().unwrap();
        assert_eq!(le.imported_from, VOCABULARY_CHECK_SOURCE);
        assert_eq!(db.vocabulary_check_count("fr").unwrap(), 4);
        // Known words are not sent to AnkiDroid.
        assert!(
            db.waiting_for_anki("fr").unwrap().len() <= 1,
            "only chat may wait"
        );
        assert!(matches!(
            db.mark_known_from_check("xx", &keys(&["a"])),
            Err(DbError::NotFound { .. })
        ));
    }

    #[test]
    fn undo_removes_only_the_untouched_marked_words() {
        let db = french_db();
        db.save_term(&new_term("chat", Status::Learning(2)))
            .unwrap();
        db.mark_known_from_check("fr", &keys(&["le", "la", "lire", "chien"]))
            .unwrap();
        // Since then: "lire" was set back to learning, "la" got a note, "chien" a card.
        let lire = db.find_term("fr", "lire").unwrap().unwrap();
        db.set_term_status("fr", "lire", Status::Learning(1))
            .unwrap();
        let la = new_term("la", Status::WellKnown);
        let la_id = db.save_term(&la).unwrap();
        db.add_card(
            la_id,
            &CardFields {
                notes: "article".into(),
                ..CardFields::default()
            },
        )
        .unwrap();
        let chien = db.find_term("fr", "chien").unwrap().unwrap().id;
        let chien_card = db.add_card(chien, &CardFields::default()).unwrap();
        db.link_anki_note(chien_card, 1001, 77).unwrap();

        assert_eq!(db.vocabulary_check_count("fr").unwrap(), 1);
        assert_eq!(db.undo_vocabulary_check("fr").unwrap(), 1);
        assert!(db.find_term("fr", "le").unwrap().is_none());
        assert_eq!(db.find_term("fr", "lire").unwrap().unwrap().id, lire.id);
        assert!(db.find_term("fr", "la").unwrap().is_some());
        assert!(db.find_term("fr", "chien").unwrap().is_some());
        assert_eq!(
            db.find_term("fr", "chat").unwrap().unwrap().status,
            Status::Learning(2)
        );
        assert_eq!(db.undo_vocabulary_check("fr").unwrap(), 0);
        assert_eq!(db.vocabulary_check_count("fr").unwrap(), 0);
    }

    #[test]
    fn setting_a_marked_word_back_counts_as_a_correction() {
        let db = french_db();
        db.mark_known_from_check("fr", &keys(&["le", "la", "lire", "chien", "chat"]))
            .unwrap();
        assert_eq!(
            db.vocabulary_check_stats("fr").unwrap(),
            VocabCheckStats {
                marked: 5,
                corrected: 0
            }
        );
        // Not corrections: a meaning added while still known.
        let mut le = new_term("le", Status::WellKnown);
        le.translation = "the".into();
        db.save_term(&le).unwrap();
        // Corrections: a level from the drawer, a double tap's level, and a forget.
        db.save_term(&new_term("lire", Status::Learning(2)))
            .unwrap();
        db.set_term_status("fr", "chien", Status::Learning(1))
            .unwrap();
        let chat = db.find_term("fr", "chat").unwrap().unwrap().id;
        db.delete_term(chat).unwrap();
        assert_eq!(
            db.vocabulary_check_stats("fr").unwrap(),
            VocabCheckStats {
                marked: 5,
                corrected: 3
            }
        );
        // A corrected word is the reader's own now: no badge, and undo leaves it.
        assert_eq!(
            db.find_term("fr", "lire").unwrap().unwrap().imported_from,
            ""
        );
        db.set_term_status("fr", "lire", Status::WellKnown).unwrap();
        assert_eq!(db.vocabulary_check_stats("fr").unwrap().corrected, 3);
        db.undo_vocabulary_check("fr").unwrap();
        assert!(db.find_term("fr", "lire").unwrap().is_some());
        assert!(db.find_term("fr", "la").unwrap().is_none());
        assert_eq!(
            db.vocabulary_check_stats("fr").unwrap(),
            VocabCheckStats::default()
        );
    }
}
