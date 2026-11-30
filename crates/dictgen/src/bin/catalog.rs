//! `catalog`: builds a book catalog for the app's "Find a book".
//!
//! ```text
//! cargo run --release -p allreads-dictgen --bin catalog -- \
//!     --list books.jsonl --books epubs/ --dictionary fr-en.sqlite \
//!     --language fr --output fr-books.sqlite
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

/// Builds an Allreads book catalog from EPUB files and a list describing them.
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// The books, one JSON object per line (id, title, author, subjects, url, popularity, year).
    #[arg(long)]
    list: PathBuf,
    /// The folder with the books as `<id>.epub`. Without it, the books are
    /// listed without word counts ("not counted yet" in the app).
    #[arg(long)]
    books: Option<PathBuf>,
    /// The offline dictionary to count with, as the app does once it is installed.
    #[arg(long)]
    dictionary: Option<PathBuf>,
    /// Instead of building: write the listed books still without cached
    /// counts to this file, one "id url" per line, newest first.
    #[arg(long)]
    missing: Option<PathBuf>,
    /// The books' language code, e.g. `fr`.
    #[arg(long)]
    language: String,
    /// Where to write the catalog (must not exist yet).
    #[arg(long, required_unless_present = "missing")]
    output: Option<PathBuf>,
    /// A folder that keeps each book's counts between runs (per count
    /// stamp): cached books are not counted again and need no EPUB.
    #[arg(long)]
    counts_cache: Option<PathBuf>,
    /// Counted texts shorter than this many running words are left out.
    #[arg(long, default_value_t = allreads_dictgen::catalog::MIN_WORDS)]
    min_words: u64,
    /// The build date stored in the file, e.g. `2026-12-01`.
    #[arg(long, default_value = "unknown")]
    built: String,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if let Some(missing) = &args.missing {
        let Some(cache) = args.counts_cache.as_deref() else {
            eprintln!("catalog: --missing needs --counts-cache");
            return ExitCode::FAILURE;
        };
        let books = match allreads_dictgen::catalog::missing_books(
            &args.list,
            args.dictionary.as_deref(),
            &args.language,
            cache,
        ) {
            Ok(books) => books,
            Err(message) => {
                eprintln!("catalog: {message}");
                return ExitCode::FAILURE;
            }
        };
        let lines: String = books
            .iter()
            .map(|(id, url)| format!("{id} {url}\n"))
            .collect();
        if let Err(e) = std::fs::write(missing, lines) {
            eprintln!("catalog: {}: {e}", missing.display());
            return ExitCode::FAILURE;
        }
        println!("{} books without counts yet", books.len());
        return ExitCode::SUCCESS;
    }
    let output = args.output.clone().unwrap_or_default();
    match allreads_dictgen::catalog::build_catalog(
        &args.list,
        args.books.as_deref(),
        args.dictionary.as_deref(),
        &args.language,
        &output,
        &args.built,
        &allreads_dictgen::catalog::CatalogOptions {
            counts_cache: args.counts_cache.clone(),
            min_words: args.min_words,
        },
    ) {
        Ok(summary) => {
            let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
            println!(
                "{}: {} books ({} counted, {} short texts left out), {} running words, {} KB",
                output.display(),
                summary.books,
                summary.counted,
                summary.short,
                summary.running_words,
                size / 1024
            );
            for skipped in &summary.skipped {
                println!("skipped {skipped}");
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("catalog: {message}");
            ExitCode::FAILURE
        }
    }
}
