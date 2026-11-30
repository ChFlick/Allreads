//! Word forms following their word: with "lire" saved, "lisait" takes its
//! level in the reader, without a saved row of its own.

use std::collections::HashMap;

use rusqlite::params;

use super::term::Status;
use super::vocab_check::VOCABULARY_CHECK_SOURCE;
use super::{Database, DbError};

/// A saved word whose stored dictionary form differs from the dictionary's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormCheck {
    /// The word's term key and how it is written.
    pub key: String,
    pub display_text: String,
    /// The dictionary form saved with it ("ils" for "il").
    pub stored: String,
    /// The one the dictionary gives, or `None` when the word is its own.
    pub suggested: Option<String>,
}

/// The settings key of the switch; on unless set to "0".
const FORMS_FOLLOW_SETTING: &str = "forms_follow_word";

impl Database {
    /// Whether word forms follow their word in the reader (on by default).
    ///
    /// # Errors
    /// Returns a database error if the setting cannot be read.
    pub fn forms_follow_word(&self) -> Result<bool, DbError> {
        Ok(self.setting(FORMS_FOLLOW_SETTING)?.as_deref() != Some("0"))
    }

    /// Turns word forms following their word on or off.
    ///
    /// # Errors
    /// Returns a database error if the setting cannot be stored.
    pub fn set_forms_follow_word(&self, on: bool) -> Result<(), DbError> {
        self.set_setting(FORMS_FOLLOW_SETTING, if on { "1" } else { "0" })
    }

    /// Saved words in `language_code` whose stored dictionary form differs
    /// from the one `dictionary_form` gives for their term key (`None`: the
    /// word is its own dictionary form). Only words with a stored form are
    /// checked, phrases and the vocabulary check's marks left out. Most
    /// recently saved first.
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn dictionary_form_checks(
        &self,
        language_code: &str,
        dictionary_form: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Vec<FormCheck>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT text, display_text, lemma FROM term
             WHERE language_code = ?1 AND lemma IS NOT NULL AND TRIM(lemma) <> ''
               AND imported_from <> ?2 AND text NOT LIKE '% %'
             ORDER BY id DESC",
        )?;
        let rows = statement
            .query_map(params![language_code, VOCABULARY_CHECK_SOURCE], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut checks = Vec::new();
        for (key, display_text, stored) in rows {
            let stored_key = self.term_key(language_code, stored.trim())?;
            let suggested = dictionary_form(&key);
            let suggested_key = match &suggested {
                Some(form) => self.term_key(language_code, form)?,
                None => None,
            };
            // The same word, or a form that names the word itself: nothing to fix.
            if stored_key == suggested_key || stored_key.as_deref() == Some(key.as_str()) {
                continue;
            }
            checks.push(FormCheck {
                key,
                display_text,
                stored,
                suggested,
            });
        }
        Ok(checks)
    }

    /// Sets (or with `None` clears) a saved word's dictionary form. Returns
    /// false if the word is not saved.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn set_dictionary_form(
        &self,
        language_code: &str,
        key: &str,
        form: Option<&str>,
    ) -> Result<bool, DbError> {
        let form = form.map(str::trim).filter(|f| !f.is_empty());
        let changed = self.conn().execute(
            "UPDATE term SET lemma = ?3 WHERE language_code = ?1 AND text = ?2",
            params![language_code, key, form],
        )?;
        Ok(changed > 0)
    }

    /// The level each dictionary form passes on to its forms, by the
    /// dictionary form's term key. A saved dictionary form ("lire") gives its
    /// own level; else the saved forms that name it as their dictionary form
    /// ("lis", dictionary form "lire") give the best-known of their levels.
    /// Only learning and known levels pass on: ignoring one form does not
    /// hide the others. Words imported with their forms not following
    /// (`forms_follow` off) give nothing.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn followed_statuses(
        &self,
        language_code: &str,
    ) -> Result<HashMap<String, Status>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT text, lemma, status FROM term
             WHERE language_code = ?1 AND forms_follow = 1",
        )?;
        let rows = statement
            .query_map([language_code], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut own = HashMap::new();
        let mut through_forms: HashMap<String, Status> = HashMap::new();
        for (text, lemma, code) in rows {
            let Some(status) = u8::try_from(code).ok().and_then(Status::from_code) else {
                continue;
            };
            if rank(status) == 0 {
                continue;
            }
            // The lemma as typed ("Lire", "Haus") becomes a term key, as the book's words are.
            let lemma = match lemma.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
                Some(lemma) => self.term_key(language_code, lemma)?,
                None => None,
            };
            match lemma.filter(|lemma| *lemma != text) {
                Some(lemma) => {
                    let best = through_forms.get(&lemma).copied();
                    if best.is_none_or(|best| rank(status) > rank(best)) {
                        through_forms.insert(lemma, status);
                    }
                }
                None => {
                    own.insert(text, status);
                }
            }
        }
        // The dictionary form's own level comes first.
        through_forms.extend(own);
        Ok(through_forms)
    }
}

