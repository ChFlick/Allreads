//! `App`'s calls for importing known words from Anki or a text export.

use std::fs;
use std::path::Path;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{
    ImportFieldGuess, ImportGroup, ImportOptions, ImportRow, ImportSourceCount, ImportStatus,
    ImportSummary,
};

/// The largest text export read for import: far beyond any word list, small
/// enough to read into memory on a phone.
const MAX_TEXT_IMPORT_BYTES: u64 = 50 * 1024 * 1024;

impl App {
    /// The articles stripped from imported words in a language ("le|la|les|l'").
    fn articles(&self, language_code: &str) -> Result<String, AllreadsError> {
        Ok(self
            .db()?
            .language(language_code)?
            .ok_or_else(|| AllreadsError::Missing {
                what: format!("language {language_code}"),
            })?
            .articles)
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// The word an import would take from a field, for the import screen's
    /// samples: "le chat (m.)" → "chat". `None` if nothing usable is left.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language.
    pub fn clean_import_word(
        &self,
        language_code: String,
        raw: String,
    ) -> Result<Option<String>, AllreadsError> {
        let articles = self.articles(&language_code)?;
        Ok(allreads_core::import::clean_word(&raw, &articles))
    }

    /// A meaning field as the import would store it (tags, sounds and extra
    /// spaces gone), for the samples on the import screen.
    #[must_use]
    pub fn clean_import_meaning(&self, raw: String) -> Option<String> {
        allreads_core::import::clean_meaning(&raw)
    }

    /// The fields an import of `group` most likely wants: the word (not an
    /// index or a sentence) and, if one is named like it, the meaning.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language.
    pub fn guess_import_fields(
        &self,
        language_code: String,
        group: ImportGroup,
    ) -> Result<ImportFieldGuess, AllreadsError> {
        let articles = self.articles(&language_code)?;
        let notes: Vec<Vec<String>> = group.notes.into_iter().map(|note| note.fields).collect();
        let guess = allreads_core::import::guess_fields(&group.fields, &notes, &articles);
        Ok(ImportFieldGuess {
            word: guess.word.and_then(|f| u32::try_from(f).ok()),
            meaning: guess.meaning.and_then(|f| u32::try_from(f).ok()),
        })
    }

    /// Where the language's words were imported from, with how many words
    /// each still has (the vocabulary check is left out).
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn import_sources(
        &self,
        language_code: String,
    ) -> Result<Vec<ImportSourceCount>, AllreadsError> {
        Ok(self
            .db()?
            .import_sources(&language_code)?
            .into_iter()
            .map(|(source, words)| ImportSourceCount {
                source,
                words: u32::try_from(words).unwrap_or(u32::MAX),
            })
            .collect())
    }

    /// Removes the words imported from `source` (those with an `AnkiDroid`
    /// card Allreads made stay). Returns how many were removed.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn remove_imported(
        &self,
        language_code: String,
        source: String,
    ) -> Result<u32, AllreadsError> {
        let removed = self.db()?.remove_imported(&language_code, &source)?;
        Ok(u32::try_from(removed).unwrap_or(u32::MAX))
    }

    /// Reads a file to import words from: an Anki deck (`.apkg`, `.colpkg`),
    /// one group per note type with review progress; or a text export (Anki's
    /// "Notes in Plain Text", CSV, TSV), one group named after the file.
    /// `name` is the file's name as the user picked it.
    ///
    /// # Errors
    /// Returns `InvalidInput` for a file that cannot be read as either, and
    /// `Storage` if it cannot be opened.
    pub fn read_import_file(
        &self,
        path: String,
        name: String,
    ) -> Result<Vec<ImportGroup>, AllreadsError> {
        let storage = |e: std::io::Error| AllreadsError::Storage {
            reason: e.to_string(),
        };
        let lower = name.to_lowercase();
        // A deck by its name, or by its content (a zip) when the name lacks
        // the extension, as files shared from some apps do.
        if lower.ends_with(".apkg") || lower.ends_with(".colpkg") || is_zip(Path::new(&path))? {
            let sources =
                allreads_core::apkg::read_apkg(Path::new(&path), &self.data_dir.join("cache"))?;
            return Ok(sources.into_iter().map(ImportGroup::from).collect());
        }
        let size = fs::metadata(&path).map_err(storage)?.len();
        if size > MAX_TEXT_IMPORT_BYTES {
            return Err(AllreadsError::InvalidInput {
                reason: "the file is too large for a text export".into(),
            });
        }
        let bytes = fs::read(&path).map_err(storage)?;
        // Text never holds NUL bytes; images, PDFs and other binaries do.
        if bytes.contains(&0) {
            return Err(AllreadsError::InvalidInput {
                reason: "the file is neither an Anki deck nor a text export".into(),
            });
        }
        // Text exports are UTF-8; anything else is read with replacement characters.
        let text = String::from_utf8_lossy(&bytes);
        let source = allreads_core::import::read_text_export(&text, &name);
        if source.notes.is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "the file holds no rows to import".into(),
            });
        }
        Ok(vec![source.into()])
    }

    /// Imports words picked from notes: each row's word is cleaned, its status
    /// set by `status`, and saved under "the more known status wins". `source`
    /// is the badge ("Anki · French vocabulary"); with `from_anki`, the words
    /// already have cards and are never sent to AnkiDroid.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, `InvalidInput` for a fixed
    /// status of New, and `Database` if saving fails (then nothing is saved).
    pub fn import_words(
        &self,
        language_code: String,
        source: String,
        rows: Vec<ImportRow>,
        status: ImportStatus,
        options: ImportOptions,
    ) -> Result<ImportSummary, AllreadsError> {
        use allreads_core::db::import::ImportedWord;
        use allreads_core::import::{clean_meaning, clean_word, status_for};
        let fixed = match status {
            ImportStatus::Fixed { status } => {
                Some(
                    status
                        .to_status()?
                        .ok_or_else(|| AllreadsError::InvalidInput {
                            reason: "an import cannot mark words as new".into(),
                        })?,
                )
            }
            ImportStatus::FollowReviews => None,
        };
        let articles = self.articles(&language_code)?;
        let mut skipped = 0;
        let mut words = Vec::new();
        for row in rows {
            let progress = row
                .progress
                .map_or(allreads_core::import::CardProgress::New, Into::into);
            let (Some(text), Some(status)) = (
                clean_word(&row.word, &articles),
                fixed.or_else(|| status_for(progress)),
            ) else {
                skipped += 1;
                continue;
            };
            words.push(ImportedWord {
                text,
                meaning: row.meaning.as_deref().and_then(clean_meaning),
                status,
            });
        }
        let done = self.db()?.import_words(
            &language_code,
            source.trim(),
            allreads_core::db::import::ImportOptions {
                card_elsewhere: options.from_anki,
                forms_follow: options.forms_follow,
                replace: options.replace,
            },
            &words,
        )?;
        Ok(ImportSummary {
            added: done.added,
            upgraded: done.upgraded,
            unchanged: done.unchanged,
            skipped,
        })
    }
}

