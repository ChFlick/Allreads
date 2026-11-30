//! Building a book catalog for "Find a book": counts each book's words with
//! the app's own rules and writes them with [`CatalogWriter`].
//!
//! The input is a folder of EPUB files named `<id>.epub` and a list with one
//! JSON object per line describing them:
//!
//! ```text
//! {"id": 4650, "title": "Candide", "author": "Voltaire", "subjects": ["Satire"],
//!  "url": "https://www.gutenberg.org/ebooks/4650.epub3.images", "popularity": 1200}
//! ```
//!
//! Fetching the books and writing the list is the workflow's job, so this
//! part works the same for any source.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use allreads_core::catalog::{CatalogWriter, NewCatalogBook};
use allreads_core::dictionary::{Dictionary, DictionaryError, WordKinds};
use allreads_core::library::OpenedBook;
use allreads_core::presets::builtin_presets;
use allreads_core::text::LanguageRules;
use allreads_core::word_tally::{count_book, count_stamp, dictionary_identity, BookWord, Lookup};
use serde::Deserialize;

/// One line of the book list.
#[derive(Debug, Deserialize)]
struct ListedBook {
    id: i64,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    subjects: Vec<String>,
    url: String,
    #[serde(default)]
    popularity: u32,
    #[serde(default)]
    year: Option<i32>,
}

/// What a build did, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CatalogSummary {
    pub books: usize,
    /// Listed books whose EPUB was missing or could not be read.
    pub skipped: Vec<String>,
    pub running_words: u64,
    /// Books with word counts (the rest are listed as not counted yet).
    pub counted: usize,
    /// Counted texts under [`MIN_WORDS`], left out.
    pub short: usize,
}

/// Counted texts shorter than this are left out: single poems, letters,
/// articles, not something to read as a book.
pub const MIN_WORDS: u64 = 2_000;

/// How a build counts and filters.
#[derive(Debug, Clone, Default)]
pub struct CatalogOptions {
    /// Keeps each book's counts between runs (see [`build_catalog`]).
    pub counts_cache: Option<std::path::PathBuf>,
    /// Counted texts shorter than this are left out (0: none are).
    pub min_words: u64,
}

/// Builds a catalog at `output` from the books in `list`. Each book's words
/// come from `counts_cache` (one file per book, kept between runs), else
/// from its EPUB in `books_dir`, counted and then cached; a book with
/// neither is listed without word counts ("not counted yet" in the app).
/// `books_dir` and `counts_cache` may both be `None` for a list of books
/// only. Books are counted for `language` with the offline dictionary at
/// `dictionary`, as the app counts them once that dictionary is installed.
///
/// # Errors
/// Returns a message if the list, the dictionary or the output cannot be
/// used. A single unreadable book is skipped and reported instead.
pub fn build_catalog(
    list: &Path,
    books_dir: Option<&Path>,
    dictionary: Option<&Path>,
    language: &str,
    output: &Path,
    built: &str,
    options: &CatalogOptions,
) -> Result<CatalogSummary, String> {
    let counts_cache = options.counts_cache.as_deref();
    let preset = builtin_presets()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|p| p.code == language)
        .ok_or_else(|| format!("no preset for language {language}"))?;
    let rules = LanguageRules::new(&preset).map_err(|e| e.to_string())?;
    let dictionary = dictionary
        .map(|path| Dictionary::open(path).map_err(|e| format!("{}: {e}", path.display())))
        .transpose()?;
    let identity = match &dictionary {
        Some(d) => Some(dictionary_identity(
            language,
            d.meta("built").map_err(|e| e.to_string())?.as_deref(),
        )),
        None => None,
    };
    let stamp = count_stamp(identity.as_deref());
    let lookup = |key: &str| -> Result<WordKinds, DictionaryError> {
        match &dictionary {
            Some(d) => d.word_kinds(key),
            None => Ok(WordKinds::default()),
        }
    };
    let lookup_ref: &dyn Fn(&str) -> Result<WordKinds, DictionaryError> = &lookup;

    let mut writer =
        CatalogWriter::create(output, language, &stamp, built).map_err(|e| e.to_string())?;
    let mut summary = CatalogSummary::default();
    let lines = BufReader::new(File::open(list).map_err(|e| format!("{}: {e}", list.display()))?);
    for (number, line) in lines.lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let listed: ListedBook = serde_json::from_str(&line)
            .map_err(|e| format!("{} line {}: {e}", list.display(), number + 1))?;
        // Counts from an earlier run, kept per count stamp (a new dictionary
        // or counting rule starts afresh).
        let cached = counts_cache.map(|dir| {
            dir.join(cache_folder(&stamp))
                .join(format!("{}.tsv", listed.id))
        });
        let epub = books_dir.map(|dir| dir.join(format!("{}.epub", listed.id)));
        let counted = match (&cached, &epub) {
            (Some(file), _) if file.exists() => read_counts(file),
            (_, Some(epub)) if epub.exists() => {
                let words = count(
                    epub,
                    &rules,
                    language,
                    dictionary.as_ref().map(|_| lookup_ref),
                );
                if let (Ok(words), Some(file)) = (&words, &cached) {
                    write_counts(file, words)?;
                }
                words
            }
            // A missing EPUB with a books folder given: the download failed.
            (_, Some(epub)) if counts_cache.is_none() => {
                Err(format!("{} is missing", epub.display()))
            }
            // Not downloaded (yet): listed without counts.
            _ => Ok(HashMap::new()),
        };
        let words = match counted {
            Ok(words) => words,
            Err(reason) => {
                summary
                    .skipped
                    .push(format!("{} ({}): {reason}", listed.id, listed.title));
                continue;
            }
        };
        let running: u64 = words
            .values()
            .filter(|w| !w.is_name)
            .map(|w| u64::from(w.count))
            .sum();
        if !words.is_empty() && running < options.min_words {
            summary.short += 1;
            continue;
        }
        if !words.is_empty() {
            summary.counted += 1;
        }
        let book = NewCatalogBook {
            id: listed.id,
            title: listed.title,
            author: listed.author,
            subjects: listed.subjects,
            url: listed.url,
            popularity: listed.popularity,
            year: listed.year,
        };
        writer.add_book(&book, &words).map_err(|e| e.to_string())?;
        summary.books += 1;
        summary.running_words += words
            .values()
            .filter(|w| !w.is_name)
            .map(|w| u64::from(w.count))
            .sum::<u64>();
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(summary)
}

