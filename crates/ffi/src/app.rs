//! `App`: the library object Kotlin creates once. Its calls live next to the
//! feature they serve (`books`, `chapters`, `words`, …); here is what they share:
//! opening the database, languages and preferences.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use allreads_core::catalog::Catalog;
use allreads_core::db::Database;
use allreads_core::dictionary::Dictionary;
use allreads_core::library::OpenedBook;
use allreads_core::presets::builtin_presets;
use allreads_core::text::LanguageRules;

use crate::error::{lock, AllreadsError};
use crate::records::{AppPreferences, LanguageInfo};

/// The app's library: one `SQLite` database and the books opened from it.
///
/// Create it once and keep it for the life of the app. Kotlin calls it on
/// `Dispatchers.IO`, so shared state sits behind a `Mutex`.
#[derive(uniffi::Object)]
pub struct App {
    pub(crate) db: Mutex<Database>,
    /// Set when a restore could not reopen the database: `db` is then an
    /// empty stand-in, so every call fails until the app restarts.
    pub(crate) needs_restart: AtomicBool,
    pub(crate) data_dir: PathBuf,
    /// Recently opened books, most recent last, so reading a chapter does not
    /// re-parse the file. Capped at [`OPEN_BOOKS`] to bound memory and file handles.
    pub(crate) open_books: Mutex<Vec<(i64, Arc<OpenedBook>)>>,
    /// Installed dictionaries opened so far, by pair (e.g. `fr-en`).
    pub(crate) dictionaries: Mutex<HashMap<String, Dictionary>>,
    /// Installed book catalogs opened so far, by language (see `catalog.rs`).
    pub(crate) catalogs: Mutex<HashMap<String, Catalog>>,
    /// Each book list's books with their fit, as `catalog_books` worked them
    /// out last, for arranging without sending the books back (`arrange.rs`).
    pub(crate) catalog_fits: Mutex<HashMap<String, Vec<allreads_core::arrange::ListedBook>>>,
    /// Each language's saved words as `list_terms` listed them last, for
    /// arranging the Words screen without sending them back (`arrange.rs`).
    pub(crate) listed_words: Mutex<HashMap<String, Vec<allreads_core::arrange::ListedWord>>>,
}

/// Opens (or creates) the database in `folder`, adding any built-in
/// language that is missing.
fn open_database(folder: &Path) -> Result<Database, AllreadsError> {
    let db = Database::open(&folder.join("allreads.db"))?;
    let presets = builtin_presets().map_err(|e| AllreadsError::Database {
        reason: e.to_string(),
    })?;
    for preset in &presets {
        db.sync_builtin_language(preset)?;
    }
    Ok(db)
}

impl App {
    /// Opens the database in the data folder again, after a restore.
    pub(crate) fn open_database(&self) -> Result<Database, AllreadsError> {
        open_database(&self.data_dir)
    }

    /// A stored id setting; an unreadable value counts as unset.
    pub(crate) fn setting_id(&self, key: &str) -> Result<Option<i64>, AllreadsError> {
        Ok(self
            .db()?
            .setting(key)?
            .and_then(|value| value.parse().ok()))
    }

