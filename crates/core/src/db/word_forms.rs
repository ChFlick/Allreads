//! Word forms following their word: with "lire" saved, "lisait" takes its
//! level in the reader, without a saved row of its own.

use std::collections::HashMap;

use super::term::Status;
use super::{Database, DbError};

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

    /// The level each dictionary form passes on to its forms, by the
    /// dictionary form's term key. A saved dictionary form ("lire") gives its
    /// own level; else a saved form that names it as its dictionary form
    /// ("lis", dictionary form "lire") gives its level, the most recently
    /// saved one when there are several. Words imported with their forms not
    /// following (`forms_follow` off) give nothing.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn followed_statuses(
        &self,
        language_code: &str,
    ) -> Result<HashMap<String, Status>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT text, lemma, status FROM term
             WHERE language_code = ?1 AND forms_follow = 1
             ORDER BY id",
        )?;
        let rows = statement.query_map([language_code], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut own = HashMap::new();
        let mut through_forms = HashMap::new();
        for row in rows {
            let (text, lemma, code) = row?;
            let Some(status) = u8::try_from(code).ok().and_then(Status::from_code) else {
                continue;
            };
            match lemma.filter(|lemma| !lemma.is_empty() && *lemma != text) {
                // Later rows overwrite earlier ones: the most recent form wins.
                Some(lemma) => {
                    through_forms.insert(lemma, status);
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

#[cfg(test)]
mod tests {
    use crate::db::import::ImportedWord;
    use crate::db::term::Status;
    use crate::db::tests_support::{french_db, new_term};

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
    fn an_import_can_keep_its_words_forms_apart() {
        let db = french_db();
        let word = |text: &str| ImportedWord {
            text: text.into(),
            meaning: None,
            status: Status::WellKnown,
        };
        db.import_words("fr", "List", false, false, &[word("manger")])
            .unwrap();
        db.import_words("fr", "List", false, true, &[word("boire")])
            .unwrap();
        let followed = db.followed_statuses("fr").unwrap();
        assert_eq!(followed.get("manger"), None);
        assert_eq!(followed.get("boire"), Some(&Status::WellKnown));
    }
}