/// One book's words, counted as the app counts a library book.
/// The listed books without cached counts for the stamp `dictionary` gives,
/// newest first (books without a year last): what a run should download.
/// As (id, EPUB link) pairs.
///
/// # Errors
/// Returns a message if the list or the dictionary cannot be read.
pub fn missing_books(
    list: &Path,
    dictionary: Option<&Path>,
    language: &str,
    counts_cache: &Path,
) -> Result<Vec<(i64, String)>, String> {
    let identity = match dictionary {
        Some(path) => {
            let d = Dictionary::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(dictionary_identity(
                language,
                d.meta("built").map_err(|e| e.to_string())?.as_deref(),
            ))
        }
        None => None,
    };
    let folder = counts_cache.join(cache_folder(&count_stamp(identity.as_deref())));
    let text = std::fs::read_to_string(list).map_err(|e| format!("{}: {e}", list.display()))?;
    let mut missing = Vec::new();
    for (number, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let listed: ListedBook = serde_json::from_str(line)
            .map_err(|e| format!("{} line {}: {e}", list.display(), number + 1))?;
        if !folder.join(format!("{}.tsv", listed.id)).exists() {
            missing.push((listed.year, listed.id, listed.url));
        }
    }
    missing.sort_by_key(|book| std::cmp::Reverse(book.0));
    Ok(missing.into_iter().map(|(_, id, url)| (id, url)).collect())
}

/// The cache folder for a count stamp ("3.4/fr-en 2026-11-30" →
/// "3.4_fr-en_2026-11-30"), safe as a file name.
fn cache_folder(stamp: &str) -> String {
    stamp
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A book's counted words, one per line: key, count, dictionary form, name (0/1).
fn write_counts(file: &Path, words: &HashMap<String, BookWord>) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut text = String::new();
    for (key, word) in words {
        text.push_str(&format!(
            "{key}\t{}\t{}\t{}\n",
            word.count,
            word.lemma_key.as_deref().unwrap_or(""),
            u8::from(word.is_name)
        ));
    }
    std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Reads what [`write_counts`] wrote.
fn read_counts(file: &Path) -> Result<HashMap<String, BookWord>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut words = HashMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let mut parts = line.split('\t');
        let (Some(key), Some(count), Some(lemma), Some(name)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("{}: damaged line", file.display()));
        };
        words.insert(
            key.to_string(),
            BookWord {
                count: count
                    .parse()
                    .map_err(|_| format!("{}: damaged count", file.display()))?,
                lemma_key: (!lemma.is_empty()).then(|| lemma.to_string()),
                is_name: name == "1",
            },
        );
    }
    Ok(words)
}

