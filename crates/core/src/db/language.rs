//! Language settings, stored from presets so books can refer to them.

use rusqlite::{params, OptionalExtension, Row};

use super::{Database, DbError};
use crate::presets::LanguagePreset;

const COLUMNS: &str = "code, name, word_characters, sentence_end_chars, sentence_exceptions, \
     character_substitutions, rtl, remove_spaces, split_each_char, tts_locale, \
     dictionary_url, translator_url, elision_prefixes, articles, quotes, old_spellings, separable_particles";

impl Database {
    /// Inserts a language, or replaces the settings of one with the same code.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn upsert_language(&self, language: &LanguagePreset) -> Result<(), DbError> {
        // One transaction: if re-keying saved words fails, the old elisions
        // stay too, so the next start tries again.
        let transaction = self.conn().unchecked_transaction()?;
        let result = self.upsert_language_unchecked(language);
        // The rules cached meanwhile may hold settings that are rolled back.
        self.forget_rules();
        result?;
        transaction.commit()?;
        Ok(())
    }

    fn upsert_language_unchecked(&self, language: &LanguagePreset) -> Result<(), DbError> {
        let old_elisions: Option<String> = self
            .conn()
            .query_row(
                "SELECT elision_prefixes FROM language WHERE code = ?1",
                [&language.code],
                |row| row.get(0),
            )
            .optional()?;
        self.forget_rules();
        self.conn().execute(
            "INSERT INTO language (code, name, word_characters, sentence_end_chars,
                 sentence_exceptions, character_substitutions, rtl, remove_spaces,
                 split_each_char, tts_locale, dictionary_url, translator_url, elision_prefixes,
                 articles, quotes, old_spellings, separable_particles)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT (code) DO UPDATE SET
                 name = excluded.name,
                 word_characters = excluded.word_characters,
                 sentence_end_chars = excluded.sentence_end_chars,
                 sentence_exceptions = excluded.sentence_exceptions,
                 character_substitutions = excluded.character_substitutions,
                 rtl = excluded.rtl,
                 remove_spaces = excluded.remove_spaces,
                 split_each_char = excluded.split_each_char,
                 tts_locale = excluded.tts_locale,
                 dictionary_url = excluded.dictionary_url,
                 translator_url = excluded.translator_url,
                 elision_prefixes = excluded.elision_prefixes,
                 articles = excluded.articles,
                 quotes = excluded.quotes,
                 old_spellings = excluded.old_spellings,
                 separable_particles = excluded.separable_particles",
            params![
                language.code,
                language.name,
                language.word_characters,
                language.sentence_end_chars,
                language.sentence_exceptions,
                language.character_substitutions,
                language.rtl,
                language.remove_spaces,
                language.split_each_char,
                language.tts_locale,
                language.dictionary_url,
                language.translator_url,
                language.elision_prefixes,
                language.articles,
                language.quotes,
                language.old_spellings,
                language.separable_particles,
            ],
        )?;
        if old_elisions.is_some_and(|old| old != language.elision_prefixes) {
            self.rekey_elided_terms(&language.code)?;
        }
        Ok(())
    }

    /// Gives saved words with an elision the keys the language's rules give
    /// now, after its elisions changed ("s'" saved before becomes "se"). A
    /// word whose new key is already saved is dropped: the saved one stays.
    fn rekey_elided_terms(&self, code: &str) -> Result<(), DbError> {
        let Some(rules) = self.rules(code)? else {
            return Ok(());
        };
        let terms: Vec<(i64, String)> = self
            .conn()
            .prepare("SELECT id, text FROM term WHERE language_code = ?1 AND text LIKE '%''%'")?
            .query_map([code], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, text) in terms {
            let full = rules.elided_word(&text).map(str::to_string);
            let key = match &full {
                Some(full) => rules.key(full),
                None => rules.term_key(&text),
            };
            if key == text {
                continue;
            }
            let taken: bool = self.conn().query_row(
                "SELECT EXISTS (SELECT 1 FROM term WHERE language_code = ?1 AND text = ?2)",
                params![code, key],
                |row| row.get(0),
            )?;
            if taken {
                self.conn()
                    .execute("DELETE FROM term WHERE id = ?1", [id])?;
            } else if let Some(full) = full {
                self.conn().execute(
                    "UPDATE term SET text = ?1, display_text = ?2 WHERE id = ?3",
                    params![key, full, id],
                )?;
            } else {
                self.conn()
                    .execute("UPDATE term SET text = ?1 WHERE id = ?2", params![key, id])?;
            }
        }
        Ok(())
    }

    /// Stores a built-in preset: adds it if missing, and refreshes it unless
    /// the user has edited it, so preset fixes reach existing installs.
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn sync_builtin_language(&self, language: &LanguagePreset) -> Result<(), DbError> {
        let edited: Option<bool> = self
            .conn()
            .query_row(
                "SELECT edited_by_user FROM language WHERE code = ?1",
                [&language.code],
                |row| row.get(0),
            )
            .optional()?;
        if edited != Some(true) {
            self.upsert_language(language)?;
        }
        Ok(())
    }

    /// Marks a language as changed by the user, so built-in presets no longer
    /// overwrite it.
    ///
    /// # Errors
    /// Returns `NotFound` if the language is not stored.
    pub fn mark_language_edited(&self, code: &str) -> Result<(), DbError> {
        let changed = self.conn().execute(
            "UPDATE language SET edited_by_user = 1 WHERE code = ?1",
            [code],
        )?;
        super::require_one_changed(changed, || format!("language {code}"))
    }

    /// The language with this code, if it has been stored.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn language(&self, code: &str) -> Result<Option<LanguagePreset>, DbError> {
        let sql = format!("SELECT {COLUMNS} FROM language WHERE code = ?1");
        Ok(self
            .conn()
            .query_row(&sql, [code], language_from_row)
            .optional()?)
    }

    /// All stored languages, sorted by code.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn languages(&self) -> Result<Vec<LanguagePreset>, DbError> {
        let sql = format!("SELECT {COLUMNS} FROM language ORDER BY code");
        let mut statement = self.conn().prepare(&sql)?;
        let rows = statement.query_map([], language_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn language_from_row(row: &Row) -> rusqlite::Result<LanguagePreset> {
    Ok(LanguagePreset {
        code: row.get(0)?,
        name: row.get(1)?,
        word_characters: row.get(2)?,
        sentence_end_chars: row.get(3)?,
        sentence_exceptions: row.get(4)?,
        character_substitutions: row.get(5)?,
        rtl: row.get(6)?,
        remove_spaces: row.get(7)?,
        split_each_char: row.get(8)?,
        tts_locale: row.get(9)?,
        dictionary_url: row.get(10)?,
        translator_url: row.get(11)?,
        elision_prefixes: row.get(12)?,
        articles: row.get(13)?,
        quotes: row.get(14)?,
        old_spellings: row.get(15)?,
        separable_particles: row.get(16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests_support::test_database;
    use crate::presets::parse_preset;

    fn preset(code: &str, name: &str) -> LanguagePreset {
        parse_preset(&format!(
            r#"
            name = "{name}"
            code = "{code}"
            word_characters = "a-z"
            sentence_end_chars = ".!?"
            sentence_exceptions = "Dr.|Mr."
            character_substitutions = "'=’"
            rtl = true
            remove_spaces = false
            split_each_char = true
            tts_locale = "xx-XX"
            dictionary_url = "https://example.org/{{term}}"
            translator_url = ""
            "#
        ))
        .expect("test preset parses")
    }

    #[test]
    fn saved_elisions_take_their_full_word_when_the_preset_maps_them() {
        let db = test_database();
        let mut french = preset("fr", "French");
        french.character_substitutions = String::new();
        french.split_each_char = false;
        french.elision_prefixes = "l|s|d".into();
        db.upsert_language(&french).unwrap();
        for (text, status) in [("l'", 2), ("s'", 3), ("se", 99), ("d'une pierre", 1)] {
            db.conn()
                .execute(
                    "INSERT INTO term (language_code, text, display_text, status) VALUES ('fr', ?1, ?1, ?2)",
                    params![text, status],
                )
                .unwrap();
        }
        french.elision_prefixes = "l=le|s=se|d=de".into();
        db.upsert_language(&french).unwrap();
        let terms: Vec<(String, String, i64)> = db
            .conn()
            .prepare("SELECT text, display_text, status FROM term ORDER BY text")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            terms,
            [
                ("de une pierre".into(), "d'une pierre".into(), 1),
                ("le".into(), "le".into(), 2),
                ("se".into(), "se".into(), 99),
            ]
        );
    }

    #[test]
    fn stores_and_reads_back_every_field() {
        let db = test_database();
        let original = preset("xx", "Testish");
        db.upsert_language(&original).unwrap();
        assert_eq!(db.language("xx").unwrap(), Some(original));
    }

    #[test]
    fn upsert_replaces_the_settings_of_an_existing_code() {
        let db = test_database();
        db.upsert_language(&preset("xx", "Old name")).unwrap();
        db.upsert_language(&preset("xx", "New name")).unwrap();
        let languages = db.languages().unwrap();
        assert_eq!(languages.len(), 1);
        assert_eq!(languages[0].name, "New name");
    }

    #[test]
    fn built_in_sync_adds_and_refreshes_unedited_languages() {
        let db = test_database();
        db.sync_builtin_language(&preset("xx", "Old preset"))
            .unwrap();
        db.sync_builtin_language(&preset("xx", "Fixed preset"))
            .unwrap();
        assert_eq!(db.language("xx").unwrap().unwrap().name, "Fixed preset");
    }

    #[test]
    fn built_in_sync_leaves_a_user_edited_language_alone() {
        let db = test_database();
        db.sync_builtin_language(&preset("xx", "Built-in")).unwrap();
        db.upsert_language(&preset("xx", "Edited by the user"))
            .unwrap();
        db.mark_language_edited("xx").unwrap();
        db.sync_builtin_language(&preset("xx", "Newer built-in"))
            .unwrap();
        assert_eq!(
            db.language("xx").unwrap().unwrap().name,
            "Edited by the user"
        );
        assert!(matches!(
            db.mark_language_edited("zz"),
            Err(DbError::NotFound { .. })
        ));
    }

    #[test]
    fn unknown_code_is_none() {
        let db = test_database();
        assert_eq!(db.language("zz").unwrap(), None);
    }

    #[test]
    fn languages_come_back_sorted_by_code() {
        let db = test_database();
        db.upsert_language(&preset("fr", "French")).unwrap();
        db.upsert_language(&preset("de", "German")).unwrap();
        let codes: Vec<String> = db
            .languages()
            .unwrap()
            .into_iter()
            .map(|l| l.code)
            .collect();
        assert_eq!(codes, ["de", "fr"]);
    }
}
