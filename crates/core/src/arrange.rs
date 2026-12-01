//! How lists are filtered and ordered: books in the library, books in a
//! book list, and how hard a book is ("% new" bands). The app only shows
//! what these functions decide, so every platform orders things alike.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::db::progress::Difficulty;
use crate::db::term::Status;

/// Up to this share of new words a book is a good level to learn from.
pub const FITS_PERCENT: f64 = 5.0;

/// Up to this share it is a stretch; beyond, hard going.
pub const STRETCH_PERCENT: f64 = 12.0;

/// How hard a book is for the reader, by its share of new words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DifficultyBand {
    /// Up to [`FITS_PERCENT`] new: a good level to learn from (green).
    Fits,
    /// Up to [`STRETCH_PERCENT`] new (amber).
    Stretch,
    /// More (red).
    Hard,
    /// Not counted yet: no words to compare.
    Unknown,
}

impl Difficulty {
    /// The band this book falls in.
    #[must_use]
    pub fn band(&self) -> DifficultyBand {
        if self.words == 0 {
            return DifficultyBand::Unknown;
        }
        let percent = self.new_percent();
        if percent <= FITS_PERCENT {
            DifficultyBand::Fits
        } else if percent <= STRETCH_PERCENT {
            DifficultyBand::Stretch
        } else {
            DifficultyBand::Hard
        }
    }
}

/// `text` for searching and sorting: lower case, accents removed ("Été" →
/// "ete"), so "é" sorts and matches with "e" as in a dictionary.
#[must_use]
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Compares like a dictionary: by folded text, then as written.
fn alphabetical(a: &str, b: &str) -> Ordering {
    fold(a).cmp(&fold(b)).then_with(|| a.cmp(b))
}

/// What the library needs to know about a book to arrange it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryBook {
    pub id: i64,
    pub title: String,
    pub author: Option<String>,
    pub language_code: String,
    /// When it was last read (Unix milliseconds); `None` before the first read.
    pub last_read_at: Option<i64>,
}

/// Which books the library shows, besides the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BookProgress {
    #[default]
    All,
    Reading,
    NotStarted,
}

/// How the library is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BookSort {
    /// As the library lists them: recently read first, then unread books, newest first.
    #[default]
    Recent,
    Added,
    Title,
    /// By author; books without one last.
    Author,
}

/// The library's search, filters and order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryView {
    pub query: String,
    pub language: Option<String>,
    pub progress: BookProgress,
    pub sort: BookSort,
}

/// The ids of the books to show, in order. `books` come in the library's
/// own order (recently read first), which [`BookSort::Recent`] keeps.
#[must_use]
pub fn arrange_library(books: &[LibraryBook], view: &LibraryView) -> Vec<i64> {
    let query = fold(view.query.trim());
    let mut shown: Vec<&LibraryBook> = books
        .iter()
        .filter(|book| {
            (query.is_empty()
                || fold(&book.title).contains(&query)
                || book
                    .author
                    .as_deref()
                    .is_some_and(|a| fold(a).contains(&query)))
                && view
                    .language
                    .as_deref()
                    .is_none_or(|l| book.language_code == l)
                && match view.progress {
                    BookProgress::All => true,
                    BookProgress::Reading => book.last_read_at.is_some(),
                    BookProgress::NotStarted => book.last_read_at.is_none(),
                }
        })
        .collect();
    match view.sort {
        BookSort::Recent => {}
        BookSort::Added => shown.sort_by_key(|book| std::cmp::Reverse(book.id)),
        BookSort::Title => shown.sort_by(|a, b| alphabetical(&a.title, &b.title)),
        BookSort::Author => shown.sort_by(|a, b| {
            a.author
                .is_none()
                .cmp(&b.author.is_none())
                .then_with(|| {
                    alphabetical(
                        a.author.as_deref().unwrap_or(""),
                        b.author.as_deref().unwrap_or(""),
                    )
                })
                .then_with(|| alphabetical(&a.title, &b.title))
        }),
    }
    shown.into_iter().map(|book| book.id).collect()
}

/// What a book list needs to know about a book to arrange it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedBook {
    pub id: i64,
    pub title: String,
    pub popularity: u32,
    pub year: Option<i32>,
    pub difficulty: Difficulty,
    /// New words met five times or more.
    pub worth_learning: u32,
}

/// A book list's filter by how a book fits the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitFilter {
    FitsMe,
    Stretch,
}

/// A book list's filter by length (running words).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookLength {
    /// Under 30,000 words.
    Short,
    /// 30,000 to 100,000.
    Medium,
    /// 100,000 and more.
    Long,
}

