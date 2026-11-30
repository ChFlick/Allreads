//! `wikisource`: turns Wikisource's OPDS feed into the book list `catalog` reads.
//!
//! ```text
//! curl -o feed.xml https://ws-export.wmcloud.org/opds/fr/Bon_pour_export.xml
//! cargo run --release -p allreads-dictgen --bin wikisource -- --feed feed.xml --output books.jsonl
//! ```

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

/// Writes the books of a Wikisource OPDS feed as a book list (one JSON object per line).
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// The downloaded OPDS feed.
    #[arg(long)]
    feed: PathBuf,
    /// Where to write the list.
    #[arg(long)]
    output: PathBuf,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let run = || -> Result<(), String> {
        let xml = std::fs::read_to_string(&args.feed)
            .map_err(|e| format!("{}: {e}", args.feed.display()))?;
        let (books, summary) = allreads_dictgen::wikisource::read_feed(&xml)?;
        let mut out = std::io::BufWriter::new(
            std::fs::File::create(&args.output)
                .map_err(|e| format!("{}: {e}", args.output.display()))?,
        );
        for book in &books {
            let line = serde_json::to_string(book).map_err(|e| e.to_string())?;
            writeln!(out, "{line}").map_err(|e| e.to_string())?;
        }
        println!(
            "{}: {} books from {} entries ({} parts of larger works and {} without an EPUB left out)",
            args.output.display(),
            books.len(),
            summary.entries,
            summary.parts,
            summary.without_epub
        );
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("wikisource: {message}");
            ExitCode::FAILURE
        }
    }
}
