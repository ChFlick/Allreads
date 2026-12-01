//! How lists are filtered and ordered (see `allreads_core::arrange`): the
//! library, book lists, and how hard a book is.

use std::collections::HashSet;

use allreads_core::arrange as core;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{BookDifficulty, BookSummary, ChapterSummary, WordStatus};

/// How hard a book is for the reader, by its share of new words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DifficultyBand {
    /// Up to 5 % new: a good level to learn from.
    Fits,
    /// Up to 12 % new.
    Stretch,
    Hard,
    /// Not counted yet.
    Unknown,
}

/// Which books the library shows, besides the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BookProgress {
    All,
    Reading,
    NotStarted,
}

/// How the library is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BookSort {
    Recent,
    Added,
    Title,
    Author,
}

/// The library's search, filters and order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LibraryView {
    pub query: String,
    pub language: Option<String>,
    pub progress: BookProgress,
    pub sort: BookSort,
}

/// A book list's filter by how a book fits the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FitFilter {
    FitsMe,
    Stretch,
}

/// A book list's filter by length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BookLength {
    Short,
    Medium,
    Long,
}

/// How a book list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CatalogSort {
    BestFit,
    Popular,
    Shortest,
    Title,
}

/// A book list's search, filters and order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CatalogView {
    pub query: String,
    pub fit: Option<FitFilter>,
    pub length: Option<BookLength>,
    pub sort: CatalogSort,
}

/// The band a book falls in by its share of new words.
#[uniffi::export]
#[must_use]
pub fn difficulty_band(difficulty: BookDifficulty) -> DifficultyBand {
    match core_difficulty(&difficulty).band() {
        core::DifficultyBand::Fits => DifficultyBand::Fits,
        core::DifficultyBand::Stretch => DifficultyBand::Stretch,
        core::DifficultyBand::Hard => DifficultyBand::Hard,
        core::DifficultyBand::Unknown => DifficultyBand::Unknown,
    }
}

/// The ids of the library books to show, in order. `books` in the library's
/// own order (as `App::library` gives them).
#[uniffi::export]
#[must_use]
pub fn arrange_library(books: Vec<BookSummary>, view: LibraryView) -> Vec<i64> {
    let books: Vec<core::LibraryBook> = books
        .into_iter()
        .map(|book| core::LibraryBook {
            id: book.id,
            title: book.title,
            author: book.author,
            language_code: book.language_code,
            last_read_at: book.last_read_at,
        })
        .collect();
    let view = core::LibraryView {
        query: view.query,
        language: view.language,
        progress: match view.progress {
            BookProgress::All => core::BookProgress::All,
            BookProgress::Reading => core::BookProgress::Reading,
            BookProgress::NotStarted => core::BookProgress::NotStarted,
        },
        sort: match view.sort {
            BookSort::Recent => core::BookSort::Recent,
            BookSort::Added => core::BookSort::Added,
            BookSort::Title => core::BookSort::Title,
            BookSort::Author => core::BookSort::Author,
        },
    };
    core::arrange_library(&books, &view)
}

/// What changed in a chapter since it was opened: compare `Chapter::word_statuses`
/// from the opening with the latest.
#[uniffi::export]
#[must_use]
pub fn chapter_summary(
    opened: std::collections::HashMap<String, WordStatus>,
    now: std::collections::HashMap<String, WordStatus>,
) -> ChapterSummary {
    let convert = |map: std::collections::HashMap<String, WordStatus>| {
        map.into_iter()
            .map(|(key, status)| (key, status.to_status().ok().flatten()))
            .collect()
    };
    let summary = core::chapter_summary(&convert(opened), &convert(now));
    ChapterSummary {
        saved: summary.saved,
        raised: summary.raised,
        still_new: summary.still_new,
    }
}

pub(crate) fn core_difficulty(d: &BookDifficulty) -> allreads_core::db::progress::Difficulty {
    allreads_core::db::progress::Difficulty {
        words: d.words,
        new_words: d.new_words,
        learning_words: d.learning_words,
        unique_words: d.unique_words,
        unique_new_words: d.unique_new_words,
    }
}

#[uniffi::export]
impl App {
    /// The ids of the books of the language's book list to show, in order:
    /// those matching the search (title, author and subjects, ignoring case
    /// and accents) and the filters. Uses the fit `catalog_books` worked out
    /// last, so call that first (again after the saved words change).
    ///
    /// # Errors
    /// Returns `Missing` if no book list is installed for the language.
    pub fn arrange_catalog(
        &self,
        language_code: String,
        view: CatalogView,
    ) -> Result<Vec<i64>, AllreadsError> {
        let fitted = self
            .catalog_fits
            .lock()
            .map_err(|_| crate::error::poisoned())?
            .get(&language_code)
            .cloned()
            .unwrap_or_default();
        let matches: Option<HashSet<i64>> = if view.query.trim().is_empty() {
            None
        } else {
            Some(
                self.search_catalog(language_code, view.query.clone())?
                    .into_iter()
                    .collect(),
            )
        };
        let core_view = core::CatalogView {
            fit: view.fit.map(|fit| match fit {
                FitFilter::FitsMe => core::FitFilter::FitsMe,
                FitFilter::Stretch => core::FitFilter::Stretch,
            }),
            length: view.length.map(|length| match length {
                BookLength::Short => core::BookLength::Short,
                BookLength::Medium => core::BookLength::Medium,
                BookLength::Long => core::BookLength::Long,
            }),
            sort: match view.sort {
                CatalogSort::BestFit => core::CatalogSort::BestFit,
                CatalogSort::Popular => core::CatalogSort::Popular,
                CatalogSort::Shortest => core::CatalogSort::Shortest,
                CatalogSort::Title => core::CatalogSort::Title,
            },
        };
        Ok(core::arrange_catalog(&fitted, &core_view, matches.as_ref()))
    }
}
