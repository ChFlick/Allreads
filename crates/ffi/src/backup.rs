//! Backups of the reader's words, books and settings (see
//! `allreads_core::backup`).

use std::path::Path;
use std::sync::atomic::Ordering;

use allreads_core::backup as core;
use allreads_core::db::Database;

use crate::app::App;
use crate::error::{poisoned, AllreadsError};

/// What is in a backup.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BackupInfo {
    pub app_version: String,
    /// When it was made (Unix milliseconds).
    pub created_at: i64,
    pub books: u32,
    pub words: u32,
    /// False when it was made without books.
    pub includes_books: bool,
}

impl From<core::BackupInfo> for BackupInfo {
    fn from(info: core::BackupInfo) -> Self {
        BackupInfo {
            app_version: info.app_version,
            created_at: info.created_at,
            books: info.books,
            words: info.words,
            includes_books: info.includes_books,
        }
    }
}

/// Reads what the backup at `path` holds, to show before restoring it.
///
/// # Errors
/// Returns `BackupInvalid` for another kind of file and `BackupTooNew` for a
/// backup from a newer version.
#[uniffi::export]
pub fn inspect_backup(path: String) -> Result<BackupInfo, AllreadsError> {
    Ok(core::inspect_backup(Path::new(&path))?.into())
}

#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Writes a backup to `out_path` (a file Kotlin then copies where the
    /// reader chose). Without `include_books` it holds no books.
    ///
    /// # Errors
    /// Returns `Storage` or `Database` if it cannot be written.
    pub fn create_backup(
        &self,
        out_path: String,
        include_books: bool,
        app_version: String,
        now_ms: i64,
    ) -> Result<BackupInfo, AllreadsError> {
        // Hold the database only for the snapshot; the zip, with every book
        // and cover, is written without it so the rest of the app can go on.
        let snapshot = {
            let db = self.db()?;
            core::snapshot_backup(&db, &self.data_dir, include_books, &app_version, now_ms)?
        };
        Ok(snapshot.write(Path::new(&out_path))?.into())
    }

    /// Replaces the database, books and covers with the backup at `path`.
    /// The backup is checked first; if it is refused, nothing changes. The
    /// app should restart its screens afterwards.
    ///
    /// # Errors
    /// Returns `BackupInvalid`, `BackupTooNew`, `Storage` or `Database`.
    pub fn restore_backup(&self, path: String) -> Result<BackupInfo, AllreadsError> {
        let prepared = core::prepare_restore(Path::new(&path), &self.data_dir)?;
        let mut db = self.db()?;
        // Close the database file while it is swapped.
        *db = Database::open_in_memory()?;
        self.open_books.lock().map_err(|_| poisoned())?.clear();
        self.listed_words.lock().map_err(|_| poisoned())?.clear();
        // Book-list fits were worked out from the old words.
        self.catalog_fits.lock().map_err(|_| poisoned())?.clear();
        let finished = core::finish_restore(prepared, &self.data_dir);
        // Open whichever database is in place now: the backup's, or the old
        // one put back after a failure. If it cannot be opened, the app must
        // not go on with the stand-in: every later call fails until a restart.
        match self.open_database() {
            Ok(opened) => *db = opened,
            Err(_) => {
                self.needs_restart.store(true, Ordering::SeqCst);
                return Err(AllreadsError::RestartNeeded);
            }
        }
        Ok(finished?.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{TermInput, WordStatus};

    fn word(text: &str) -> TermInput {
        TermInput {
            language_code: "fr".into(),
            text: text.into(),
            status: WordStatus::Learning { level: 1 },
            translation: String::new(),
            notes: String::new(),
            lemma: None,
            sentence: None,
            sentence_translation: None,
            source_book: None,
            source_chapter: None,
        }
    }

    #[test]
    fn a_running_app_restores_a_backup_in_place() {
        let (one, two, out) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let old = App::new(one.path().display().to_string()).unwrap();
        old.save_term(word("chat")).unwrap();
        let zip = out.path().join("backup.zip").display().to_string();
        old.create_backup(zip.clone(), true, "1.0.0".into(), 1)
            .unwrap();
        assert_eq!(inspect_backup(zip.clone()).unwrap().words, 1);

        let new = App::new(two.path().display().to_string()).unwrap();
        new.save_term(word("chien")).unwrap();
        new.restore_backup(zip).unwrap();
        let keys: Vec<String> = new
            .list_terms("fr".into())
            .unwrap()
            .into_iter()
            .map(|t| t.term_key)
            .collect();
        assert_eq!(keys, ["chat"]);

        let junk = out.path().join("junk.zip");
        std::fs::write(&junk, b"junk").unwrap();
        assert!(matches!(
            new.restore_backup(junk.display().to_string()),
            Err(AllreadsError::BackupInvalid { .. })
        ));
        assert_eq!(new.list_terms("fr".into()).unwrap().len(), 1);
    }

    #[test]
    fn after_a_failed_reopen_every_call_asks_for_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().display().to_string()).unwrap();
        app.needs_restart.store(true, Ordering::SeqCst);
        assert!(matches!(
            app.list_terms("fr".into()),
            Err(AllreadsError::RestartNeeded)
        ));
    }
}
