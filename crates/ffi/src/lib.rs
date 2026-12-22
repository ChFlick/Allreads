//! Thin `UniFFI` wrappers over `allreads-core`. Kept deliberately small:
//! a few coarse calls that return plain records, never per-word calls.
//!
//! - `records`: the data types Kotlin sees.
//! - `error`: `AllreadsError`, the exception type Kotlin sees.
//! - `app`: `App`, the object with every call, and what its calls share.
//!
//! `App`'s calls are split by feature, one `impl App` per module:
//!
//! - `books`: the library; `difficulty`: how hard each book is; `arrange`:
//!   filtering and ordering the lists.
//! - `chapters`: a chapter as coloured tokens.
//! - `words`: saved words and their cards; `word_import`: known words from Anki
//!   or a file; `cards`: small card rules the screens share.
//! - `dictionaries`, `translation`, `explain`: what a word means.
//! - `anki`: the `AnkiDroid` queue; `speech`: online voices.
//! - `catalog`: downloaded book catalogs ("Find a book").
//! - `vocab_check`: the vocabulary check session and its calls.
//! - `backup`: saving and restoring everything.

mod anki;
mod app;
mod arrange;
mod backup;
mod books;
mod cards;
mod catalog;
mod chapters;
mod dictionaries;
mod difficulty;
mod error;
mod explain;
mod records;
mod speech;
#[cfg(test)]
mod test_support;
mod translation;
mod vocab_check;
mod word_import;
mod words;

pub use app::App;
pub use arrange::{
    arrange_library, arrange_saved_words, chapter_summary, difficulty_band, DifficultyBand,
};
pub use books::read_book_meta;
pub use catalog::parse_catalog_manifest;
pub use dictionaries::parse_dictionary_manifest;
pub use error::AllreadsError;
pub use records::{
    AnkiCardTemplate, AnkiNote, AnkiNoteType, AvailableDictionary, BookMeta, BookSummary, Chapter,
    ChapterBlock, DeepLKeyStatus, DictionaryEntry, DictionaryForm, DictionaryLookup,
    InstalledDictionary, LanguageInfo, PhraseMark, PhraseSuggestion, SavedTerm, TermInput, Token,
    Translation, WordStatus,
};
pub use translation::check_deepl_key;

uniffi::setup_scaffolding!();

/// Returns the core version.
#[uniffi::export]
#[must_use]
pub fn core_version() -> String {
    allreads_core::version().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_version_is_forwarded() {
        assert_eq!(core_version(), allreads_core::version());
    }
}
