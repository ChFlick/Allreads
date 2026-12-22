//! `App`'s calls for how hard each book is for the reader, from its counted words.

use std::collections::HashMap;

use allreads_core::dictionary::DictionaryError;
use allreads_core::word_tally;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{BookDifficulty, BookDifficultyOf};

impl App {
    /// Today's counting stamp for a language: the counting rules and the
    /// installed dictionary's pair and build date, if any.
    pub(crate) fn count_stamp(&self, language_code: &str) -> Result<String, AllreadsError> {
        let dictionary = self.with_dictionary(language_code, |d| d.meta("built"))?;
        let identity = dictionary
            .map(|built| word_tally::dictionary_identity(language_code, built.as_deref()));
        Ok(word_tally::count_stamp(identity.as_deref()))
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// How hard a book is: its words against the saved ones. The first call
    /// for a book reads every chapter (slow for a long book); the counts are
    /// stored, so later calls are one query.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and a book or database error if
    /// a chapter cannot be read.
    pub fn book_difficulty(&self, book_id: i64) -> Result<BookDifficulty, AllreadsError> {
        self.ensure_book_counted(book_id)?;
        Ok(self.db()?.book_difficulty(book_id)?.into())
    }

    /// Counts a book's words if they are not counted yet, or were counted with
    /// other rules or another dictionary. Returns `true` if it counted now (the
    /// reader then reloads its marks for names). The first count of a long
    /// book reads every chapter.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and a book or dictionary error if
    /// a chapter or a lookup fails (nothing is stored then).
    pub fn ensure_book_counted(&self, book_id: i64) -> Result<bool, AllreadsError> {
        let row = self.book_row(book_id)?;
        let stamp = self.count_stamp(&row.language_code)?;
        if self.db()?.book_count_stamp(book_id)?.as_deref() == Some(stamp.as_str()) {
            return Ok(false);
        }
        let rules = self.rules(&row.language_code)?;
        let book = self.opened_book(book_id)?;
        let chapters = self.db()?.chapter_titles(book_id)?.len();
        let has_dictionary = !stamp.ends_with('/');
        // One lookup per word; the dictionary is locked only for each lookup.
        let lookup = |key: &str| {
            self.with_dictionary(&row.language_code, |d| d.word_kinds(key))
                .map(Option::unwrap_or_default)
                .map_err(|e| DictionaryError::Invalid(e.to_string()))
        };
        let words = word_tally::count_book(
            &book,
            chapters,
            &rules,
            &row.language_code,
            has_dictionary.then_some(&lookup as &dyn Fn(&str) -> _),
        )?;
        // Stored with the stamp from before counting: if the dictionary
        // changed meanwhile, the next call sees a new stamp and counts again.
        self.db()?.store_book_words(book_id, &stamp, &words)?;
        Ok(true)
    }

    /// The difficulty of every book counted with today's rules, in one query,
    /// so the library can show them at once; books missing from it still need
    /// [`App::book_difficulty`].
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn counted_difficulties(&self) -> Result<Vec<BookDifficultyOf>, AllreadsError> {
        let counted = self.db()?.counted_difficulties()?;
        // Today's stamp per language, worked out once per language.
        let mut stamps: HashMap<String, String> = HashMap::new();
        let mut current = Vec::new();
        for book in counted {
            if !stamps.contains_key(&book.language_code) {
                let stamp = self.count_stamp(&book.language_code)?;
                stamps.insert(book.language_code.clone(), stamp);
            }
            if stamps[&book.language_code] == book.stamp {
                current.push(BookDifficultyOf {
                    book_id: book.book_id,
                    difficulty: book.difficulty.into(),
                });
            }
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use allreads_core::db::term::Status;

    use crate::test_support::*;

    #[test]
    fn book_difficulty_follows_saved_words() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let before = app.book_difficulty(id).unwrap();
        assert!(before.words > 0);
        assert_eq!(before.new_words, before.words);
        assert!((before.new_percent - 100.0).abs() < 1e-9);
        save_word(&app, "homme", Status::WellKnown);
        let after = app.book_difficulty(id).unwrap();
        assert_eq!(after.words, before.words);
        assert!(after.new_words < before.new_words);
        assert_eq!(after.unique_new_words + 1, before.unique_new_words);
    }
}