/// How a book list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CatalogSort {
    /// Books that fit first, those teaching the most new words ahead; then
    /// the stretches and the hard ones, easiest first; books not counted last.
    #[default]
    BestFit,
    Popular,
    Shortest,
    Title,
}

/// A book list's filters and order (the search is matched separately).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CatalogView {
    pub fit: Option<FitFilter>,
    pub length: Option<BookLength>,
    pub sort: CatalogSort,
}

impl BookLength {
    fn matches(self, words: u64) -> bool {
        match self {
            BookLength::Short => words < 30_000,
            BookLength::Medium => (30_000..100_000).contains(&words),
            BookLength::Long => words >= 100_000,
        }
    }
}

/// The ids of the books to show, in order: those in `matches` (the search's
/// result; `None` when nothing is searched) that pass the filters. Books not
/// counted yet match no fit or length filter.
#[must_use]
pub fn arrange_catalog(
    books: &[ListedBook],
    view: &CatalogView,
    matches: Option<&HashSet<i64>>,
) -> Vec<i64> {
    let mut shown: Vec<&ListedBook> = books
        .iter()
        .filter(|book| {
            let band = book.difficulty.band();
            matches.is_none_or(|ids| ids.contains(&book.id))
                && view.fit.is_none_or(|fit| match fit {
                    FitFilter::FitsMe => band == DifficultyBand::Fits,
                    FitFilter::Stretch => band == DifficultyBand::Stretch,
                })
                && view.length.is_none_or(|length| {
                    band != DifficultyBand::Unknown && length.matches(book.difficulty.words)
                })
        })
        .collect();
    match view.sort {
        CatalogSort::BestFit => shown.sort_by(|a, b| best_fit(a, b)),
        CatalogSort::Popular => shown.sort_by_key(|book| std::cmp::Reverse(book.popularity)),
        CatalogSort::Shortest => shown.sort_by_key(|book| {
            (
                book.difficulty.band() == DifficultyBand::Unknown,
                book.difficulty.words,
            )
        }),
        CatalogSort::Title => shown.sort_by(|a, b| alphabetical(&a.title, &b.title)),
    }
    shown.into_iter().map(|book| book.id).collect()
}

/// The Best fit order (see [`CatalogSort::BestFit`]); popular books, then
/// newer ones, break ties.
fn best_fit(a: &ListedBook, b: &ListedBook) -> Ordering {
    let (band_a, band_b) = (a.difficulty.band(), b.difficulty.band());
    band_a
        .cmp(&band_b)
        .then_with(|| {
            if band_a == DifficultyBand::Fits {
                b.worth_learning.cmp(&a.worth_learning)
            } else {
                Ordering::Equal
            }
        })
        .then_with(|| {
            if band_a == DifficultyBand::Unknown {
                Ordering::Equal
            } else {
                a.difficulty
                    .new_percent()
                    .total_cmp(&b.difficulty.new_percent())
            }
        })
        .then_with(|| b.popularity.cmp(&a.popularity))
        .then_with(|| b.year.cmp(&a.year))
}

/// What changed in a chapter since it was opened, for its end card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChapterSummary {
    /// Words saved to learn (new when the chapter opened, learning now).
    /// Words marked known in bulk are not counted as saved.
    pub saved: u32,
    /// Words raised to a better known level.
    pub raised: u32,
    /// Words still new.
    pub still_new: u32,
}

/// How well a level is known, for "raised": new 0, levels 1–5, known 6.
fn known_rank(status: Option<Status>) -> u8 {
    match status {
        Some(Status::Learning(level)) => level,
        Some(Status::WellKnown) => 6,
        Some(Status::Ignored) | None => 0,
    }
}

/// Compares a chapter's words now with when it was opened (term key →
/// level, `None` for new). Words with no level of their own (names, forms
/// coloured through their word) should be left out of both: they change
/// with another word.
#[must_use]
pub fn chapter_summary(
    opened: &HashMap<String, Option<Status>>,
    now: &HashMap<String, Option<Status>>,
) -> ChapterSummary {
    let mut summary = ChapterSummary::default();
    for (key, status) in now {
        let before = opened.get(key).copied().flatten();
        if status.is_none() {
            summary.still_new += 1;
        } else if before.is_none() {
            if matches!(status, Some(Status::Learning(_))) {
                summary.saved += 1;
            }
        } else if known_rank(*status) > known_rank(before) {
            summary.raised += 1;
        }
    }
    summary
}

mod words;
pub use words::{
    arrange_words, ListedWord, WordArrangement, WordCounts, WordFilter, WordSort, WordSource,
    WordView,
};

#[cfg(test)]
mod tests;
