//! How lists are filtered and ordered (see `allreads_core::arrange`): the
//! library, book lists, and how hard a book is.

use std::collections::{HashMap, HashSet};

use allreads_core::arrange as core;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{BookDifficulty, BookSummary, ChapterSummary, SavedTerm, WordStatus};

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

/// Which words the Words screen shows by level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WordFilter {
    All,
    Learning,
    Known,
    Ignored,
}

/// Words saved in the reader, imported ones, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WordSource {
    All,
    Mine,
    Imported,
}

/// How the Words screen is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WordSort {
    Recent,
    Alphabetical,
    Level,
}

/// The Words screen's search, filters and order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WordView {
    pub query: String,
    pub filter: WordFilter,
    pub source: WordSource,
    pub sort: WordSort,
    /// Only words still waiting to go to `AnkiDroid`.
    pub waiting_only: bool,
    /// Only words in `AnkiDroid` with nothing waiting.
    #[uniffi(default = false)]
    pub in_anki_only: bool,
    /// "Check forms": only these term keys; `None` shows every word.
    pub only_keys: Option<Vec<String>>,
}

/// How many words each chip of the Words screen would show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct WordCounts {
    pub all: u32,
    pub learning: u32,
    pub known: u32,
    pub ignored: u32,
    pub waiting: u32,
    pub in_anki: u32,
    pub imported: u32,
    pub mine: u32,
}

/// What the Words screen shows.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WordArrangement {
    /// The ids of the words to show, in order.
    pub ids: Vec<i64>,
    pub counts: WordCounts,
    /// How many forms marked by the vocabulary check each dictionary form
    /// holds, by its term key ("and 12 forms").
    pub form_counts: HashMap<String, u32>,
}

#[uniffi::export]
impl App {
    /// Arranges the saved words `list_terms` listed last for this language.
    ///
    /// # Errors
    /// Returns `Database` if the app's state is broken.
    pub fn arrange_words(
        &self,
        language_code: String,
        view: WordView,
    ) -> Result<WordArrangement, AllreadsError> {
        let words = self
            .listed_words
            .lock()
            .map_err(|_| crate::error::poisoned())?
            .get(&language_code)
            .cloned()
            .unwrap_or_default();
        Ok(arrange(&words, view))
    }
}

/// Arranges `terms` for the Words screen without the app, for previews and
/// tests: the app arranges what `list_terms` listed with `App::arrange_words`.
#[uniffi::export]
#[must_use]
pub fn arrange_saved_words(terms: Vec<SavedTerm>, view: WordView) -> WordArrangement {
    let words: Vec<core::ListedWord> = terms
        .into_iter()
        .filter_map(|term| {
            let status = term.status.to_status().ok().flatten()?;
            Some(core::ListedWord {
                id: term.id,
                term_key: term.term_key,
                translation: term.translation,
                status,
                lemma: term.lemma,
                imported_from: term.imported_from,
                waiting_for_anki: term.waiting_for_anki,
                in_anki: term.in_anki,
                card_meanings: term.card_meanings,
            })
        })
        .collect();
    arrange(&words, view)
}

fn arrange(words: &[core::ListedWord], view: WordView) -> WordArrangement {
    let core_view = core::WordView {
        query: view.query,
        filter: match view.filter {
            WordFilter::All => core::WordFilter::All,
            WordFilter::Learning => core::WordFilter::Learning,
            WordFilter::Known => core::WordFilter::Known,
            WordFilter::Ignored => core::WordFilter::Ignored,
        },
        source: match view.source {
            WordSource::All => core::WordSource::All,
            WordSource::Mine => core::WordSource::Mine,
            WordSource::Imported => core::WordSource::Imported,
        },
        sort: match view.sort {
            WordSort::Recent => core::WordSort::Recent,
            WordSort::Alphabetical => core::WordSort::Alphabetical,
            WordSort::Level => core::WordSort::Level,
        },
        waiting_only: view.waiting_only,
        in_anki_only: view.in_anki_only,
        only_keys: view.only_keys.map(|keys| keys.into_iter().collect()),
    };
    let arranged = core::arrange_words(words, &core_view);
    let counts = arranged.counts;
    WordArrangement {
        ids: arranged.ids,
        counts: WordCounts {
            all: counts.all,
            learning: counts.learning,
            known: counts.known,
            ignored: counts.ignored,
            waiting: counts.waiting,
            in_anki: counts.in_anki,
            imported: counts.imported,
            mine: counts.mine,
        },
        form_counts: arranged.form_counts,
    }
}
