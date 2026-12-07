//! Builds Allreads' offline dictionary files from kaikki.org's Wiktionary
//! extracts. The file format is defined in `allreads_core::dictionary`.

pub mod catalog;
pub mod frequency;
pub mod kaikki;
pub mod wikisource;
pub mod writer;

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use allreads_core::text::LanguageRules;
use flate2::read::GzDecoder;

use crate::kaikki::{convert, KaikkiEntry};
use crate::writer::{Counts, Writer};

/// What [`build`] makes from an extract.
#[derive(Debug, Clone, Copy)]
pub enum Kind<'a> {
    /// A dictionary to English, with forms, synonyms and nouns.
    Dictionary,
    /// Definitions in the language itself. Names are left out, and with
    /// `known`, so is every word not among these term keys (see [`known_words`]).
    Definitions { known: Option<&'a HashSet<String>> },
}

/// The words a dictionary to English knows, as term keys: its headwords
/// (names left out) and its forms' dictionary forms. A definitions file
/// keeps only these, because the app finds definitions through them; this
/// takes the French one from 420,000 entries to about 100,000.
///
/// # Errors
/// Returns a message if the dictionary cannot be read.
pub fn known_words(dictionary: &Path, language: &str) -> Result<HashSet<String>, String> {
    let rules = rules_for(language)?;
    let conn = rusqlite::Connection::open_with_flags(
        dictionary,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|e| format!("{}: {e}", dictionary.display()))?;
    let mut known = HashSet::new();
    let mut entries = conn
        .prepare("SELECT key FROM entry WHERE pos <> 'name'")
        .map_err(|e| e.to_string())?;
    for key in entries
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
    {
        known.insert(key.map_err(|e| e.to_string())?);
    }
    let mut lemmas = conn
        .prepare("SELECT DISTINCT lemma FROM form")
        .map_err(|e| e.to_string())?;
    for lemma in lemmas
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
    {
        let key = rules.term_key(&lemma.map_err(|e| e.to_string())?);
        if !key.is_empty() {
            known.insert(key);
        }
    }
    Ok(known)
}

fn rules_for(language: &str) -> Result<LanguageRules, String> {
    let preset = allreads_core::presets::builtin_presets()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|p| p.code == language)
        .ok_or_else(|| format!("no built-in preset for language {language}"))?;
    LanguageRules::new(&preset)
}

/// Reads the extract at `input` (plain or `.gz`), keeps entries in
/// `language`, and writes the dictionary to `output`.
///
/// With [`Kind::Definitions`], `input` is the Wiktionary edition in the
/// language itself (the French Wiktionary for `fr`), and the file gets only
/// its definitions: no forms, synonyms or nouns (the `-en` dictionary has those).
///
/// # Errors
/// Returns a message for a file that cannot be read or written, or a line
/// that is not JSON.
pub fn build(
    input: &Path,
    output: &Path,
    language: &str,
    pair: &str,
    built: &str,
    kind: &Kind<'_>,
) -> Result<Counts, String> {
    let rules = rules_for(language)?;

    let file = File::open(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let reader: Box<dyn Read> = if input.extension().is_some_and(|e| e == "gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };

    let mut conn = writer::create(output).map_err(|e| e.to_string())?;
    let mut writer = Writer::new(&mut conn).map_err(|e| e.to_string())?;
    for (number, line) in BufReader::new(reader).lines().enumerate() {
        let line = line.map_err(|e| format!("line {}: {e}", number + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        let entry: KaikkiEntry =
            serde_json::from_str(&line).map_err(|e| format!("line {}: {e}", number + 1))?;
        if entry.lang_code != language || entry.word.is_empty() {
            continue;
        }
        if let Kind::Definitions { known } = kind {
            let Some(headword) = kaikki::definitions(&entry, &rules) else {
                continue;
            };
            let wanted =
                headword.pos != "name" && known.is_none_or(|known| known.contains(&headword.key));
            if wanted {
                writer.add_headword(&headword).map_err(|e| e.to_string())?;
            }
            continue;
        }
        let (headword, links) = convert(&entry, &rules);
        if let Some(headword) = headword {
            writer.add_headword(&headword).map_err(|e| e.to_string())?;
        }
        for link in &links {
            writer.add_form(link);
        }
    }
    writer.finish(pair, built).map_err(|e| e.to_string())
}
