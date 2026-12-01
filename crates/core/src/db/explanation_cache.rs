//! Cached answers from "Explain" (see `crate::assist`).

use rusqlite::{params, OptionalExtension};

use super::{Database, DbError};

/// What a cached explanation is stored under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplanationKey {
    pub text: String,
    /// The sentence and its neighbours, as sent.
    pub context: String,
    pub source_lang: String,
    pub answer_lang: String,
    /// `word`, `phrase` or `sentence`.
    pub kind: String,
    /// The provider and model, e.g. `openrouter/some/model:free`.
    pub model: String,
}

impl Database {
    /// The cached answer (as stored JSON) for `key`, if any.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn cached_explanation(&self, key: &ExplanationKey) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT answer FROM explanation WHERE text = ?1 AND context = ?2
                 AND source_lang = ?3 AND answer_lang = ?4 AND kind = ?5 AND model = ?6",
                params![
                    key.text,
                    key.context,
                    key.source_lang,
                    key.answer_lang,
                    key.kind,
                    key.model
                ],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Stores an answer, replacing an earlier one for the same key.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn store_explanation(&self, key: &ExplanationKey, answer: &str) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR REPLACE INTO explanation
                 (text, context, source_lang, answer_lang, kind, model, answer, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER))",
            params![
                key.text,
                key.context,
                key.source_lang,
                key.answer_lang,
                key.kind,
                key.model,
                answer
            ],
        )?;
        Ok(())
    }
}
