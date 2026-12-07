//! `dictgen`: builds an offline dictionary file for the app.
//!
//! ```text
//! cargo run --release -p allreads-dictgen -- \
//!     --input kaikki.org-dictionary-French.jsonl.gz --language fr --output fr-en.sqlite \
//!     --frequencies Lexique383.tsv --frequency-source lexique
//! ```
//!
//! Without `--input`, the word frequencies are added to the dictionary at `--output`.
//!
//! Definitions in the language itself, from kaikki.org's French Wiktionary extract:
//!
//! ```text
//! cargo run --release -p allreads-dictgen -- --definitions \
//!     --input raw-wiktextract-data.jsonl.gz --language fr --output fr-fr.sqlite \
//!     --known-from fr-en.sqlite
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

/// Builds an Allreads dictionary from a kaikki.org Wiktionary extract.
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// The extract, as JSON lines (`.jsonl` or `.jsonl.gz`). Leave it out to
    /// add word frequencies to an existing dictionary.
    #[arg(long)]
    input: Option<PathBuf>,
    /// The language code to keep, e.g. `fr`. Its preset gives the term keys.
    #[arg(long)]
    language: String,
    /// Where to write the SQLite file (replaced if it exists).
    #[arg(long)]
    output: PathBuf,
    /// The pair stored in the file, e.g. `fr-en`. Defaults to `<language>-en`,
    /// or `<language>-<language>` with `--definitions`.
    #[arg(long)]
    pair: Option<String>,
    /// Build a definitions file from the Wiktionary edition in the language
    /// itself (kaikki.org's `<language>wiktionary` raw extract).
    #[arg(long, conflicts_with_all = ["frequencies", "frequency_source"])]
    definitions: bool,
    /// With `--definitions`: keep only words this dictionary to English
    /// knows (its headwords and dictionary forms).
    #[arg(long, requires = "definitions")]
    known_from: Option<PathBuf>,
    /// The build date stored in the file, e.g. `2026-11-25`.
    #[arg(long, default_value = "unknown")]
    built: String,
    /// A word-frequency list for the vocabulary check.
    #[arg(long, requires = "frequency_source")]
    frequencies: Option<PathBuf>,
    /// Its format: `lexique` or `frequencywords`.
    #[arg(long, requires = "frequencies")]
    frequency_source: Option<String>,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.input.is_none() && args.frequencies.is_none() {
        eprintln!("dictgen: give --input to build a dictionary, --frequencies to add word frequencies, or both");
        return ExitCode::FAILURE;
    }
    if let Some(input) = &args.input {
        let pair = args.pair.clone().unwrap_or_else(|| {
            if args.definitions {
                format!("{0}-{0}", args.language)
            } else {
                format!("{}-en", args.language)
            }
        });
        let known = match &args.known_from {
            Some(path) => match allreads_dictgen::known_words(path, &args.language) {
                Ok(known) => Some(known),
                Err(message) => {
                    eprintln!("dictgen: {message}");
                    return ExitCode::FAILURE;
                }
            },
            None => None,
        };
        let kind = if args.definitions {
            allreads_dictgen::Kind::Definitions {
                known: known.as_ref(),
            }
        } else {
            allreads_dictgen::Kind::Dictionary
        };
        match allreads_dictgen::build(
            input,
            &args.output,
            &args.language,
            &pair,
            &args.built,
            &kind,
        ) {
            Ok(counts) => println!(
                "{}: {} entries, {} senses, {} forms",
                args.output.display(),
                counts.entries,
                counts.senses,
                counts.forms
            ),
            Err(message) => {
                eprintln!("dictgen: {message}");
                return ExitCode::FAILURE;
            }
        }
    }
    if let (Some(list), Some(name)) = (&args.frequencies, &args.frequency_source) {
        let Some(source) = allreads_dictgen::frequency::source_named(name) else {
            eprintln!("dictgen: unknown frequency source {name:?} (lexique, frequencywords)");
            return ExitCode::FAILURE;
        };
        match allreads_dictgen::frequency::add_frequencies(
            &args.output,
            source.as_ref(),
            list,
            &args.language,
        ) {
            Ok(summary) => println!(
                "{}: {} ranked words with {} forms from {} ({} left out)",
                args.output.display(),
                summary.ranked,
                summary.forms,
                source.name(),
                summary.skipped
            ),
            Err(message) => {
                eprintln!("dictgen: {message}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