/// How well a level is known, for picking the best-known one; 0 for levels
/// that do not pass on (ignored).
fn rank(status: Status) -> u8 {
    match status {
        Status::Learning(level) => level,
        Status::WellKnown => 6,
        Status::Ignored => 0,
    }
}

#[cfg(test)]
mod tests {
    use crate::db::import::ImportedWord;
    use crate::db::term::Status;
    use crate::db::tests_support::{french_db, new_term};

    #[test]
    fn saved_words_with_another_dictionary_form_than_the_dictionarys_are_listed() {
        let db = french_db();
        let save = |text: &str, lemma: &str| {
            let mut term = new_term(text, Status::WellKnown);
            term.lemma = Some(lemma.into());
            db.save_term(&term).unwrap();
        };
        save("il", "ils");
        save("est", "estre");
        save("lisait", "Lire");
        save("le", "le");
        db.save_term(&new_term("chat", Status::WellKnown)).unwrap();
        let dictionary = |key: &str| match key {
            "est" => Some("être".to_string()),
            "lisait" => Some("lire".to_string()),
            _ => None,
        };
        let checks = db.dictionary_form_checks("fr", &dictionary).unwrap();
        let found: Vec<(&str, &str, Option<&str>)> = checks
            .iter()
            .map(|c| (c.key.as_str(), c.stored.as_str(), c.suggested.as_deref()))
            .collect();
        assert_eq!(found, [("est", "estre", Some("être")), ("il", "ils", None)]);

        assert!(db.set_dictionary_form("fr", "est", Some("être")).unwrap());
        assert!(db.set_dictionary_form("fr", "il", None).unwrap());
        assert!(db
            .dictionary_form_checks("fr", &dictionary)
            .unwrap()
            .is_empty());
        assert_eq!(db.find_term("fr", "il").unwrap().unwrap().lemma, None);
        assert!(!db.set_dictionary_form("fr", "nope", None).unwrap());
    }

    #[test]
    fn the_switch_is_on_until_turned_off() {
        let db = french_db();
        assert!(db.forms_follow_word().unwrap());
        db.set_forms_follow_word(false).unwrap();
        assert!(!db.forms_follow_word().unwrap());
        db.set_forms_follow_word(true).unwrap();
        assert!(db.forms_follow_word().unwrap());
    }

    #[test]
    fn a_dictionary_form_passes_on_its_level_before_its_saved_forms() {
        let db = french_db();
        db.save_term(&new_term("lire", Status::Learning(2)))
            .unwrap();
        let mut lis = new_term("lis", Status::WellKnown);
        lis.lemma = Some("lire".into());
        db.save_term(&lis).unwrap();
        // Only a form saved: it passes its level on to its dictionary form's other forms.
        let mut dors = new_term("dors", Status::Learning(4));
        dors.lemma = Some("dormir".into());
        db.save_term(&dors).unwrap();

        let followed = db.followed_statuses("fr").unwrap();
        assert_eq!(followed.get("lire"), Some(&Status::Learning(2)));
        assert_eq!(followed.get("dormir"), Some(&Status::Learning(4)));
    }

    #[test]
    fn the_best_known_form_wins_and_ignored_passes_nothing_on() {
        let db = french_db();
        let form = |text: &str, lemma: &str, status| {
            let mut term = new_term(text, status);
            term.lemma = Some(lemma.into());
            term
        };
        // Saved in this order: the later, less known one does not win.
        db.save_term(&form("lis", "lire", Status::WellKnown))
            .unwrap();
        db.save_term(&form("lisons", "lire", Status::Learning(1)))
            .unwrap();
        // Typed with a capital: still the key "boire".
        db.save_term(&form("bois", "Boire", Status::Learning(3)))
            .unwrap();
        db.save_term(&form("es", "être", Status::Ignored)).unwrap();
        db.save_term(&new_term("avoir", Status::Ignored)).unwrap();

        let followed = db.followed_statuses("fr").unwrap();
        assert_eq!(followed.get("lire"), Some(&Status::WellKnown));
        assert_eq!(followed.get("boire"), Some(&Status::Learning(3)));
        assert_eq!(followed.get("être"), None);
        assert_eq!(followed.get("avoir"), None);
    }

    #[test]
    fn an_import_can_keep_its_words_forms_apart() {
        let db = french_db();
        let word = |text: &str| ImportedWord {
            text: text.into(),
            meaning: None,
            status: Status::WellKnown,
        };
        db.import_words(
            "fr",
            "List",
            crate::db::import::ImportOptions {
                card_elsewhere: false,
                forms_follow: false,
                replace: false,
            },
            &[word("manger")],
        )
        .unwrap();
        db.import_words(
            "fr",
            "List",
            crate::db::import::ImportOptions {
                card_elsewhere: false,
                forms_follow: true,
                replace: false,
            },
            &[word("boire")],
        )
        .unwrap();
        let followed = db.followed_statuses("fr").unwrap();
        assert_eq!(followed.get("manger"), None);
        assert_eq!(followed.get("boire"), Some(&Status::WellKnown));
    }
}
