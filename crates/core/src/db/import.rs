//! Storing imported words: added, or upgraded when the import knows them better.

use rusqlite::{params, OptionalExtension};

use super::card::CardFields;
use super::term::Status;
use super::{Database, DbError};

/// One word to import, already cleaned (see [`crate::import::clean_word`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedWord {
    pub text: String,
    /// Its meaning, if the import has one; only fills an empty translation.
    pub meaning: Option<String>,
    pub status: Status,
}

/// How an import treats its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportOptions {
    /// The words have cards elsewhere (imported from Anki): never send them to `AnkiDroid`.
    pub card_elsewhere: bool,
    /// New words pass their level on to their forms in the reader.
    pub forms_follow: bool,
    /// Words saved before take the import's level and meaning, even a lower
    /// level (for redoing an import), instead of "the better known wins".
    pub replace: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions {
            card_elsewhere: false,
            forms_follow: true,
            replace: false,
        }
    }
}

/// What an import did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportSummary {
    /// Words that were not saved before.
    pub added: u32,
    /// Saved words that the import changed: known better (level 2 → known),
    /// or, when replacing, any other level or meaning.
    pub upgraded: u32,
    /// Saved words already as known as the import says, or ignored.
    pub unchanged: u32,
}

/// How well a status is known, for "the more known status wins". Ignored is
/// not on the scale: an ignored word stays ignored.
fn rank(status: Status) -> u8 {
    match status {
        Status::Learning(level) => level,
        Status::WellKnown => 6,
        Status::Ignored => 0,
    }
}

impl Database {
    /// Imports words in one transaction. A new word is saved with the import's
    /// status, meaning and `source` (the badge, e.g. "Anki · French
    /// vocabulary"). A saved word only changes if the import knows it better,
    /// and its meaning only fills an empty translation; nothing is ever
    /// downgraded or removed, unless `options.replace` asks for the import's
    /// levels and meanings. See [`ImportOptions`] for the rest.
    ///
    /// # Errors
    /// Returns `NotFound` if the language is not stored, and a database error
    /// if a statement fails (then nothing is imported).
    pub fn import_words(
        &self,
        language_code: &str,
        source: &str,
        options: ImportOptions,
        words: &[ImportedWord],
    ) -> Result<ImportSummary, DbError> {
        if self.language(language_code)?.is_none() {
            return Err(DbError::NotFound {
                what: format!("language {language_code}"),
            });
        }
        let mut summary = ImportSummary::default();
        let transaction = self.conn().unchecked_transaction()?;
        for word in words {
            let display_text = word.text.trim();
            let Some(key) = self.term_key(language_code, display_text)? else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            let meaning = word.meaning.as_deref().map(str::trim).unwrap_or("");
            let existing: Option<(i64, i64, String)> = transaction
                .query_row(
                    "SELECT id, status, translation FROM term WHERE language_code = ?1 AND text = ?2",
                    params![language_code, key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let id = match existing {
                None => {
                    summary.added += 1;
                    transaction.query_row(
                        "INSERT INTO term (language_code, text, display_text, status, translation,
                             imported_from, card_elsewhere, forms_follow)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) RETURNING id",
                        params![
                            language_code,
                            key,
                            display_text,
                            word.status.code(),
                            meaning,
                            source,
                            options.card_elsewhere,
                            options.forms_follow
                        ],
                        |row| row.get::<_, i64>(0),
                    )?
                }
                Some((id, code, translation)) => {
                    let current = u8::try_from(code)
                        .ok()
                        .and_then(Status::from_code)
                        .unwrap_or(word.status);
                    let changed = if options.replace {
                        word.status != current || (!meaning.is_empty() && meaning != translation)
                    } else {
                        current != Status::Ignored && rank(word.status) > rank(current)
                    };
                    let status =
                        if changed && (options.replace || rank(word.status) > rank(current)) {
                            word.status
                        } else {
                            current
                        };
                    if changed {
                        summary.upgraded += 1;
                    } else {
                        summary.unchanged += 1;
                    }
                    // A word from Anki has a card there: unless Allreads made one
                    // already, it must not make another.
                    let elsewhere = options.card_elsewhere && !self.word_has_anki_note(id)?;
                    // Replacing: the import's meaning, when it has one; else only an empty one is filled.
                    transaction.execute(
                        "UPDATE term SET status = ?2,
                             translation = CASE WHEN ?5 AND ?3 <> '' THEN ?3
                                                WHEN translation = '' THEN ?3 ELSE translation END,
                             card_elsewhere = MAX(card_elsewhere, ?4)
                         WHERE id = ?1",
                        params![id, status.code(), meaning, elsewhere, options.replace],
                    )?;
                    // Only a word that changed may need its card updated.
                    let filled = translation.is_empty() && !meaning.is_empty();
                    if !changed && !filled {
                        continue;
                    }
                    id
                }
            };
            let status: i64 =
                transaction.query_row("SELECT status FROM term WHERE id = ?1", [id], |row| {
                    row.get(0)
                })?;
            let status = u8::try_from(status)
                .ok()
                .and_then(Status::from_code)
                .unwrap_or(word.status);
            // A word being learned gets its first card, with the imported meaning.
            let meaning: String = transaction.query_row(
                "SELECT translation FROM term WHERE id = ?1",
                [id],
                |row| row.get(0),
            )?;
            self.make_first_card(
                id,
                status,
                &CardFields {
                    meaning,
                    ..CardFields::default()
                },
            )?;
        }
        self.record_word_counts(Some(language_code))?;
        transaction.commit()?;
        Ok(summary)
    }