/// Whether the file starts like a zip archive (an `.apkg`), whatever its name.
///
/// # Errors
/// Returns `Storage` if the file cannot be opened.
pub(crate) fn is_zip(path: &Path) -> Result<bool, AllreadsError> {
    use std::io::Read;
    let mut start = [0u8; 4];
    let mut file = fs::File::open(path).map_err(|e| AllreadsError::Storage {
        reason: e.to_string(),
    })?;
    let read = file.read(&mut start).map_err(|e| AllreadsError::Storage {
        reason: e.to_string(),
    })?;
    Ok(read == 4 && start == *b"PK\x03\x04")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{CardProgress, WordStatus};
    use crate::test_support::*;

    #[test]
    fn words_import_with_cleanup_status_rules_and_a_badge() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert_eq!(
            app.clean_import_word("fr".into(), "le chat (m.)".into())
                .unwrap()
                .as_deref(),
            Some("chat")
        );
        let row = |word: &str, meaning: Option<&str>, progress| ImportRow {
            word: word.into(),
            meaning: meaning.map(str::to_string),
            progress,
        };
        let rows = vec![
            row(
                "le <b>chat</b>",
                Some("cat<br>kitty"),
                Some(CardProgress::Interval { days: 30 }),
            ),
            row("chien", None, Some(CardProgress::Interval { days: 4 })),
            row("oiseau", None, Some(CardProgress::Suspended)),
            row("[sound:x.mp3]", None, None),
        ];
        let summary = app
            .import_words(
                "fr".into(),
                "Anki · Animaux".into(),
                rows.clone(),
                ImportStatus::FollowReviews,
                ImportOptions {
                    from_anki: true,
                    forms_follow: true,
                    replace: false,
                },
            )
            .unwrap();
        assert_eq!((summary.added, summary.skipped), (2, 2));
        let chat = app.find_term("fr".into(), "chat".into()).unwrap().unwrap();
        assert_eq!(
            (
                chat.status,
                chat.translation.as_str(),
                chat.imported_from.as_str()
            ),
            (WordStatus::WellKnown, "cat; kitty", "Anki · Animaux")
        );
        assert_eq!(
            app.find_term("fr".into(), "chien".into())
                .unwrap()
                .unwrap()
                .status,
            WordStatus::Learning { level: 3 }
        );
        // Again with one level for all: nothing is downgraded.
        let again = app
            .import_words(
                "fr".into(),
                "Anki · Animaux".into(),
                rows,
                ImportStatus::Fixed {
                    status: WordStatus::Learning { level: 1 },
                },
                ImportOptions {
                    from_anki: true,
                    forms_follow: true,
                    replace: false,
                },
            )
            .unwrap();
        assert_eq!(
            (again.added, again.upgraded, again.unchanged, again.skipped),
            (1, 0, 2, 1)
        );
        assert!(app
            .import_words(
                "fr".into(),
                "x".into(),
                Vec::new(),
                ImportStatus::Fixed {
                    status: WordStatus::New
                },
                ImportOptions {
                    from_anki: false,
                    forms_follow: true,
                    replace: false
                },
            )
            .is_err());
    }

    #[test]
    fn a_text_export_is_read_as_one_group() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let file = dir.path().join("upload");
        fs::write(
            &file,
            "#separator:tab\n#columns:Front\tBack\nle chat\tcat\n",
        )
        .unwrap();
        let groups = app
            .read_import_file(file.display().to_string(), "Vocab.txt".into())
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(
            (groups[0].name.as_str(), groups[0].fields.len()),
            ("Vocab.txt", 2)
        );
        assert_eq!(groups[0].notes[0].fields, ["le chat", "cat"]);
        fs::write(&file, "").unwrap();
        assert!(app
            .read_import_file(file.display().to_string(), "x.csv".into())
            .is_err());
        assert!(app
            .read_import_file(file.display().to_string(), "x.apkg".into())
            .is_err());
        // Binary files are refused, not read as rows of noise.
        fs::write(&file, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
        assert!(app
            .read_import_file(file.display().to_string(), "photo.png".into())
            .is_err());
        // A zip without the deck's extension is read as a deck (and refused
        // here, since it holds no collection), not as text.
        fs::write(&file, b"PK\x03\x04rest").unwrap();
        assert!(app
            .read_import_file(file.display().to_string(), "shared-file".into())
            .is_err());
    }
}