fn count(
    path: &Path,
    rules: &LanguageRules,
    language: &str,
    lookup: Lookup,
) -> Result<HashMap<String, BookWord>, String> {
    let book = OpenedBook::open(path).map_err(|e| e.to_string())?;
    let chapters = book.chapter_titles().map_err(|e| e.to_string())?.len();
    count_book(&book, chapters, rules, language, lookup).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use allreads_core::catalog::Catalog;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures")
            .join(name)
    }

    /// The test books are tiny: keep them all.
    fn keep_all() -> CatalogOptions {
        CatalogOptions::default()
    }

    #[test]
    fn listed_books_are_counted_into_a_catalog_and_missing_ones_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let books = dir.path().join("books");
        std::fs::create_dir(&books).unwrap();
        std::fs::copy(fixture("tiny.epub"), books.join("1.epub")).unwrap();
        std::fs::copy(fixture("layout.epub"), books.join("2.epub")).unwrap();
        let list = dir.path().join("books.jsonl");
        std::fs::write(
            &list,
            concat!(
                r#"{"id": 1, "title": "Tiny", "author": "A", "subjects": ["Tales"], "url": "https://example.org/1.epub", "popularity": 5, "year": 1912}"#,
                "\n",
                r#"{"id": 2, "title": "Layout", "url": "https://example.org/2.epub", "popularity": 9}"#,
                "\n\n",
                r#"{"id": 3, "title": "Missing", "url": "https://example.org/3.epub"}"#,
                "\n",
            ),
        )
        .unwrap();
        let output = dir.path().join("fr.sqlite");
        let summary = build_catalog(
            &list,
            Some(&books),
            None,
            "fr",
            &output,
            "2026-12-01",
            &keep_all(),
        )
        .unwrap();
        assert_eq!(summary.books, 2);
        assert_eq!(summary.skipped.len(), 1);
        assert!(summary.skipped[0].starts_with("3 (Missing)"));

        let catalog = Catalog::open(&output).unwrap();
        assert_eq!(catalog.language_code(), "fr");
        // No dictionary: the same stamp as the app without one.
        assert_eq!(catalog.count_stamp(), count_stamp(None));
        let ids: Vec<i64> = catalog.books().iter().map(|b| b.id).collect();
        assert_eq!(ids, [2, 1]);
        let total: u64 = catalog.books().iter().map(|b| b.words).sum();
        assert_eq!(total, summary.running_words);
        assert!(total > 0);
        // Nothing saved: every word is new.
        for fit in catalog
            .fit(&allreads_core::catalog::SavedLevels::default())
            .unwrap()
        {
            assert_eq!(fit.difficulty.new_words, fit.difficulty.words);
        }
    }

    #[test]
    fn without_epubs_the_books_are_listed_uncounted() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("books.jsonl");
        std::fs::write(
            &list,
            "{\"id\":7,\"title\":\"Le Grand Meaulnes\",\"author\":\"Alain-Fournier\",\"url\":\"https://example.org/m.epub\",\"year\":1913}\n",
        )
        .unwrap();
        let output = dir.path().join("fr.sqlite");
        let summary =
            build_catalog(&list, None, None, "fr", &output, "2026-12-01", &keep_all()).unwrap();
        assert_eq!((summary.books, summary.running_words), (1, 0));
        let catalog = Catalog::open(&output).unwrap();
        assert_eq!(catalog.books()[0].title, "Le Grand Meaulnes");
        assert_eq!(catalog.books()[0].words, 0);
        let fit = catalog
            .fit(&allreads_core::catalog::SavedLevels::default())
            .unwrap();
        assert_eq!(fit[0].difficulty.words, 0);
    }

    #[test]
    fn counts_are_kept_between_runs_and_short_texts_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let books = dir.path().join("books");
        std::fs::create_dir(&books).unwrap();
        std::fs::copy(fixture("tiny.epub"), books.join("1.epub")).unwrap();
        let list = dir.path().join("books.jsonl");
        std::fs::write(
            &list,
            concat!(
                r#"{"id": 1, "title": "Tiny", "url": "https://example.org/1.epub"}"#,
                "\n",
                r#"{"id": 2, "title": "Not downloaded", "url": "https://example.org/2.epub"}"#,
                "\n",
            ),
        )
        .unwrap();
        let options = CatalogOptions {
            counts_cache: Some(dir.path().join("cache")),
            min_words: 0,
        };
        let first = dir.path().join("first.sqlite");
        let summary =
            build_catalog(&list, Some(&books), None, "fr", &first, "x", &options).unwrap();
        assert_eq!((summary.books, summary.counted), (2, 1));
        // A second run without the EPUB: the counts come from the cache.
        std::fs::remove_file(books.join("1.epub")).unwrap();
        let second = dir.path().join("second.sqlite");
        let again = build_catalog(&list, Some(&books), None, "fr", &second, "x", &options).unwrap();
        assert_eq!(
            (again.counted, again.running_words),
            (1, summary.running_words)
        );
        // With a minimum above the tiny book's length, it is left out.
        let short = CatalogOptions {
            min_words: summary.running_words + 1,
            ..options
        };
        let third = dir.path().join("third.sqlite");
        let filtered = build_catalog(&list, None, None, "fr", &third, "x", &short).unwrap();
        assert_eq!((filtered.books, filtered.short), (1, 1));
    }

    #[test]
    fn a_bad_list_line_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("books.jsonl");
        std::fs::write(&list, "{not json}\n").unwrap();
        let error = build_catalog(
            &list,
            Some(dir.path()),
            None,
            "fr",
            &dir.path().join("out.sqlite"),
            "x",
            &keep_all(),
        )
        .unwrap_err();
        assert!(error.contains("line 1"), "{error}");
    }
}