    /// Where the words in `language_code` were imported from ("Anki · Refold
    /// FR1K", "CSV · mots.csv"), with how many words each still has, most
    /// first. The vocabulary check is left out: it has its own undo.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn import_sources(&self, language_code: &str) -> Result<Vec<(String, usize)>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT imported_from, COUNT(*) FROM term
             WHERE language_code = ?1 AND imported_from <> '' AND imported_from <> ?2
             GROUP BY imported_from ORDER BY COUNT(*) DESC, imported_from",
        )?;
        let rows = statement.query_map(
            params![language_code, super::vocab_check::VOCABULARY_CHECK_SOURCE],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )?;
        let mut sources = Vec::new();
        for row in rows {
            let (source, count) = row?;
            sources.push((source, usize::try_from(count).unwrap_or(0)));
        }
        Ok(sources)
    }

    /// Removes the words imported from `source` in `language_code`, e.g. to
    /// take back an import that went wrong. Words that have a card Allreads
    /// made in `AnkiDroid` stay. Words saved before the import keep the badge
    /// they had, so they are not touched. Returns how many were removed.
    ///
    /// # Errors
    /// Returns a database error if a statement fails (then nothing is removed).
    pub fn remove_imported(&self, language_code: &str, source: &str) -> Result<usize, DbError> {
        let transaction = self.conn().unchecked_transaction()?;
        let removed = transaction.execute(
            "DELETE FROM term
             WHERE language_code = ?1 AND imported_from = ?2 AND imported_from <> ''
               AND id NOT IN (SELECT c.term_id FROM anki_note n JOIN card c ON c.id = n.card_id)",
            params![language_code, source],
        )?;
        self.record_word_counts(Some(language_code))?;
        transaction.commit()?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn replacing_takes_the_imports_levels_and_meanings() {
        let db = french_db();
        let options = ImportOptions {
            card_elsewhere: true,
            ..ImportOptions::default()
        };
        db.import_words(
            "fr",
            "Anki · A",
            options,
            &[word("chat", Some("cat"), Status::WellKnown)],
        )
        .unwrap();
        // Without replacing, a lower level changes nothing.
        let lower = [word("chat", Some("tomcat"), Status::Learning(2))];
        let kept = db.import_words("fr", "Anki · A", options, &lower).unwrap();
        assert_eq!(kept.unchanged, 1);
        let replace = ImportOptions {
            replace: true,
            ..options
        };
        let done = db.import_words("fr", "Anki · A", replace, &lower).unwrap();
        assert_eq!(done.upgraded, 1);
        let chat = db.find_term("fr", "chat").unwrap().unwrap();
        assert_eq!(chat.status, Status::Learning(2));
        assert_eq!(chat.translation, "tomcat");
        // The same again: nothing left to change.
        assert_eq!(
            db.import_words("fr", "Anki · A", replace, &lower)
                .unwrap()
                .unchanged,
            1
        );
    }

    #[test]
    fn an_imports_words_can_be_removed_by_source() {
        let db = french_db();
        db.save_term(&new_term("chien", Status::Learning(1)))
            .unwrap();
        let options = ImportOptions::default();
        db.import_words(
            "fr",
            "CSV · a.csv",
            options,
            &[
                word("chat", None, Status::WellKnown),
                word("maison", None, Status::WellKnown),
                // Saved before: keeps its own badge, so it is not removed.
                word("chien", None, Status::WellKnown),
            ],
        )
        .unwrap();
        db.import_words(
            "fr",
            "Anki · B",
            options,
            &[word("lire", None, Status::WellKnown)],
        )
        .unwrap();
        assert_eq!(
            db.import_sources("fr").unwrap(),
            vec![("CSV · a.csv".to_string(), 2), ("Anki · B".to_string(), 1)]
        );
        assert_eq!(db.remove_imported("fr", "CSV · a.csv").unwrap(), 2);
        assert!(db.find_term("fr", "chat").unwrap().is_none());
        assert!(db.find_term("fr", "chien").unwrap().is_some());
        assert!(db.find_term("fr", "lire").unwrap().is_some());
        assert_eq!(db.remove_imported("fr", "").unwrap(), 0);
    }

    use super::*;
    use crate::db::tests_support::{french_db, new_term};

    fn word(text: &str, meaning: Option<&str>, status: Status) -> ImportedWord {
        ImportedWord {
            text: text.into(),
            meaning: meaning.map(str::to_string),
            status,
        }
    }

    #[test]
    fn new_words_are_added_with_their_badge_and_meaning() {
        let db = french_db();
        let summary = db
            .import_words(
                "fr",
                "Anki · Vocabulaire",
                ImportOptions {
                    card_elsewhere: true,
                    forms_follow: true,
                    replace: false,
                },
                &[word("Chat", Some("cat"), Status::WellKnown)],
            )
            .unwrap();
        assert_eq!(
            summary,
            ImportSummary {
                added: 1,
                upgraded: 0,
                unchanged: 0
            }
        );
        let chat = db.find_term("fr", "chat").unwrap().unwrap();
        assert_eq!(
            (
                chat.display_text.as_str(),
                chat.status,
                chat.translation.as_str(),
                chat.imported_from.as_str()
            ),
            ("Chat", Status::WellKnown, "cat", "Anki · Vocabulaire")
        );
    }

    #[test]
    fn the_more_known_status_wins_and_translations_are_kept() {
        let db = french_db();
        let mut chien = new_term("chien", Status::Learning(4));
        chien.translation = "dog".into();
        db.save_term(&chien).unwrap();
        db.save_term(&new_term("oiseau", Status::Learning(1)))
            .unwrap();
        db.save_term(&new_term("le", Status::Ignored)).unwrap();
        let summary = db
            .import_words(
                "fr",
                "Anki · A",
                ImportOptions {
                    card_elsewhere: true,
                    forms_follow: true,
                    replace: false,
                },
                &[
                    word("chien", Some("hound"), Status::Learning(2)),
                    word("oiseau", Some("bird"), Status::WellKnown),
                    word("le", None, Status::WellKnown),
                ],
            )
            .unwrap();
        assert_eq!(
            summary,
            ImportSummary {
                added: 0,
                upgraded: 1,
                unchanged: 2
            }
        );
        let chien = db.find_term("fr", "chien").unwrap().unwrap();
        assert_eq!(
            (chien.status, chien.translation.as_str()),
            (Status::Learning(4), "dog")
        );
        let oiseau = db.find_term("fr", "oiseau").unwrap().unwrap();
        assert_eq!(
            (oiseau.status, oiseau.translation.as_str()),
            (Status::WellKnown, "bird")
        );
        assert_eq!(
            db.find_term("fr", "le").unwrap().unwrap().status,
            Status::Ignored
        );
        // Words saved in Allreads keep no badge.
        assert_eq!(oiseau.imported_from, "");
    }

    #[test]
    fn words_from_anki_are_never_queued_but_others_are() {
        let db = french_db();
        db.import_words(
            "fr",
            "Anki · A",
            ImportOptions {
                card_elsewhere: true,
                forms_follow: true,
                replace: false,
            },
            &[word("chat", None, Status::Learning(2))],
        )
        .unwrap();
        db.import_words(
            "fr",
            "CSV · mots.csv",
            ImportOptions {
                card_elsewhere: false,
                forms_follow: true,
                replace: false,
            },
            &[word("chien", None, Status::Learning(2))],
        )
        .unwrap();
        let queued = |db: &Database| -> Vec<String> {
            db.anki_queue()
                .unwrap()
                .into_iter()
                .map(|q| {
                    let card = db.card(q.card_id).unwrap().unwrap();
                    db.term(card.term_id).unwrap().unwrap().text
                })
                .collect()
        };
        assert_eq!(queued(&db), ["chien"]);
        // Saving the Anki word again while reading still sends nothing.
        db.save_term(&new_term("chat", Status::Learning(3)))
            .unwrap();
        db.set_term_status("fr", "chat", Status::Learning(4))
            .unwrap();
        assert_eq!(queued(&db), ["chien"]);
    }

    #[test]
    fn an_unknown_language_imports_nothing() {
        let db = french_db();
        assert!(matches!(
            db.import_words(
                "zz",
                "x",
                ImportOptions {
                    card_elsewhere: false,
                    forms_follow: true,
                    replace: false
                },
                &[word("a", None, Status::WellKnown)]
            ),
            Err(DbError::NotFound { .. })
        ));
    }
}