    pub(crate) fn db(&self) -> Result<MutexGuard<'_, Database>, AllreadsError> {
        if self.needs_restart.load(Ordering::SeqCst) {
            return Err(AllreadsError::RestartNeeded);
        }
        Ok(lock(&self.db))
    }

    /// The tokenizing rules of a stored language.
    pub(crate) fn rules(&self, language_code: &str) -> Result<Arc<LanguageRules>, AllreadsError> {
        self.db()?
            .rules(language_code)?
            .ok_or_else(|| AllreadsError::Missing {
                what: format!("language {language_code}"),
            })
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Opens the library in `data_dir`, creating the database on first run and
    /// adding any built-in language that is missing.
    ///
    /// # Errors
    /// Returns `DataFolderMissing` if the folder does not exist, and `Database`
    /// if the database cannot be opened or migrated.
    #[uniffi::constructor]
    pub fn new(data_dir: String) -> Result<Arc<Self>, AllreadsError> {
        let folder = PathBuf::from(&data_dir);
        if !folder.is_dir() {
            return Err(AllreadsError::DataFolderMissing { path: data_dir });
        }
        let db = open_database(&folder)?;
        Ok(Arc::new(Self {
            db: Mutex::new(db),
            needs_restart: AtomicBool::new(false),
            data_dir: folder,
            open_books: Mutex::new(Vec::new()),
            dictionaries: Mutex::new(HashMap::new()),
            catalogs: Mutex::new(HashMap::new()),
            catalog_fits: Mutex::new(HashMap::new()),
            listed_words: Mutex::new(HashMap::new()),
        }))
    }

    /// The version of the database schema. Useful to check after an update.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn schema_version(&self) -> Result<i64, AllreadsError> {
        Ok(self.db()?.schema_version()?)
    }

    /// The codes of the languages books can be imported in, sorted.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn language_codes(&self) -> Result<Vec<String>, AllreadsError> {
        Ok(self
            .db()?
            .languages()?
            .into_iter()
            .map(|language| language.code)
            .collect())
    }

    /// Details of a stored language, or `None` if it is not stored.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn language_info(
        &self,
        language_code: String,
    ) -> Result<Option<LanguageInfo>, AllreadsError> {
        Ok(self
            .db()?
            .language(&language_code)?
            .map(|language| LanguageInfo {
                code: language.code,
                name: language.name,
                dictionary_url: language.dictionary_url,
                tts_locale: language.tts_locale,
                right_to_left: language.rtl,
            }))
    }

    /// The app's preferences, with defaults for any never set.
    ///
    /// # Errors
    /// Returns `Database` if the setting cannot be read.
    pub fn preferences(&self) -> Result<AppPreferences, AllreadsError> {
        Ok(self.db()?.preferences()?.into())
    }

    /// Whether preferences were ever stored here, so the app can copy its
    /// older, Android-side settings in once.
    ///
    /// # Errors
    /// Returns `Database` if the setting cannot be read.
    pub fn has_stored_preferences(&self) -> Result<bool, AllreadsError> {
        Ok(self.db()?.stored_preferences()?.is_some())
    }

    /// Stores the app's preferences.
    ///
    /// # Errors
    /// Returns `Database` if the setting cannot be written.
    pub fn set_preferences(&self, preferences: AppPreferences) -> Result<(), AllreadsError> {
        Ok(self.db()?.set_preferences(&preferences.into())?)
    }
}

#[cfg(test)]
mod tests {
    use allreads_core::db::SCHEMA_VERSION;

    use super::*;
    use crate::test_support::*;

    #[test]
    fn a_panic_while_the_database_is_locked_does_not_break_later_calls() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = app.db().unwrap();
            panic!("a bug while the database is locked");
        }));
        assert!(result.is_err());
        assert!(app.db.is_poisoned());
        // The next call works, and clears the poison.
        assert!(app.db().is_ok());
        assert!(!app.db.is_poisoned());
    }

    #[test]
    fn app_creates_the_database_and_built_in_languages_on_first_run() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert_eq!(app.schema_version().unwrap(), SCHEMA_VERSION);
        assert!(dir.path().join("allreads.db").is_file());
        assert_eq!(app.language_codes().unwrap(), ["de", "en", "es", "fr"]);
    }

    #[test]
    fn app_refuses_a_missing_data_folder() {
        let result = App::new("/no/such/allreads/folder".to_string());
        assert!(matches!(
            result,
            Err(AllreadsError::DataFolderMissing { .. })
        ));
    }

    #[test]
    fn language_info_has_the_dictionary_url() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let french = app.language_info("fr".into()).unwrap().unwrap();
        assert_eq!(french.name, "French");
        assert!(french.dictionary_url.contains("{term}"));
        assert_eq!(french.tts_locale, "fr-FR");
        assert_eq!(app.language_info("zz".into()).unwrap(), None);
    }
}
