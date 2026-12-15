//! `App`: the library object Kotlin creates once, and the calls it offers.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use allreads_core::catalog::Catalog;
use allreads_core::db::book::Book as BookRow;
use allreads_core::db::card::CardFields;
use allreads_core::db::term::NewTerm;
use allreads_core::db::translation_cache::CacheKey;
use allreads_core::db::Database;
use allreads_core::dictionary::{self, common_form, common_form_in, Dictionary, DictionaryError};
use allreads_core::library::{self, OpenedBook};
use allreads_core::presets::builtin_presets;
use allreads_core::reader::{parse_blocks, ParsedChapter};
use allreads_core::text::compound::split_compound;
use allreads_core::text::phrases::{find_phrases, WordSlot};
use allreads_core::text::separable::{find_split_verbs, Slot};
use allreads_core::text::{LanguageRules, PARSER_VERSION};
use allreads_core::translate::deepl::DeepL;
use allreads_core::translate::{TranslateError, TranslationRequest, Translator};
use allreads_core::word_tally;

use crate::error::{lock, AllreadsError};
use crate::records::{
    saturate_u32, AnkiNote, AnkiNoteType, AppPreferences, AvailableDictionary, BookDifficulty,
    BookDifficultyOf, BookMeta, BookSummary, CardInput, Chapter, ChapterBlock, CompoundPart,
    DeepLKeyStatus, Definition, DictionaryLookup, FormCheck, ImportFieldGuess, ImportGroup,
    ImportOptions, ImportRow, ImportSourceCount, ImportStatus, ImportSummary, InstalledDictionary,
    LanguageInfo, MarkedKnown, PhraseMark, PhraseSuggestion, PreparedText, SavedCard, SavedTerm,
    TermInput, Token, Translation, WordProgress, WordStatus,
};

/// How many opened books `App` keeps in memory.
const OPEN_BOOKS: usize = 3;
/// Definitions in the book's language are read for at most this many words:
/// the looked-up word, then its dictionary forms.
const MAX_DEFINITION_WORDS: usize = 3;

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
    fn setting_id(&self, key: &str) -> Result<Option<i64>, AllreadsError> {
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

    /// Runs `f` on the language's `-en` dictionary, opening it on first use.
    /// `None` if no dictionary is installed for the language.
    pub(crate) fn with_dictionary<T>(
        &self,
        language_code: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        self.with_pair(&format!("{}-en", language_code.to_lowercase()), f)
    }

    /// Runs `f` on the language's definitions in the language itself
    /// (`fr-fr`), opening the file on first use. `None` if it is not installed.
    pub(crate) fn with_definitions<T>(
        &self,
        language_code: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        let code = language_code.to_lowercase();
        self.with_pair(&format!("{code}-{code}"), f)
    }

    fn with_pair<T>(
        &self,
        pair: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        let pair = pair.to_string();
        if !dictionary::valid_pair(&pair) {
            return Ok(None);
        }
        let mut open = lock(&self.dictionaries);
        if !open.contains_key(&pair) {
            let path = self.dictionaries_dir().join(format!("{pair}.sqlite"));
            if !path.is_file() {
                return Ok(None);
            }
            open.insert(pair.clone(), Dictionary::open(&path)?);
        }
        Ok(Some(f(&open[&pair])?))
    }

    /// Definitions in the book's language for a looked-up word: the word's
    /// own entries, then its dictionary forms' ("lisait" shows "lire").
    /// Empty when the definitions file is not installed, and when it cannot
    /// be read: the English meanings still show.
    fn definitions_for(
        &self,
        language_code: &str,
        key: &str,
        lookup: &dictionary::Lookup,
    ) -> Vec<Definition> {
        self.read_definitions(language_code, key, lookup)
            .unwrap_or_default()
    }

    fn read_definitions(
        &self,
        language_code: &str,
        key: &str,
        lookup: &dictionary::Lookup,
    ) -> Result<Vec<Definition>, AllreadsError> {
        let rules = self.rules(language_code)?;
        let mut keys = vec![key.to_string()];
        for form in &lookup.forms {
            let lemma_key = rules.key(&form.lemma);
            if !keys.contains(&lemma_key) {
                keys.push(lemma_key);
            }
        }
        let found = self.with_definitions(language_code, |definitions| {
            let mut found: Vec<Definition> = Vec::new();
            for key in keys.iter().take(MAX_DEFINITION_WORDS) {
                for entry in definitions.lookup(key)?.entries {
                    found.push(Definition {
                        word: entry.word,
                        part_of_speech: entry.pos,
                        senses: entry.senses,
                    });
                }
            }
            Ok(found)
        })?;
        Ok(found.unwrap_or_default())
    }

    fn dictionaries_dir(&self) -> PathBuf {
        self.data_dir.join("dictionaries")
    }

    pub(crate) fn catalogs_dir(&self) -> PathBuf {
        self.data_dir.join("catalogs")
    }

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

    fn books_dir(&self) -> PathBuf {
        self.data_dir.join("books")
    }

    /// Writes paragraphs as a TXT book in the books folder.
    fn write_text(
        &self,
        title: String,
        language: Option<String>,
        paragraphs: &[String],
    ) -> Result<PreparedText, AllreadsError> {
        let path =
            library::write_text_book(&self.books_dir(), &title, paragraphs).map_err(|e| {
                AllreadsError::Storage {
                    reason: e.to_string(),
                }
            })?;
        // The title as the file name keeps it (reserved characters removed).
        let title = path
            .file_stem()
            .map_or(title, |stem| stem.to_string_lossy().into_owned());
        Ok(PreparedText {
            path: path.display().to_string(),
            title,
            language,
        })
    }

    fn covers_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    /// The opened book for `book_id`, opening its file on first use.
    fn opened_book(&self, book_id: i64) -> Result<Arc<OpenedBook>, AllreadsError> {
        {
            let mut books = lock(&self.open_books);
            if let Some(position) = books.iter().position(|(id, _)| *id == book_id) {
                // Move it to the end: it is now the most recently used.
                let entry = books.remove(position);
                let book = Arc::clone(&entry.1);
                books.push(entry);
                return Ok(book);
            }
        }
        let row = self.book_row(book_id)?;
        // Parse without holding any lock; another thread may race us, which is harmless.
        let book = Arc::new(OpenedBook::open(Path::new(&row.file_path))?);
        self.repair_chapter_list(&row, &book)?;
        self.remember_open_book(book_id, Arc::clone(&book))?;
        Ok(book)
    }

    /// Brings the stored chapter list in line with the book file, e.g. for a
    /// book imported before empty chapters were skipped: titles are rewritten,
    /// cached chapters dropped, and a position past the end reset.
    fn repair_chapter_list(&self, row: &BookRow, book: &OpenedBook) -> Result<(), AllreadsError> {
        let count = book.meta().chapters;
        let db = self.db()?;
        if db.chapter_titles(row.id)?.len() == count {
            return Ok(());
        }
        db.set_chapter_titles(row.id, &book.chapter_titles()?)?;
        db.clear_chapter_cache(row.id)?;
        if row.chapter_index as usize >= count {
            db.save_position(row.id, 0, 0)?;
        }
        Ok(())
    }

    /// Adds a book to the recently opened list, dropping the oldest past [`OPEN_BOOKS`].
    fn remember_open_book(&self, book_id: i64, book: Arc<OpenedBook>) -> Result<(), AllreadsError> {
        let mut books = lock(&self.open_books);
        books.retain(|(id, _)| *id != book_id);
        books.push((book_id, book));
        if books.len() > OPEN_BOOKS {
            books.remove(0);
        }
        Ok(())
    }

    /// The tokenizing rules of a stored language.
    pub(crate) fn rules(&self, language_code: &str) -> Result<LanguageRules, AllreadsError> {
        let language =
            self.db()?
                .language(language_code)?
                .ok_or_else(|| AllreadsError::Missing {
                    what: format!("language {language_code}"),
                })?;
        LanguageRules::new(&language).map_err(|reason| AllreadsError::Database { reason })
    }

    /// Today's counting stamp for a language: the counting rules and the
    /// installed dictionary's pair and build date, if any.
    fn count_stamp(&self, language_code: &str) -> Result<String, AllreadsError> {
        let dictionary = self.with_dictionary(language_code, |d| d.meta("built"))?;
        let identity = dictionary
            .map(|built| word_tally::dictionary_identity(language_code, built.as_deref()));
        Ok(word_tally::count_stamp(identity.as_deref()))
    }

    /// A chapter's tokens from the cache, or parsed and cached on a miss.
    fn parsed_chapter(&self, row: &BookRow, index: u32) -> Result<ParsedChapter, AllreadsError> {
        let cached = self.db()?.cached_chapter(row.id, index, PARSER_VERSION)?;
        if let Some(chapter) = cached.as_deref().and_then(ParsedChapter::from_bytes) {
            return Ok(chapter);
        }
        // Parse without holding the database lock.
        let rules = self.rules(&row.language_code)?;
        let blocks = self.opened_book(row.id)?.chapter_blocks(index as usize)?;
        let chapter = parse_blocks(&blocks, &rules);
        // The cache only saves time: if writing it fails, the chapter still opens.
        let _ = self
            .db()?
            .store_chapter_cache(row.id, index, PARSER_VERSION, &chapter.to_bytes());
        Ok(chapter)
    }

    /// Translates through any service, using and filling the cache. The
    /// database lock is never held during the network call.
    fn translate_with(
        &self,
        translator: &dyn Translator,
        text: &str,
        context: Option<&str>,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Translation, AllreadsError> {
        let key = CacheKey::new(text, context, source_lang, target_lang, translator.name());
        if key.text.is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "nothing to translate".into(),
            });
        }
        if let Some(cached) = self.db()?.cached_translation(&key)? {
            return Ok(Translation {
                text: cached,
                from_cache: true,
            });
        }
        let translated = translator.translate(&TranslationRequest {
            text: &key.text,
            context: key.context(),
            source: &key.source_lang,
            target: &key.target_lang,
        })?;
        self.db()?.save_translation(&key, &translated)?;
        Ok(Translation {
            text: translated,
            from_cache: false,
        })
    }

    fn book_row(&self, book_id: i64) -> Result<BookRow, AllreadsError> {
        self.db()?
            .book(book_id)?
            .ok_or_else(|| AllreadsError::Missing {
                what: format!("book {book_id}"),
            })
    }

    fn summary(db: &Database, row: BookRow) -> Result<BookSummary, AllreadsError> {
        let chapter_count = saturate_u32(db.chapter_titles(row.id)?.len());
        Ok(BookSummary {
            id: row.id,
            title: row.title,
            author: row.author,
            language_code: row.language_code,
            cover_path: row.cover_path,
            chapter_count,
            chapter_index: row.chapter_index,
            paragraph_index: row.paragraph_index,
            last_read_at: row.last_read_at,
        })
    }

    /// Deletes `path` only if it lies inside the app's data folder. Files the
    /// app did not copy in are never touched.
    fn remove_owned_file(&self, path: &Path) {
        let (Ok(file), Ok(data_dir)) = (path.canonicalize(), self.data_dir.canonicalize()) else {
            return;
        };
        if file.starts_with(&data_dir) {
            let _ = fs::remove_file(file);
        }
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

    /// Every saved word in a language, sorted by term key, for the Words
    /// screen, each saying whether it still waits to go to `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn list_terms(&self, language_code: String) -> Result<Vec<SavedTerm>, AllreadsError> {
        // Words only wait for AnkiDroid once a deck is chosen; read before
        // locking the database, as `setting_id` locks it too.
        let anki_in_use = self.setting_id(ANKI_DECK)?.is_some();
        let db = self.db()?;
        let waiting = if anki_in_use {
            db.waiting_for_anki(&language_code)?
        } else {
            Default::default()
        };
        let in_anki = if anki_in_use {
            db.words_in_anki(&language_code)?
        } else {
            Default::default()
        };
        let terms = db.terms(&language_code)?;
        let summaries = db.card_summaries(&language_code)?;
        let listed = terms
            .iter()
            .map(|term| allreads_core::arrange::ListedWord {
                id: term.id,
                term_key: term.text.clone(),
                translation: term.translation.clone(),
                status: term.status,
                lemma: term.lemma.clone(),
                imported_from: term.imported_from.clone(),
                waiting_for_anki: waiting.contains(&term.id),
                in_anki: in_anki.contains(&term.id),
                card_meanings: summaries
                    .get(&term.id)
                    .map(|summary| summary.meanings.clone())
                    .unwrap_or_default(),
            })
            .collect();
        lock(&self.listed_words).insert(language_code, listed);
        Ok(terms
            .into_iter()
            .map(|term| {
                let queued = waiting.contains(&term.id);
                let summary = summaries.get(&term.id).cloned().unwrap_or_default();
                SavedTerm {
                    waiting_for_anki: queued,
                    in_anki: in_anki.contains(&term.id),
                    card_count: u32::try_from(summary.count).unwrap_or(u32::MAX),
                    card_meanings: summary.meanings,
                    ..SavedTerm::from(term)
                }
            })
            .collect())
    }

    /// Imports the book at `path`, which Kotlin has already copied into app
    /// storage, in the given language.
    ///
    /// # Errors
    /// Returns `NotFound`, `UnsupportedFile` or `InvalidBook` for the file,
    /// `Missing` for an unknown language, and `Storage` if the cover cannot be saved.
    pub fn import_book(
        &self,
        path: String,
        language_code: String,
    ) -> Result<BookSummary, AllreadsError> {
        // The slow part (parsing) happens before the database lock is taken.
        let prepared = library::prepare_import(Path::new(&path))?;
        let db = self.db()?;
        let id = library::store_import(&db, &self.covers_dir(), &prepared, &language_code)?;
        let row = db.book(id)?.ok_or_else(|| AllreadsError::Missing {
            what: format!("book {id}"),
        })?;
        let summary = Self::summary(&db, row)?;
        drop(db);
        self.remember_open_book(id, Arc::new(prepared.book))?;
        Ok(summary)
    }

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

    /// A free path in the books folder for a file the user picked, named after
    /// it (`name`, e.g. "Notes.txt", without its extension), so a TXT book's
    /// title is its file name. Kotlin copies the picked file there.
    pub fn new_book_path(&self, name: Option<String>, extension: String) -> String {
        let title = name
            .as_deref()
            .map_or("", |n| n.rsplit_once('.').map_or(n, |(stem, _)| stem));
        let dir = self.books_dir();
        let _ = fs::create_dir_all(&dir);
        library::book_file_path(&dir, title, &extension)
            .display()
            .to_string()
    }

    /// Writes pasted or shared text as a TXT book, ready to import. Without a
    /// title, its first words become one.
    ///
    /// # Errors
    /// Returns `InvalidInput` for empty text, and `Storage` if it cannot be written.
    pub fn prepare_text(
        &self,
        title: Option<String>,
        text: String,
    ) -> Result<PreparedText, AllreadsError> {
        let paragraphs = allreads_core::txt::split_paragraphs(&text);
        if paragraphs.is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "there is no text to import".into(),
            });
        }
        let title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| library::title_from_text(&text));
        self.write_text(title, None, &paragraphs)
    }

    /// Picks the article out of a web page and writes it as a TXT book, titled
    /// with its headline, ready to import. `page` is the page as fetched; its
    /// character set comes from `content_type` (the HTTP header) or the page.
    ///
    /// # Errors
    /// Returns `InvalidInput` if the page has no readable text, and `Storage`
    /// if it cannot be written.
    pub fn prepare_article(
        &self,
        page: Vec<u8>,
        content_type: Option<String>,
    ) -> Result<PreparedText, AllreadsError> {
        let html = allreads_core::article::decode_html(&page, content_type.as_deref());
        let article = allreads_core::article::extract(&html);
        if article.paragraphs.is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "no readable text was found on that page".into(),
            });
        }
        self.write_text(article.title, article.language, &article.paragraphs)
    }

    /// How hard a book is: its words against the saved ones. The first call
    /// for a book reads every chapter (slow for a long book); the counts are
    /// stored, so later calls are one query.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and a book or database error if
    /// a chapter cannot be read.
    pub fn book_difficulty(&self, book_id: i64) -> Result<BookDifficulty, AllreadsError> {
        self.ensure_book_counted(book_id)?;
        Ok(self.db()?.book_difficulty(book_id)?.into())
    }

    /// Counts a book's words if they are not counted yet, or were counted with
    /// other rules or another dictionary. Returns `true` if it counted now (the
    /// reader then reloads its marks for names). The first count of a long
    /// book reads every chapter.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and a book or dictionary error if
    /// a chapter or a lookup fails (nothing is stored then).
    pub fn ensure_book_counted(&self, book_id: i64) -> Result<bool, AllreadsError> {
        let row = self.book_row(book_id)?;
        let stamp = self.count_stamp(&row.language_code)?;
        if self.db()?.book_count_stamp(book_id)?.as_deref() == Some(stamp.as_str()) {
            return Ok(false);
        }
        let rules = self.rules(&row.language_code)?;
        let book = self.opened_book(book_id)?;
        let chapters = self.db()?.chapter_titles(book_id)?.len();
        let has_dictionary = !stamp.ends_with('/');
        // One lookup per word; the dictionary is locked only for each lookup.
        let lookup = |key: &str| {
            self.with_dictionary(&row.language_code, |d| d.word_kinds(key))
                .map(Option::unwrap_or_default)
                .map_err(|e| DictionaryError::Invalid(e.to_string()))
        };
        let words = word_tally::count_book(
            &book,
            chapters,
            &rules,
            &row.language_code,
            has_dictionary.then_some(&lookup as &dyn Fn(&str) -> _),
        )?;
        // Stored with the stamp from before counting: if the dictionary
        // changed meanwhile, the next call sees a new stamp and counts again.
        self.db()?.store_book_words(book_id, &stamp, &words)?;
        Ok(true)
    }

    /// The languages for the Words tab: those of the books and of the saved
    /// words, the most recently read first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn word_language_codes(&self) -> Result<Vec<String>, AllreadsError> {
        Ok(self.db()?.word_languages()?)
    }

    /// The difficulty of every book counted with today's rules, in one query,
    /// so the library can show them at once; books missing from it still need
    /// [`App::book_difficulty`].
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn counted_difficulties(&self) -> Result<Vec<BookDifficultyOf>, AllreadsError> {
        let counted = self.db()?.counted_difficulties()?;
        // Today's stamp per language, worked out once per language.
        let mut stamps: HashMap<String, String> = HashMap::new();
        let mut current = Vec::new();
        for book in counted {
            if !stamps.contains_key(&book.language_code) {
                let stamp = self.count_stamp(&book.language_code)?;
                stamps.insert(book.language_code.clone(), stamp);
            }
            if stamps[&book.language_code] == book.stamp {
                current.push(BookDifficultyOf {
                    book_id: book.book_id,
                    difficulty: book.difficulty.into(),
                });
            }
        }
        Ok(current)
    }

    /// Changes only a saved word's status, e.g. a double tap raising its level;
    /// its translation, notes and card stay. Returns the old status for undo,
    /// or `None` if the word is not saved.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `InvalidInput` for a
    /// learning level outside 1 to 5.
    pub fn set_term_status(
        &self,
        language_code: String,
        text: String,
        status: WordStatus,
    ) -> Result<Option<WordStatus>, AllreadsError> {
        let status = status
            .to_status()?
            .ok_or_else(|| AllreadsError::InvalidInput {
                reason: "use forget_term to un-save a word".into(),
            })?;
        Ok(self
            .db()?
            .set_term_status(&language_code, &text, status)?
            .map(WordStatus::from))
    }

    /// A language's saved-word counts for each of the last 90 days, with the
    /// known words gained this week, for the progress chart.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn word_progress(&self, language_code: String) -> Result<WordProgress, AllreadsError> {
        Ok(self.db()?.word_progress(&language_code, 90)?.into())
    }

    /// Every book in the library: recently read first, then unread books, newest first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn library(&self) -> Result<Vec<BookSummary>, AllreadsError> {
        let db = self.db()?;
        db.books()?
            .into_iter()
            .map(|row| Self::summary(&db, row))
            .collect()
    }

    /// One book, or `None` if it is not in the library.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn book(&self, book_id: i64) -> Result<Option<BookSummary>, AllreadsError> {
        let db = self.db()?;
        db.book(book_id)?
            .map(|row| Self::summary(&db, row))
            .transpose()
    }

    /// The book's chapter titles in reading order. `None` means the chapter has
    /// no heading; show "Chapter N" instead.
    ///
    /// # Errors
    /// Returns `Missing` if the book does not exist.
    pub fn chapter_titles(&self, book_id: i64) -> Result<Vec<Option<String>>, AllreadsError> {
        let db = self.db()?;
        if db.book(book_id)?.is_none() {
            return Err(AllreadsError::Missing {
                what: format!("book {book_id}"),
            });
        }
        Ok(db.chapter_titles(book_id)?)
    }

    /// One chapter as blocks of tokens, each word with its term key and status.
    /// The parse is cached; statuses are always read fresh, so call this again
    /// after saving a word to recolour the chapter.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book or language, `NotFound` if the book
    /// file is gone, and `ChapterOutOfRange` for a bad index.
    pub fn open_chapter(&self, book_id: i64, index: u32) -> Result<Chapter, AllreadsError> {
        let row = self.book_row(book_id)?;
        let parsed = self.parsed_chapter(&row, index)?;
        let statuses = self.db()?.term_statuses(&row.language_code)?;
        // Levels that forms take from their word ("lisait" from "lire"), if switched on.
        let followed = if self.db()?.forms_follow_word()? {
            self.db()?.followed_statuses(&row.language_code)?
        } else {
            HashMap::new()
        };
        // From the book's counted words (empty until its difficulty was asked for).
        // Only from a count that is still current: after a dictionary change,
        // names and forms wait for the new count (the reader asks for one).
        let stamp = self.count_stamp(&row.language_code)?;
        let (names, lemmas) = {
            let db = self.db()?;
            if db.book_count_stamp(book_id)?.as_deref() == Some(stamp.as_str()) {
                (db.book_names(book_id)?, db.book_lemmas(book_id)?)
            } else {
                Default::default()
            }
        };
        let status_of = |key: &str| {
            statuses
                .get(key)
                .map_or(WordStatus::New, |status| (*status).into())
        };
        // A word with no level of its own takes its dictionary form's: the
        // dictionary form, and the level.
        let follows = |key: &str| -> Option<(String, WordStatus)> {
            if statuses.contains_key(key) {
                return None;
            }
            let lemma = lemmas.get(key)?;
            let status = followed.get(lemma)?;
            Some((lemma.clone(), (*status).into()))
        };
        let mut next_phrase_id = 0;
        let rules = self.rules(&row.language_code)?;
        // A saved separable verb ("anfangen") marks both its parts in "fängt … an".
        let lemmas_of = |key: &str| -> Vec<String> {
            let mut found: Vec<String> = lemmas.get(key).cloned().into_iter().collect();
            found.push(key.to_string());
            found
        };
        let saved = |key: &str| statuses.contains_key(key);
        let blocks: Vec<ChapterBlock> = parsed
            .blocks
            .into_iter()
            .map(|block| {
                // Saved phrases in this block, by token range.
                let slots: Vec<WordSlot> = block
                    .tokens
                    .iter()
                    .map(|t| WordSlot {
                        key: t.key.as_deref(),
                        sentence: t.sentence,
                    })
                    .collect();
                let spans = find_phrases(&slots, &|key| statuses.contains_key(key));
                let mut marks: Vec<Option<PhraseMark>> = vec![None; block.tokens.len()];
                for span in spans {
                    let mark = PhraseMark {
                        id: next_phrase_id,
                        status: status_of(&span.key),
                        term_key: span.key,
                    };
                    next_phrase_id += 1;
                    for slot in &mut marks[span.first..=span.last] {
                        *slot = Some(mark.clone());
                    }
                }
                let mut start = 0;
                while start < block.tokens.len() {
                    let sentence = block.tokens[start].sentence;
                    let end = block.tokens[start..]
                        .iter()
                        .position(|t| t.sentence != sentence)
                        .map_or(block.tokens.len(), |n| start + n);
                    let sentence_slots: Vec<Slot> = block.tokens[start..end]
                        .iter()
                        .map(|t| Slot {
                            key: t.key.as_deref(),
                            text: &t.text,
                        })
                        .collect();
                    for split in find_split_verbs(&sentence_slots, &rules, &lemmas_of, &saved) {
                        let (verb, particle) = (start + split.verb, start + split.particle);
                        if marks[verb].is_some() || marks[particle].is_some() {
                            continue;
                        }
                        let mark = PhraseMark {
                            id: next_phrase_id,
                            status: status_of(&split.key),
                            term_key: split.key,
                        };
                        next_phrase_id += 1;
                        marks[verb] = Some(mark.clone());
                        marks[particle] = Some(mark);
                    }
                    start = end;
                }
                ChapterBlock {
                    heading_level: block.heading_level,
                    tokens: block
                        .tokens
                        .into_iter()
                        .zip(marks)
                        .map(|(token, phrase)| {
                            let followed = token.key.as_deref().and_then(follows);
                            Token {
                                status: token.key.as_deref().map(|key| {
                                    followed
                                        .as_ref()
                                        .map_or_else(|| status_of(key), |(_, status)| *status)
                                }),
                                follows: followed.map(|(lemma, _)| lemma),
                                name: token.key.as_ref().is_some_and(|k| names.contains(k)),
                                form_of_saved: token
                                    .key
                                    .as_ref()
                                    .and_then(|k| lemmas.get(k))
                                    .is_some_and(|lemma| statuses.contains_key(lemma)),
                                text: token.text,
                                term_key: token.key,
                                sentence: token.sentence,
                                italic: token.italic,
                                bold: token.bold,
                                phrase,
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        // The chapter's numbers, as the reader shows them.
        let mut words = 0_u64;
        let mut new_words = 0_u64;
        let mut word_statuses = HashMap::new();
        for token in blocks.iter().flat_map(|b| &b.tokens) {
            let (Some(key), Some(status)) = (&token.term_key, token.status) else {
                continue;
            };
            // A name counts only once saved on purpose.
            if token.name && status == WordStatus::New {
                continue;
            }
            words += 1;
            if status == WordStatus::New && token.phrase.is_none() && !token.form_of_saved {
                new_words += 1;
            }
            if !token.name && token.follows.is_none() {
                word_statuses.insert(key.clone(), status);
            }
        }
        let difficulty = allreads_core::db::progress::Difficulty {
            words,
            new_words,
            ..Default::default()
        };
        Ok(Chapter {
            book_id,
            index,
            blocks,
            difficulty: difficulty.into(),
            word_statuses,
        })
    }

    /// Phrases the offline dictionary knows around a tapped word: `words` are
    /// the sentence's words in order, `index` the tapped one. Empty when no
    /// dictionary is installed for the language.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn phrase_suggestions(
        &self,
        language_code: String,
        words: Vec<String>,
        index: u32,
    ) -> Result<Vec<PhraseSuggestion>, AllreadsError> {
        let language =
            self.db()?
                .language(&language_code)?
                .ok_or_else(|| AllreadsError::Missing {
                    what: format!("language {language_code}"),
                })?;
        let rules = LanguageRules::new(&language)
            .map_err(|reason| AllreadsError::InvalidInput { reason })?;
        let keys: Vec<String> = words.iter().map(|w| rules.key(w)).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let hits = self.with_dictionary(&language_code, |dictionary| {
            dictionary.phrases_around(&keys, index)
        })?;
        Ok(hits
            .unwrap_or_default()
            .into_iter()
            .map(|hit| PhraseSuggestion {
                first_word: saturate_u32(hit.first),
                last_word: saturate_u32(hit.last),
                text: hit.word,
                term_key: hit.key,
                gloss: hit.gloss,
            })
            .collect())
    }

    /// A separable verb that the token `index` of a sentence is part of
    /// ("fängt" or "an" in "Er fängt morgen an" → "anfangen"), from the
    /// offline dictionary. `keys` holds each token's term key (`None` for
    /// spaces and punctuation) and `texts` its text, so clauses can be told
    /// apart. `first_word` and `last_word` are the verb's and the particle's
    /// token indexes.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn split_verb_suggestion(
        &self,
        language_code: String,
        keys: Vec<Option<String>>,
        texts: Vec<String>,
        index: u32,
    ) -> Result<Option<PhraseSuggestion>, AllreadsError> {
        let rules = self.rules(&language_code)?;
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let slots: Vec<Slot> = keys
            .iter()
            .zip(&texts)
            .map(|(key, text)| Slot {
                key: key.as_deref(),
                text,
            })
            .collect();
        let found = self.with_dictionary(&language_code, |dictionary| {
            let lemmas_of = |key: &str| -> Vec<String> {
                let mut lemmas = dictionary
                    .word_kinds(key)
                    .map(|kinds| kinds.lemmas)
                    .unwrap_or_default();
                lemmas.push(key.to_string());
                lemmas
            };
            let is_verb = |key: &str| {
                dictionary
                    .word_kinds(key)
                    .is_ok_and(|kinds| kinds.parts_of_speech.iter().any(|p| p == "verb"))
            };
            let Some(split) = find_split_verbs(&slots, &rules, &lemmas_of, &is_verb)
                .into_iter()
                .find(|v| v.verb == index || v.particle == index)
            else {
                return Ok(None);
            };
            let lookup = dictionary.lookup(&split.key)?;
            let entry = lookup.entries.iter().find(|e| e.pos == "verb");
            Ok(Some(PhraseSuggestion {
                first_word: saturate_u32(split.verb),
                last_word: saturate_u32(split.particle),
                text: entry.map_or_else(|| split.key.clone(), |e| e.word.clone()),
                term_key: split.key.clone(),
                gloss: entry
                    .and_then(|e| e.senses.first())
                    .cloned()
                    .unwrap_or_default(),
            }))
        })?;
        Ok(found.flatten())
    }

    /// Saves a word (or phrase) with its status and translation. Saving a word
    /// that is already saved updates it. Call `open_chapter` again afterwards to
    /// recolour every occurrence.
    ///
    /// # Errors
    /// Returns `InvalidInput` for an empty word, the `New` status or a bad level,
    /// and `Missing` for an unknown language.
    pub fn save_term(&self, input: TermInput) -> Result<SavedTerm, AllreadsError> {
        let status = input
            .status
            .to_status()?
            .ok_or_else(|| AllreadsError::InvalidInput {
                reason: "a saved word cannot be New; use forget_term".into(),
            })?;
        // "Coq" at a sentence start is saved as "coq" when the dictionary knows
        // the common word; names and words it does not know stay as written.
        let text = {
            let key = self
                .db()?
                .term_key(&input.language_code, input.text.trim())?;
            let kinds = match key {
                Some(key) => self.with_dictionary(&input.language_code, |d| d.word_kinds(&key))?,
                None => None,
            };
            // "das Lesen" inside a German sentence keeps its capital.
            let sentence = input
                .first_card
                .as_ref()
                .map(|card| card.sentence.trim())
                .filter(|sentence| !sentence.is_empty());
            common_form_in(
                input.text.trim(),
                kinds.as_ref(),
                &input.language_code,
                sentence,
            )
        };
        let db = self.db()?;
        let first_card = input.first_card.map(CardFields::from);
        // A card made for notes alone has the word's meaning, and the sentence if one was given.
        let notes_card = first_card.clone().unwrap_or_else(|| CardFields {
            meaning: input.translation.clone(),
            ..CardFields::default()
        });
        let id = db.save_term(&NewTerm {
            first_card,
            language_code: input.language_code,
            text,
            lemma: input.lemma,
            status,
            translation: input.translation,
            parent_id: None,
        })?;
        if let Some(notes) = input.notes {
            db.set_sentence_notes(id, &notes_card.sentence, &notes, &notes_card)?;
        }
        let term = db.term(id)?.ok_or_else(|| AllreadsError::Missing {
            what: format!("term {id}"),
        })?;
        Ok(term.into())
    }

    /// The cards of a saved word, oldest first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn cards_for_term(&self, term_id: i64) -> Result<Vec<SavedCard>, AllreadsError> {
        self.cards_with_marks(term_id, "")
    }

    /// Adds a card to a saved word and queues it for `AnkiDroid`. Returns the
    /// card's id.
    ///
    /// # Errors
    /// Returns `Missing` if the word does not exist.
    pub fn add_card(&self, term_id: i64, card: CardInput) -> Result<i64, AllreadsError> {
        Ok(self.db()?.add_card(term_id, &CardFields::from(card))?)
    }

    /// Replaces a card's fields. An edited card is sent to `AnkiDroid` again.
    ///
    /// # Errors
    /// Returns `Missing` if the card does not exist.
    pub fn update_card(&self, card_id: i64, card: CardInput) -> Result<(), AllreadsError> {
        Ok(self.db()?.update_card(card_id, &CardFields::from(card))?)
    }

    /// Deletes a card. A card already sent to `AnkiDroid` has its note suspended.
    ///
    /// # Errors
    /// Returns `Missing` if the card does not exist.
    pub fn delete_card(&self, card_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.delete_card(card_id)?)
    }

    /// The saved term for a word, for the word sheet, or `None` if it is new.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn find_term(
        &self,
        language_code: String,
        text: String,
    ) -> Result<Option<SavedTerm>, AllreadsError> {
        Ok(self
            .db()?
            .find_term(&language_code, &text)?
            .map(SavedTerm::from))
    }

    /// Un-saves a word, so it shows as new again. Returns `false` if it was not
    /// saved. A card Allreads made for it is suspended in `AnkiDroid` after the
    /// Undo window (see `pending_anki_suspends`).
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn forget_term(&self, language_code: String, text: String) -> Result<bool, AllreadsError> {
        let db = self.db()?;
        let Some(term) = db.find_term(&language_code, &text)? else {
            return Ok(false);
        };
        db.delete_term(term.id)?;
        Ok(true)
    }

    /// Undoes [`App::forget_term`] within a day: the word comes back with its
    /// level, meaning, sentence, import badge and `AnkiDroid` card. Returns
    /// `false` when there is nothing to bring back or the word was saved again.
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn undo_forget(&self, language_code: String, text: String) -> Result<bool, AllreadsError> {
        Ok(self
            .db()?
            .restore_forgotten_term(&language_code, &text)?
            .is_some())
    }

    /// Marks every new word in a chapter, from block `from_block` to the end,
    /// as well known (PRD F8). Saved words keep their status. Returns how many
    /// words were added and their term ids, for [`App::undo_mark_known`].
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and `ChapterOutOfRange` for a bad index.
    pub fn mark_rest_known(
        &self,
        book_id: i64,
        chapter_index: u32,
        from_block: u32,
    ) -> Result<MarkedKnown, AllreadsError> {
        let row = self.book_row(book_id)?;
        let parsed = self.parsed_chapter(&row, chapter_index)?;
        let words: Vec<(String, String)> = parsed
            .blocks
            .iter()
            .skip(from_block as usize)
            .flat_map(|block| &block.tokens)
            .filter_map(|token| Some((token.key.clone()?, token.text.clone())))
            .collect();
        let term_ids = self.db()?.mark_known(&row.language_code, &words)?;
        // Meanings from the offline dictionary, so the words are not bare in
        // Words (DeepL would cost quota for every word). Read the keys first,
        // so the database and the dictionary are never locked together.
        let keys: Vec<(i64, String)> = {
            let db = self.db()?;
            term_ids
                .iter()
                .filter_map(|id| db.term(*id).ok().flatten().map(|t| (*id, t.text)))
                .collect()
        };
        let meanings = self
            .with_dictionary(&row.language_code, |dictionary| {
                let mut meanings = Vec::new();
                for (id, key) in &keys {
                    let lookup = dictionary.lookup(key)?;
                    // The word's own first meaning, else its dictionary form's ("lisait": "lire").
                    let own = lookup
                        .entries
                        .iter()
                        .find_map(|e| e.senses.first().cloned());
                    let meaning = match (own, &lookup.dictionary_form) {
                        (Some(meaning), _) => Some(meaning),
                        (None, Some(form)) => dictionary
                            .lookup(form)?
                            .entries
                            .iter()
                            .find_map(|e| e.senses.first().cloned()),
                        (None, None) => None,
                    };
                    if let Some(meaning) = meaning {
                        meanings.push((*id, meaning));
                    }
                }
                Ok(meanings)
            })?
            .unwrap_or_default();
        self.db()?.fill_empty_translations(&meanings)?;
        Ok(MarkedKnown { term_ids })
    }

    /// Undoes [`App::mark_rest_known`], keeping any word whose status was
    /// changed since. Returns how many words went back to new.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn undo_mark_known(&self, term_ids: Vec<i64>) -> Result<u32, AllreadsError> {
        Ok(saturate_u32(self.db()?.undo_mark_known(&term_ids)?))
    }

    /// Translates a word or sentence with DeepL. Repeats come from the cache.
    /// For a tapped word, pass its sentence as `context`: DeepL uses it to pick
    /// the right sense ("lit" as "reads" or "bed") and does not bill it.
    /// `deepl_api_key` comes from the Android Keystore for each call; it is
    /// never stored or logged.
    ///
    /// # Errors
    /// Returns `InvalidInput` for empty text or key, `TranslationUnavailable`
    /// when offline, `TranslationKeyRejected`, `TranslationQuotaExceeded`,
    /// `TranslationRateLimited`, or `TranslationFailed`.
    pub fn translate(
        &self,
        text: String,
        context: Option<String>,
        source_lang: String,
        target_lang: String,
        deepl_api_key: String,
    ) -> Result<Translation, AllreadsError> {
        if deepl_api_key.trim().is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "a DeepL API key is needed".into(),
            });
        }
        let deepl = DeepL::new(&deepl_api_key);
        self.translate_with(
            &deepl,
            &text,
            context.as_deref(),
            &source_lang,
            &target_lang,
        )
    }

    /// Saves where the reader stopped in a book.
    ///
    /// # Errors
    /// Returns `Missing` if the book does not exist.
    pub fn save_position(
        &self,
        book_id: i64,
        chapter_index: u32,
        paragraph_index: u32,
    ) -> Result<(), AllreadsError> {
        Ok(self
            .db()?
            .save_position(book_id, chapter_index, paragraph_index)?)
    }

    /// The Anki note type for a language. Kotlin creates it in `AnkiDroid`
    /// once and stores its id with `set_anki_model_id`.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language.
    pub fn anki_note_type(
        &self,
        language_code: String,
        include_word_card: bool,
        version: u8,
    ) -> Result<AnkiNoteType, AllreadsError> {
        let language =
            self.db()?
                .language(&language_code)?
                .ok_or_else(|| AllreadsError::Missing {
                    what: format!("language {language_code}"),
                })?;
        Ok(allreads_core::anki::note_type_version(&language, include_word_card, version).into())
    }

    /// Every note waiting to go to `AnkiDroid`, oldest first.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_notes(&self) -> Result<Vec<AnkiNote>, AllreadsError> {
        // A card met as a form ("lisait" of "lire") describes the form: its
        // grammar from the offline dictionary, with the base form behind a tap.
        let describe = |form: &allreads_core::anki::FormOnCard| -> Option<String> {
            let base = form.base.trim().to_lowercase();
            let readings = self
                .with_dictionary(&form.language_code, |dict| dict.lookup(&form.form_key))
                .ok()
                .flatten()
                .and_then(|lookup| {
                    lookup
                        .forms
                        .into_iter()
                        .find(|f| f.lemma.trim().to_lowercase() == base)
                        .map(|f| allreads_core::dictionary::describe_readings(&f.tags))
                })
                .unwrap_or_default();
            Some(allreads_core::anki::form_field(&readings, &form.base))
        };
        // A noun shows its article and plural ("das Haus · die Häuser"), if switched on.
        let articles = self.db()?.preferences()?.anki_noun_articles;
        // Rules read before the queue, which holds the database lock while it runs.
        let rules: HashMap<String, LanguageRules> = self
            .db()?
            .languages()?
            .iter()
            .filter_map(|l| Some((l.code.clone(), LanguageRules::new(l).ok()?)))
            .collect();
        let noun = |word: &str, language_code: &str| -> Option<(String, String)> {
            if !articles {
                return None;
            }
            let key = rules.get(language_code)?.key(word);
            self.with_dictionary(language_code, |dict| dict.noun(word, &key))
                .ok()
                .flatten()
                .flatten()
        };
        // A word's dictionary forms, so a split verb's parts are bold ("kam … zurück").
        let lemmas = |key: &str, language_code: &str| -> Vec<String> {
            self.with_dictionary(language_code, |dict| dict.word_kinds(key))
                .ok()
                .flatten()
                .map(|kinds| kinds.lemmas)
                .unwrap_or_default()
        };
        Ok(allreads_core::anki::pending_notes_with_dictionary(
            &*self.db()?,
            &describe,
            &noun,
            &lemmas,
        )?
        .into_iter()
        .map(AnkiNote::from)
        .collect())
    }

    /// Records that a note reached `AnkiDroid`, so it leaves the queue and
    /// later edits update the same note. Pass the note's `queue_id`: a word
    /// edited during the push stays queued.
    ///
    /// # Errors
    /// Returns `Missing` if the term no longer exists.
    pub fn record_anki_push(
        &self,
        card_id: i64,
        queue_id: i64,
        note_id: i64,
        deck_id: i64,
        version: u8,
    ) -> Result<(), AllreadsError> {
        Ok(self
            .db()?
            .record_anki_push(card_id, queue_id, note_id, deck_id, version)?)
    }

    /// Saves the `[sound:…]` text `AnkiDroid` gave for a card's recording; the
    /// card is never recorded again.
    ///
    /// # Errors
    /// Returns `Missing` if the card no longer exists.
    pub fn set_card_audio(&self, card_id: i64, audio: String) -> Result<(), AllreadsError> {
        Ok(self.db()?.set_card_audio(card_id, &audio)?)
    }

    /// Queued cards still waiting for their recording.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn cards_waiting_for_audio(&self) -> Result<u32, AllreadsError> {
        Ok(self.db()?.cards_waiting_for_audio()?)
    }

    /// Lets the cards waiting for a recording go without one.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn send_waiting_without_audio(&self) -> Result<(), AllreadsError> {
        Ok(self.db()?.send_waiting_without_audio()?)
    }

    /// How many notes Allreads has in `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_note_count(&self) -> Result<u32, AllreadsError> {
        Ok(self.db()?.anki_note_count()?)
    }

    /// Forgets every note Allreads sent to `AnkiDroid` and queues their cards
    /// again as new notes with audio. Returns the note ids to delete in `AnkiDroid`.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn recreate_anki_notes(&self) -> Result<Vec<i64>, AllreadsError> {
        Ok(self.db()?.recreate_anki_notes()?)
    }

    /// Note ids of forgotten words whose cards should now be suspended in
    /// `AnkiDroid`: forgotten at least `min_age_seconds` ago, after the Undo window.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_suspends(&self, min_age_seconds: u32) -> Result<Vec<i64>, AllreadsError> {
        Ok(self.db()?.pending_anki_suspends(min_age_seconds)?)
    }

    /// The cards of `note_id` were suspended (or the note is gone): done.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn record_anki_suspended(&self, note_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.record_anki_suspended(note_id)?)
    }

    /// How many words are waiting to go to `AnkiDroid`, for Settings.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn pending_anki_count(&self) -> Result<u32, AllreadsError> {
        Ok(saturate_u32(self.db()?.anki_queue()?.len()))
    }

    /// Records a failed push of a card; the card stays queued for the next try.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn record_anki_failure(&self, card_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.record_anki_attempt(card_id)?)
    }

    /// The `AnkiDroid` deck chosen in Settings, if any.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_deck_id(&self) -> Result<Option<i64>, AllreadsError> {
        self.setting_id(ANKI_DECK)
    }

    /// Stores the `AnkiDroid` deck chosen in Settings.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_anki_deck_id(&self, deck_id: i64) -> Result<(), AllreadsError> {
        Ok(self.db()?.set_setting(ANKI_DECK, &deck_id.to_string())?)
    }

    /// The `AnkiDroid` note type id made for a language, if any.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be read.
    pub fn anki_model_id(&self, language_code: String) -> Result<Option<i64>, AllreadsError> {
        self.setting_id(&model_key(&language_code))
    }

    /// Stores the `AnkiDroid` note type id made for a language.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_anki_model_id(
        &self,
        language_code: String,
        model_id: i64,
    ) -> Result<(), AllreadsError> {
        Ok(self
            .db()?
            .set_setting(&model_key(&language_code), &model_id.to_string())?)
    }

    /// The installed offline dictionaries, for Settings.
    ///
    /// # Errors
    /// Returns `Storage` if the dictionaries folder cannot be read.
    pub fn installed_dictionaries(&self) -> Result<Vec<InstalledDictionary>, AllreadsError> {
        Ok(dictionary::installed(&self.dictionaries_dir())?
            .into_iter()
            .map(InstalledDictionary::from)
            .collect())
    }

    /// Installs a downloaded dictionary (the `.gz` at `download_path`) after
    /// checking it against the manifest's `sha256`. Kotlin deletes the
    /// download afterwards, whatever the result.
    ///
    /// # Errors
    /// Returns `DictionaryDamaged` for a corrupt download, `DictionaryInvalid`
    /// for a file that is not a usable dictionary for `pair`, and `Storage` if
    /// it cannot be written.
    pub fn install_dictionary(
        &self,
        download_path: String,
        sha256: String,
        pair: String,
    ) -> Result<InstalledDictionary, AllreadsError> {
        // Close an open copy first, so the new file is opened on next lookup.
        lock(&self.dictionaries).remove(&pair);
        let info = dictionary::install(
            Path::new(&download_path),
            &sha256,
            &pair,
            &self.dictionaries_dir(),
        )?;
        Ok(info.into())
    }

    /// Deletes an installed dictionary. Returns `false` if it was not installed.
    ///
    /// # Errors
    /// Returns `DictionaryInvalid` for a bad pair name, `Storage` if deleting fails.
    pub fn remove_dictionary(&self, pair: String) -> Result<bool, AllreadsError> {
        lock(&self.dictionaries).remove(&pair);
        Ok(dictionary::remove(&self.dictionaries_dir(), &pair)?)
    }

    /// Looks a word up in the language's `-en` dictionary. `None` if no
    /// dictionary is installed for it; an empty lookup if the word is not in it.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn lookup_word(
        &self,
        language_code: String,
        text: String,
    ) -> Result<Option<DictionaryLookup>, AllreadsError> {
        let key = self
            .db()?
            .term_key(&language_code, text.trim())?
            .ok_or_else(|| AllreadsError::Missing {
                what: format!("language {language_code}"),
            })?;
        // Old books spell some words the old way ("daß"): tried when nothing is found.
        let modern = self.rules(&language_code)?.modern_spellings(&key);
        let splits_compounds = allreads_core::text::capitalises_nouns(&language_code);
        let found = self.with_dictionary(&language_code, |dictionary| {
            let lookup = dictionary.lookup_or_modern(&key, &modern)?;
            // A compound the dictionary lacks ("Bahnhofsuhr") shows its parts.
            let mut compound = Vec::new();
            if lookup.is_empty() && splits_compounds {
                let known = |part: &str| {
                    dictionary
                        .word_kinds(part)
                        .is_ok_and(|kinds| kinds.is_common())
                };
                for part in split_compound(&key, &known).unwrap_or_default() {
                    let found = dictionary.lookup(&part)?;
                    let word = found
                        .entries
                        .iter()
                        .find(|e| e.pos != "name")
                        .map(|e| e.word.clone())
                        .or_else(|| found.dictionary_form.clone())
                        .unwrap_or_else(|| part.clone());
                    let meaning = found
                        .entries
                        .iter()
                        .find(|e| e.pos != "name")
                        .and_then(|e| e.senses.first().cloned())
                        .or_else(|| found.forms.first().and_then(|f| f.meaning.clone()))
                        .unwrap_or_default();
                    compound.push(CompoundPart { word, meaning });
                }
            }
            Ok((lookup, compound))
        })?;
        let Some((lookup, compound)) = found else {
            return Ok(None);
        };
        let definitions = self.definitions_for(&language_code, &key, &lookup);
        let common = common_form(text.trim(), Some(&lookup.kinds()), &language_code);
        let mut result = DictionaryLookup::new(lookup, common, &language_code, compound);
        result.definitions = definitions;
        Ok(Some(result))
    }

    /// Saved words whose stored dictionary form differs from the offline
    /// dictionary's ("il" saved with "ils"), with the dictionary's form, for
    /// Words → "Check forms". Empty without a dictionary.
    ///
    /// # Errors
    /// Returns `Database` or `DictionaryInvalid` if a file cannot be read.
    pub fn dictionary_form_checks(
        &self,
        language_code: String,
    ) -> Result<Vec<FormCheck>, AllreadsError> {
        // Exactly the words the check looks at (no vocabulary-check marks, no
        // phrases), read before the dictionary is opened, so the two locks
        // are never held together.
        let keys: Vec<String> = self
            .db()?
            .terms_with_dictionary_form(&language_code)?
            .into_iter()
            .map(|(key, _, _)| key)
            .collect();
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let verdicts = self.with_dictionary(&language_code, |dictionary| {
            let mut verdicts = HashMap::new();
            for key in &keys {
                verdicts.insert(key.clone(), dictionary.form_verdict(key)?);
            }
            Ok(verdicts)
        })?;
        let Some(verdicts) = verdicts else {
            return Ok(Vec::new());
        };
        // A word saved since the keys were read was not looked up: left alone.
        let checks = self
            .db()?
            .dictionary_form_checks(&language_code, &|key| verdicts.get(key).cloned().flatten())?;
        Ok(checks
            .into_iter()
            .map(|c| FormCheck {
                term_key: c.key,
                display_text: c.display_text,
                stored: c.stored,
                suggested: c.suggested,
            })
            .collect())
    }

    /// Sets (or with `None` clears) a saved word's dictionary form. Returns
    /// false if the word is not saved.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_dictionary_form(
        &self,
        language_code: String,
        term_key: String,
        form: Option<String>,
    ) -> Result<bool, AllreadsError> {
        Ok(self
            .db()?
            .set_dictionary_form(&language_code, &term_key, form.as_deref())?)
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

    /// Deletes a book, its cover, and its file if the file is in app storage.
    ///
    /// # Errors
    /// Returns `Missing` if the book does not exist.
    pub fn delete_book(&self, book_id: i64) -> Result<(), AllreadsError> {
        let row = self.book_row(book_id)?;
        self.db()?.delete_book(book_id)?;
        lock(&self.open_books).retain(|(id, _)| *id != book_id);
        if let Some(cover) = &row.cover_path {
            self.remove_owned_file(Path::new(cover));
        }
        self.remove_owned_file(Path::new(&row.file_path));
        Ok(())
    }
}

const ANKI_DECK: &str = "anki.deck";

fn model_key(language_code: &str) -> String {
    format!("anki.model.{}", language_code.to_lowercase())
}

/// Reads the published `dictionaries.json`, keeping the dictionaries this
/// app version can use.
///
/// # Errors
/// Returns `DictionaryInvalid` if the text is not a manifest.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn parse_dictionary_manifest(json: String) -> Result<Vec<AvailableDictionary>, AllreadsError> {
    Ok(dictionary::parse_manifest(&json)?
        .into_iter()
        .map(AvailableDictionary::from)
        .collect())
}

/// Checks a DeepL key right after the user enters it. It first reads the
/// key's usage, which costs no quota. A scoped key may be allowed to translate
/// but not to read usage, so if DeepL refuses that, it translates "ok" (two
/// characters of quota) and the key counts as working if that succeeds.
///
/// # Errors
/// Returns `TranslationKeyRejected` if DeepL refuses both, `TranslationUnavailable`
/// when offline, and `InvalidInput` for an empty key.
// UniFFI exported functions must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn check_deepl_key(api_key: String) -> Result<DeepLKeyStatus, AllreadsError> {
    if api_key.trim().is_empty() {
        return Err(AllreadsError::InvalidInput {
            reason: "the DeepL API key is empty".into(),
        });
    }
    check_with(&DeepL::new(&api_key))
}

/// The key check against any DeepL endpoint, so tests can use a local server.
fn check_with(deepl: &DeepL) -> Result<DeepLKeyStatus, AllreadsError> {
    match deepl.usage() {
        Ok(usage) => Ok(DeepLKeyStatus {
            characters_used: Some(usage.character_count),
            character_limit: Some(usage.character_limit),
        }),
        Err(TranslateError::Unauthorized) => {
            deepl.translate(&TranslationRequest {
                text: "ok",
                context: None,
                source: "en",
                target: "de",
            })?;
            Ok(DeepLKeyStatus {
                characters_used: None,
                character_limit: None,
            })
        }
        Err(other) => Err(other.into()),
    }
}

/// Reads a book file's title, author, language and chapter count without
/// importing it, e.g. to suggest the language on the import screen.
///
/// # Errors
/// Returns `NotFound`, `UnsupportedFile` or `InvalidBook`.
// UniFFI exported functions must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn read_book_meta(path: String) -> Result<BookMeta, AllreadsError> {
    Ok(OpenedBook::open(Path::new(&path))?.meta().into())
}

/// The largest text export read for import: far beyond any word list, small
/// enough to read into memory on a phone.
const MAX_TEXT_IMPORT_BYTES: u64 = 50 * 1024 * 1024;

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
    use crate::records::CardProgress;
    use allreads_core::db::term::Status;
    use allreads_core::db::SCHEMA_VERSION;

    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../core/tests/fixtures")
            .join(name)
            .display()
            .to_string()
    }

    fn new_app(dir: &tempfile::TempDir) -> Arc<App> {
        App::new(dir.path().display().to_string()).expect("app opens")
    }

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

    /// Copies a fixture into the app's data folder, as Kotlin's file picker would.
    fn copy_in(dir: &tempfile::TempDir, name: &str) -> String {
        let books = dir.path().join("books");
        fs::create_dir_all(&books).unwrap();
        let target = books.join(name);
        fs::copy(fixture(name), &target).unwrap();
        target.display().to_string()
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
    fn imported_books_survive_restarting_the_app() {
        let dir = tempfile::tempdir().unwrap();
        {
            let app = new_app(&dir);
            let summary = app
                .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
                .unwrap();
            assert_eq!(summary.title, "Le Petit Test");
            assert_eq!(summary.chapter_count, 2);
            app.import_book(copy_in(&dir, "sample.txt"), "fr".into())
                .unwrap();
            app.save_position(summary.id, 1, 3).unwrap();
        }
        let app = new_app(&dir);
        let library = app.library().unwrap();
        let titles: Vec<&str> = library.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(titles, ["Le Petit Test", "sample"]);
        assert_eq!(
            (library[0].chapter_index, library[0].paragraph_index),
            (1, 3)
        );
        assert_eq!(library[1].chapter_count, 1);
    }

    #[test]
    fn chapters_are_read_by_book_id_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let id = new_app(&dir)
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let app = new_app(&dir);
        let chapter = app.open_chapter(id, 1).unwrap();
        let texts: Vec<String> = chapter
            .blocks
            .iter()
            .map(|b| b.tokens.iter().map(|t| t.text.as_str()).collect())
            .collect();
        assert_eq!(texts, ["Chapitre deux", "La suite commence ici."]);
        assert_eq!(
            app.chapter_titles(id).unwrap(),
            [
                Some("Chapitre un".to_string()),
                Some("Chapitre deux".to_string())
            ]
        );
        assert!(matches!(
            app.open_chapter(id, 9),
            Err(AllreadsError::ChapterOutOfRange { index: 9, count: 2 })
        ));
    }

    fn save_word(app: &App, text: &str, status: Status) {
        app.db()
            .unwrap()
            .save_term(&allreads_core::db::term::NewTerm {
                language_code: "fr".into(),
                text: text.into(),
                lemma: None,
                status,
                translation: String::new(),
                parent_id: None,
                first_card: None,
            })
            .unwrap();
    }

    fn word_statuses(chapter: &Chapter) -> Vec<(String, WordStatus)> {
        chapter
            .blocks
            .iter()
            .flat_map(|block| &block.tokens)
            .filter_map(|t| Some((t.text.clone(), t.status?)))
            .collect()
    }

    #[test]
    fn open_chapter_returns_blocks_of_tokens_with_statuses() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        save_word(&app, "Homme", Status::Learning(2));
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(chapter.blocks[0].heading_level, Some(1));
        assert_eq!(chapter.blocks[1].heading_level, None);
        let statuses = word_statuses(&chapter);
        assert!(statuses.contains(&("homme".into(), WordStatus::Learning { level: 2 })));
        assert!(statuses.contains(&("lisait".into(), WordStatus::New)));
        let italic: Vec<&str> = chapter.blocks[2]
            .tokens
            .iter()
            .filter(|t| t.italic)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(italic, ["livre"]);
    }

    #[test]
    fn non_words_have_no_key_or_status() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let chapter = app.open_chapter(id, 0).unwrap();
        for token in chapter.blocks.iter().flat_map(|b| &b.tokens) {
            assert_eq!(
                token.term_key.is_some(),
                token.status.is_some(),
                "{token:?}"
            );
            if token.term_key.is_none() {
                assert!(!token.text.chars().any(char::is_alphabetic), "{token:?}");
            }
        }
    }

    #[test]
    fn reopening_uses_the_cache_but_reads_statuses_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let first = app.open_chapter(id, 0).unwrap();
        assert!(app
            .db()
            .unwrap()
            .cached_chapter(id, 0, PARSER_VERSION)
            .unwrap()
            .is_some());
        save_word(&app, "livre", Status::WellKnown);
        let second = app.open_chapter(id, 0).unwrap();
        assert!(word_statuses(&first).contains(&("livre".into(), WordStatus::New)));
        assert!(word_statuses(&second).contains(&("livre".into(), WordStatus::WellKnown)));
    }

    #[test]
    fn a_corrupt_cache_entry_is_parsed_again() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let good = app.open_chapter(id, 0).unwrap();
        app.db()
            .unwrap()
            .store_chapter_cache(id, 0, PARSER_VERSION, b"garbage")
            .unwrap();
        assert_eq!(app.open_chapter(id, 0).unwrap(), good);
    }

    #[test]
    fn text_books_open_as_one_chapter_of_paragraphs() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "sample.txt"), "fr".into())
            .unwrap()
            .id;
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(chapter.blocks.len(), 2);
        assert!(chapter.blocks.iter().all(|b| b.heading_level.is_none()));
        assert!(matches!(
            app.open_chapter(id, 1),
            Err(AllreadsError::ChapterOutOfRange { index: 1, count: 1 })
        ));
    }

    fn input(text: &str, status: WordStatus) -> TermInput {
        TermInput {
            language_code: "fr".into(),
            text: text.into(),
            status,
            translation: "man".into(),
            lemma: None,
            first_card: None,
            notes: None,
        }
    }

    #[test]
    fn a_card_made_from_a_form_is_described_on_its_note() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lire", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.add_card(
            word.id,
            CardInput {
                meaning: "was reading".into(),
                sentence: "Elle lisait chaque papier.".into(),
                form: "lisait".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!(note.fields[0], "lisait");
        // Without the offline dictionary there is no grammar, only the base form behind the tap.
        assert!(note.fields[1].contains("<summary>Base form</summary><b>lire</b>"));
        assert_eq!(app.cards_for_term(word.id).unwrap()[0].form, "lisait");
    }

    #[test]
    fn cards_are_added_listed_edited_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        let first = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "bed".into(),
                    sentence: "Il dort dans son lit.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        let second = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "reads".into(),
                    sentence: "Il lit un livre.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        // Listed in the order they were added.
        let cards = app.cards_for_term(word.id).unwrap();
        assert_eq!(
            cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            [first, second]
        );
        assert_eq!(cards[1].meaning, "reads");

        app.update_card(
            second,
            CardInput {
                meaning: "reads".into(),
                sentence: "Il lit un livre.".into(),
                notes: "a verb".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        assert_eq!(app.cards_for_term(word.id).unwrap()[1].notes, "a verb");

        app.delete_card(first).unwrap();
        assert_eq!(app.cards_for_term(word.id).unwrap().len(), 1);
        // Both were queued for AnkiDroid when added; the one left is still waiting.
        assert_eq!(app.pending_anki_count().unwrap(), 1);
    }

    #[test]
    fn a_first_card_is_made_from_the_sentence_when_the_word_is_learned() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let saved = app
            .save_term(TermInput {
                first_card: Some(CardInput {
                    meaning: "man".into(),
                    sentence: "L’homme s’arrêta.".into(),
                    sentence_translation: "The man stopped.".into(),
                    source_book: "Le Livre".into(),
                    source_chapter: "Un".into(),
                    ..CardInput::default()
                }),
                ..input("homme", WordStatus::Learning { level: 1 })
            })
            .unwrap();
        let cards = app.cards_for_term(saved.id).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].sentence, "L’homme s’arrêta.");
        // Saving again with another sentence adds nothing: that is add_card's job.
        app.save_term(TermInput {
            first_card: Some(CardInput {
                meaning: "man".into(),
                sentence: "Un homme dort.".into(),
                ..CardInput::default()
            }),
            ..input("homme", WordStatus::Learning { level: 2 })
        })
        .unwrap();
        assert_eq!(app.cards_for_term(saved.id).unwrap().len(), 1);
    }

    #[test]
    fn the_words_list_shows_each_words_card_count_and_meanings() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        for meaning in ["bed", "reads", "bed"] {
            app.add_card(
                word.id,
                CardInput {
                    meaning: meaning.into(),
                    sentence: format!("Une phrase : {meaning}."),
                    ..CardInput::default()
                },
            )
            .unwrap();
        }
        let listed = app.list_terms("fr".into()).unwrap();
        let row = listed.iter().find(|t| t.term_key == "lit").unwrap();
        assert_eq!(row.card_count, 3);
        // Distinct meanings, in the order the cards were made.
        assert_eq!(row.card_meanings, ["bed", "reads"]);
    }

    #[test]
    fn an_edited_or_deleted_card_reaches_the_anki_queue() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let word = app
            .save_term(input("lit", WordStatus::Learning { level: 2 }))
            .unwrap();
        let card = app
            .add_card(
                word.id,
                CardInput {
                    meaning: "bed".into(),
                    sentence: "Il dort dans son lit.".into(),
                    ..CardInput::default()
                },
            )
            .unwrap();
        let queued = app.pending_anki_notes().unwrap();
        app.record_anki_push(card, queued[0].queue_id, 900, 1, 1)
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());

        // Edited in the Words editor: its note is updated.
        app.update_card(
            card,
            CardInput {
                meaning: "bunk".into(),
                sentence: "Il dort dans son lit.".into(),
                ..CardInput::default()
            },
        )
        .unwrap();
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].note_id, Some(900));
        assert_eq!(notes[0].fields[2], "bunk");

        // Deleted: its note is suspended after the Undo window.
        app.delete_card(card).unwrap();
        assert!(app.cards_for_term(word.id).unwrap().is_empty());
        assert_eq!(app.pending_anki_suspends(0).unwrap(), [900]);
    }

    #[test]
    fn a_new_card_goes_as_version_two_with_its_recording() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(TermInput {
            first_card: Some(CardInput {
                meaning: "bed".into(),
                sentence: "Il dort dans son lit.".into(),
                ..CardInput::default()
            }),
            ..input("lit", WordStatus::Learning { level: 2 })
        })
        .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!((note.version, note.needs_audio), (2, true));
        assert_eq!(note.audio_text, "Il dort dans son lit.");
        assert_eq!(app.cards_waiting_for_audio().unwrap(), 1);
        app.set_card_audio(note.card_id, "[sound:lit.mp3]".into())
            .unwrap();
        let note = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!(
            note.fields.last().map(String::as_str),
            Some("[sound:lit.mp3]")
        );
        assert!(!note.needs_audio);
        app.record_anki_push(note.card_id, note.queue_id, 901, 1, 2)
            .unwrap();

        assert_eq!(app.recreate_anki_notes().unwrap(), [901]);
        let again = app.pending_anki_notes().unwrap().remove(0);
        assert_eq!((again.note_id, again.needs_audio), (None, true));
        let v2 = app.anki_note_type("fr".into(), false, 2).unwrap();
        assert_eq!(v2.name, "Allreads v2 (French)");
        assert_eq!(v2.fields.last().map(String::as_str), Some("Audio"));
    }

    #[test]
    fn saved_words_wait_for_anki_with_their_sentence() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let saved = app
            .save_term(TermInput {
                first_card: Some(CardInput {
                    meaning: "man".into(),
                    sentence: "L’homme s’arrêta.".into(),
                    sentence_translation: "The man stopped.".into(),
                    source_book: "Le Livre".into(),
                    source_chapter: "Un".into(),
                    ..CardInput::default()
                }),
                ..input("homme", WordStatus::Learning { level: 1 })
            })
            .unwrap();
        app.save_term(input("le", WordStatus::WellKnown)).unwrap();
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(app.pending_anki_count().unwrap(), 1);
        assert_eq!(notes[0].term_id, saved.id);
        assert_eq!(notes[0].fields[3], "L’<b>homme</b> s’arrêta.");
        assert_eq!(notes[0].fields[5], "Le Livre — Un");

        app.record_anki_push(notes[0].card_id, notes[0].queue_id, 55, 1, 1)
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());
        // Re-saving from the Words screen keeps the sentence and leaves the card alone.
        app.save_term(input("homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        assert!(app.pending_anki_notes().unwrap().is_empty());
        // Editing the card sends its note again, as an update of note 55.
        let db = app.db().unwrap();
        let card = db.cards_for_term(saved.id).unwrap()[0].id;
        let mut fields = db.card(card).unwrap().unwrap().fields;
        fields.notes = "edited".into();
        db.update_card(card, &fields).unwrap();
        drop(db);
        let notes = app.pending_anki_notes().unwrap();
        assert_eq!(notes[0].note_id, Some(55));
        assert_eq!(notes[0].fields[4], "The man stopped.");
        app.record_anki_failure(notes[0].card_id).unwrap();
    }

    /// A gzipped tiny French dictionary and its checksum, as the release would have.
    fn tiny_dictionary_download(dir: &std::path::Path) -> (String, String) {
        use std::io::Write;
        let plain = dir.join("plain.sqlite");
        let conn = rusqlite::Connection::open(&plain).unwrap();
        conn.execute_batch(allreads_core::dictionary::SCHEMA)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (1, 'lire', 'lire', 'verb', '/liʁ/'),
                 (2, 'pierre précieuse', 'pierre précieuse', 'noun', '');
             INSERT INTO sense (entry_id, position, gloss) VALUES (1, 0, 'to read'), (2, 0, 'gemstone');
             INSERT INTO form (key, lemma, pos, tags)
                 VALUES ('lisait', 'lire', 'verb', 'imperfect indicative singular third-person');
             INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'fr-en'), ('built', '2026-11-25');",
        )
        .unwrap();
        drop(conn);
        let gz = dir.join("fr-en.sqlite.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            fs::File::create(&gz).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
        encoder.finish().unwrap();
        let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
        (gz.display().to_string(), sum)
    }

    /// A German dictionary with a separable verb, a noun and an old spelling.
    fn german_dictionary_download(dir: &std::path::Path) -> (String, String) {
        use std::io::Write;
        let plain = dir.join("plain-de.sqlite");
        let conn = rusqlite::Connection::open(&plain).unwrap();
        conn.execute_batch(allreads_core::dictionary::SCHEMA)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (1, 'fangen', 'fangen', 'verb', ''),
                 (2, 'anfangen', 'anfangen', 'verb', ''), (3, 'haus', 'Haus', 'noun', ''),
                 (4, 'dass', 'dass', 'conj', ''), (5, 'gehen', 'gehen', 'verb', '');
             INSERT INTO sense (entry_id, position, gloss) VALUES (1, 0, 'to catch'),
                 (2, 0, 'to begin'), (3, 0, 'house'), (4, 0, 'that'), (5, 0, 'to go');
             INSERT INTO noun (entry_id, gender, plural) VALUES (3, 'n', 'Häuser');
             INSERT INTO form (key, lemma, pos, tags)
                 VALUES ('fängt', 'fangen', 'verb', 'indicative present singular third-person');
             INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'de-en'), ('built', '2026-12-05');",
        )
        .unwrap();
        drop(conn);
        let gz = dir.join("de-en.sqlite.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            fs::File::create(&gz).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
        encoder.finish().unwrap();
        let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
        (gz.display().to_string(), sum)
    }

    #[test]
    fn german_reads_split_verbs_old_spellings_and_noun_articles() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (gz, sum) = german_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "de-en".into()).unwrap();

        // "Er fängt morgen an." as tokens.
        let texts: Vec<String> = ["Er", " ", "fängt", " ", "morgen", " ", "an", "."]
            .map(String::from)
            .to_vec();
        let keys: Vec<Option<String>> = texts
            .iter()
            .map(|t| t.chars().any(char::is_alphabetic).then(|| t.to_lowercase()))
            .collect();
        let found = app
            .split_verb_suggestion("de".into(), keys.clone(), texts.clone(), 6)
            .unwrap()
            .unwrap();
        assert_eq!((found.first_word, found.last_word), (2, 6));
        assert_eq!(
            (found.text.as_str(), found.gloss.as_str()),
            ("anfangen", "to begin")
        );
        assert!(app
            .split_verb_suggestion("de".into(), keys, texts, 4)
            .unwrap()
            .is_none());

        // The drawer shows a noun's article, and a compound's parts.
        let house = app
            .lookup_word("de".into(), "Haus".into())
            .unwrap()
            .unwrap();
        assert_eq!(house.entries[0].noun_line, "das Haus · die Häuser");
        let compound = app
            .lookup_word("de".into(), "Gehhaus".into())
            .unwrap()
            .unwrap();
        let parts: Vec<&str> = compound.compound.iter().map(|p| p.word.as_str()).collect();
        assert!(parts.is_empty(), "{parts:?}");
        let compound = app
            .lookup_word("de".into(), "Fangenhaus".into())
            .unwrap()
            .unwrap();
        let parts: Vec<&str> = compound.compound.iter().map(|p| p.word.as_str()).collect();
        assert_eq!(parts, ["fangen", "Haus"]);

        // An old spelling reads as a form of the new one.
        let old = app.lookup_word("de".into(), "daß".into()).unwrap().unwrap();
        assert_eq!(old.suggested_lemma.as_deref(), Some("dass"));

        // "Gehen" at a sentence start is saved small; "Haus" keeps its capital.
        let input = |text: &str| TermInput {
            language_code: "de".into(),
            text: text.into(),
            status: WordStatus::Learning { level: 1 },
            translation: String::new(),
            lemma: None,
            first_card: Some(CardInput {
                meaning: String::new(),
                sentence: format!("{text} ist gut."),
                sentence_translation: String::new(),
                source_book: String::new(),
                source_chapter: String::new(),
                notes: String::new(),
                form: String::new(),
            }),
            notes: None,
        };
        assert_eq!(app.save_term(input("Gehen")).unwrap().display_text, "gehen");
        assert_eq!(app.save_term(input("Haus")).unwrap().display_text, "Haus");

        // The noun's card shows its article and plural.
        let notes = app.pending_anki_notes().unwrap();
        let words: Vec<&str> = notes.iter().map(|n| n.fields[0].as_str()).collect();
        assert!(words.contains(&"das Haus · die Häuser"), "{words:?}");
        assert!(words.contains(&"gehen"));
    }

    /// French definitions of "lire", as `fr-fr` would have them.
    fn french_definitions_download(dir: &std::path::Path) -> (String, String) {
        use std::io::Write;
        let plain = dir.join("plain-fr-fr.sqlite");
        let conn = rusqlite::Connection::open(&plain).unwrap();
        conn.execute_batch(allreads_core::dictionary::SCHEMA)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (1, 'lire', 'lire', 'verb', '');
             INSERT INTO sense (entry_id, position, gloss) VALUES
                 (1, 0, 'Parcourir des yeux ce qui est écrit.'), (1, 1, '(Figuré) Deviner.');
             INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'fr-fr'), ('built', '2026-12-07 10:00');",
        )
        .unwrap();
        drop(conn);
        let gz = dir.join("fr-fr.sqlite.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            fs::File::create(&gz).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
        encoder.finish().unwrap();
        let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
        (gz.display().to_string(), sum)
    }

    #[test]
    fn definitions_in_the_book_language_come_with_a_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        // Without the definitions file: none.
        let found = app
            .lookup_word("fr".into(), "lisait".into())
            .unwrap()
            .unwrap();
        assert!(found.definitions.is_empty());

        let (gz, sum) = french_definitions_download(dir.path());
        app.install_dictionary(gz, sum, "fr-fr".into()).unwrap();
        // A form shows its dictionary form's definitions; the word itself its own.
        for word in ["lisait", "lire"] {
            let found = app.lookup_word("fr".into(), word.into()).unwrap().unwrap();
            assert_eq!(found.definitions.len(), 1, "{word}");
            assert_eq!(found.definitions[0].word, "lire");
            assert_eq!(
                found.definitions[0].senses,
                ["Parcourir des yeux ce qui est écrit.", "(Figuré) Deviner."]
            );
            // The English meanings are still the English dictionary's.
            assert!(found.definitions[0].part_of_speech == "verb");
        }
        assert_eq!(
            app.lookup_word("fr".into(), "lire".into())
                .unwrap()
                .unwrap()
                .entries[0]
                .senses,
            ["to read"]
        );
        // Removing it takes the definitions away again.
        assert!(app.remove_dictionary("fr-fr".into()).unwrap());
        let found = app
            .lookup_word("fr".into(), "lire".into())
            .unwrap()
            .unwrap();
        assert!(found.definitions.is_empty());
    }

    #[test]
    fn a_dictionary_installs_looks_words_up_and_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        // Nothing installed: no lookup, not an error.
        assert_eq!(app.lookup_word("fr".into(), "Lisait".into()).unwrap(), None);
        assert!(app.installed_dictionaries().unwrap().is_empty());

        let (gz, sum) = tiny_dictionary_download(dir.path());
        assert!(matches!(
            app.install_dictionary(gz.clone(), "00".into(), "fr-en".into()),
            Err(AllreadsError::DictionaryDamaged)
        ));
        let installed = app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        assert_eq!(installed.built, "2026-11-25");
        assert_eq!(app.installed_dictionaries().unwrap(), [installed]);

        // Looked up by term key, so case does not matter.
        let lookup = app
            .lookup_word("fr".into(), "Lisait".into())
            .unwrap()
            .unwrap();
        assert!(lookup.entries.is_empty());
        assert_eq!(lookup.suggested_lemma.as_deref(), Some("lire"));
        assert_eq!(
            lookup.forms[0].tags,
            "imperfect indicative singular third-person"
        );
        let lire = app
            .lookup_word("fr".into(), "lire".into())
            .unwrap()
            .unwrap();
        assert_eq!(lire.entries[0].senses, ["to read"]);
        assert_eq!(lire.entries[0].part_of_speech, "verb");
        // A word the dictionary does not know is an empty lookup.
        assert!(app
            .lookup_word("fr".into(), "xyz".into())
            .unwrap()
            .unwrap()
            .entries
            .is_empty());
        // Other languages have no dictionary.
        assert_eq!(app.lookup_word("de".into(), "Haus".into()).unwrap(), None);

        assert!(app.remove_dictionary("fr-en".into()).unwrap());
        assert_eq!(app.lookup_word("fr".into(), "lire".into()).unwrap(), None);
        assert!(matches!(
            app.remove_dictionary("../x".into()),
            Err(AllreadsError::DictionaryInvalid { .. })
        ));
    }

    #[test]
    fn the_manifest_is_parsed_for_kotlin() {
        let list = parse_dictionary_manifest(
            r#"{"format": 1, "dictionaries": [{"pair": "fr-en", "language": "fr",
               "url": "https://example.org/fr-en.sqlite.gz", "built": "2026-11-25",
               "download_bytes": 10, "installed_bytes": 40, "sha256": "ab"}]}"#
                .into(),
        )
        .unwrap();
        assert_eq!(list[0].language_code, "fr");
        assert!(parse_dictionary_manifest("nope".into()).is_err());
    }

    #[test]
    fn anki_note_types_and_ids_are_per_language() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let note_type = app.anki_note_type("fr".into(), true, 1).unwrap();
        assert_eq!(note_type.name, "Allreads (French)");
        assert_eq!(note_type.cards.len(), 2);
        assert!(matches!(
            app.anki_note_type("xx".into(), false, 1),
            Err(AllreadsError::Missing { .. })
        ));

        assert_eq!(app.anki_deck_id().unwrap(), None);
        app.set_anki_deck_id(12).unwrap();
        app.set_anki_model_id("fr".into(), 34).unwrap();
        let app = new_app(&dir);
        assert_eq!(app.anki_deck_id().unwrap(), Some(12));
        assert_eq!(app.anki_model_id("FR".into()).unwrap(), Some(34));
        assert_eq!(app.anki_model_id("de".into()).unwrap(), None);
    }

    fn statuses_of(chapter: &Chapter, key: &str) -> Vec<WordStatus> {
        chapter
            .blocks
            .iter()
            .flat_map(|b| &b.tokens)
            .filter(|t| t.term_key.as_deref() == Some(key))
            .filter_map(|t| t.status)
            .collect()
    }

    /// Step 24's check on the Rust side: a saved phrase is marked where it appears.
    #[test]
    fn a_saved_phrase_is_marked_wherever_it_appears() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let book = app
            .import_book(copy_in(&dir, "sample.txt"), "fr".into())
            .unwrap();
        let saved = app
            .save_term(input(
                "Premier  paragraphe",
                WordStatus::Learning { level: 2 },
            ))
            .unwrap();
        assert_eq!(saved.term_key, "premier paragraphe");
        let chapter = app.open_chapter(book.id, 0).unwrap();
        let marked: Vec<(&str, u32)> = chapter
            .blocks
            .iter()
            .flat_map(|b| &b.tokens)
            .filter_map(|t| t.phrase.as_ref().map(|p| (t.text.as_str(), p.id)))
            .collect();
        // "premier", the space, "paragraphe": one occurrence, one id.
        assert_eq!(marked, [("premier", 0), (" ", 0), ("paragraphe", 0)]);
        let mark = chapter.blocks[0]
            .tokens
            .iter()
            .find_map(|t| t.phrase.clone())
            .unwrap();
        assert_eq!(mark.term_key, "premier paragraphe");
        assert_eq!(mark.status, WordStatus::Learning { level: 2 });
        // The words keep their own status too.
        assert_eq!(statuses_of(&chapter, "premier"), [WordStatus::New]);
    }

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

    #[test]
    fn a_capitalised_common_word_is_saved_and_translated_in_lower_case() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        // Without a dictionary, words stay as written.
        assert_eq!(
            app.save_term(input("Lire", WordStatus::Learning { level: 1 }))
                .unwrap()
                .display_text,
            "Lire"
        );
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let saved = app
            .save_term(input("Lisait", WordStatus::Learning { level: 1 }))
            .unwrap();
        assert_eq!(saved.display_text, "lisait");
        // Unknown to the dictionary: kept, as it may be a name.
        let saved = app
            .save_term(input("Gregor", WordStatus::Learning { level: 1 }))
            .unwrap();
        assert_eq!(saved.display_text, "Gregor");
        let lookup = app
            .lookup_word("fr".into(), "Pierre précieuse".into())
            .unwrap()
            .unwrap();
        assert_eq!(lookup.common_form, "pierre précieuse");
    }

    #[test]
    fn the_dictionary_suggests_phrases_around_a_word() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let words: Vec<String> = ["d'", "une", "Pierre", "précieuse"]
            .map(String::from)
            .to_vec();
        // No dictionary yet: no suggestions.
        assert!(app
            .phrase_suggestions("fr".into(), words.clone(), 2)
            .unwrap()
            .is_empty());
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let found = app.phrase_suggestions("fr".into(), words, 2).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].first_word, found[0].last_word), (2, 3));
        assert_eq!(found[0].gloss, "gemstone");
        assert_eq!(found[0].term_key, "pierre précieuse");
    }

    #[test]
    fn a_wrong_dictionary_form_is_listed_and_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let saved = TermInput {
            lemma: Some("lir".into()),
            ..input("lisait", WordStatus::Learning { level: 1 })
        };
        app.save_term(saved).unwrap();
        // No dictionary yet: nothing to compare with.
        assert!(app.dictionary_form_checks("fr".into()).unwrap().is_empty());
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let checks = app.dictionary_form_checks("fr".into()).unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(
            (checks[0].stored.as_str(), checks[0].suggested.as_deref()),
            ("lir", Some("lire"))
        );
        assert!(app
            .set_dictionary_form("fr".into(), "lisait".into(), Some("lire".into()))
            .unwrap());
        assert!(app.dictionary_form_checks("fr".into()).unwrap().is_empty());
    }

    #[test]
    fn a_form_takes_its_words_level_unless_switched_off() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        // Counting the book records each word's dictionary form ("lisait" → "lire").
        app.book_difficulty(id).unwrap();
        app.save_term(input("lire", WordStatus::Learning { level: 2 }))
            .unwrap();

        let lisait = |app: &App| {
            let chapter = app.open_chapter(id, 0).unwrap();
            let token = chapter
                .blocks
                .iter()
                .flat_map(|b| &b.tokens)
                .find(|t| t.term_key.as_deref() == Some("lisait"))
                .cloned()
                .unwrap();
            (token.status, token.follows)
        };
        assert_eq!(
            lisait(&app),
            (Some(WordStatus::Learning { level: 2 }), Some("lire".into()))
        );
        // Its own level wins.
        app.save_term(input("lisait", WordStatus::WellKnown))
            .unwrap();
        assert_eq!(lisait(&app), (Some(WordStatus::WellKnown), None));
        app.forget_term("fr".into(), "lisait".into()).unwrap();

        {
            let mut p = app.preferences().unwrap();
            p.forms_follow_word = false;
            app.set_preferences(p).unwrap();
        }
        assert_eq!(lisait(&app), (Some(WordStatus::New), None));
        {
            let mut p = app.preferences().unwrap();
            p.forms_follow_word = true;
            app.set_preferences(p).unwrap();
        }

        // A word imported with its forms kept apart passes nothing on.
        app.forget_term("fr".into(), "lire".into()).unwrap();
        let row = ImportRow {
            word: "lire".into(),
            meaning: None,
            progress: None,
        };
        app.import_words(
            "fr".into(),
            "List".into(),
            vec![row],
            ImportStatus::Fixed {
                status: WordStatus::WellKnown,
            },
            ImportOptions {
                from_anki: false,
                forms_follow: false,
                replace: false,
            },
        )
        .unwrap();
        assert_eq!(lisait(&app), (Some(WordStatus::New), None));
    }

    /// Step 13's check on the Rust side: saving a word recolours every occurrence.
    #[test]
    fn saving_a_word_recolours_every_occurrence_in_the_chapter() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let before = app.open_chapter(id, 0).unwrap();
        assert_eq!(
            statuses_of(&before, "homme"),
            [WordStatus::New, WordStatus::New]
        );

        let saved = app
            .save_term(input("homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        assert_eq!(saved.term_key, "homme");

        let after = app.open_chapter(id, 0).unwrap();
        let learning = WordStatus::Learning { level: 2 };
        assert_eq!(statuses_of(&after, "homme"), [learning, learning]);
    }

    #[test]
    fn find_term_returns_the_saved_translation_for_any_casing() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("Homme", WordStatus::Learning { level: 1 }))
            .unwrap();
        let found = app.find_term("fr".into(), "HOMME".into()).unwrap().unwrap();
        assert_eq!(
            (found.display_text.as_str(), found.translation.as_str()),
            ("Homme", "man")
        );
        assert_eq!(app.find_term("fr".into(), "femme".into()).unwrap(), None);
    }

    #[test]
    fn forgetting_a_word_makes_it_new_again() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("homme", WordStatus::Ignored)).unwrap();
        assert!(app.forget_term("fr".into(), "homme".into()).unwrap());
        assert!(!app.forget_term("fr".into(), "homme".into()).unwrap());
        assert_eq!(app.find_term("fr".into(), "homme".into()).unwrap(), None);
    }

    #[test]
    fn saving_with_new_or_a_bad_level_is_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        for status in [WordStatus::New, WordStatus::Learning { level: 7 }] {
            assert!(matches!(
                app.save_term(input("homme", status)),
                Err(AllreadsError::InvalidInput { .. })
            ));
        }
        assert!(matches!(
            app.save_term(input("   ", WordStatus::WellKnown)),
            Err(AllreadsError::InvalidInput { .. })
        ));
    }

    #[test]
    fn book_difficulty_follows_saved_words() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let before = app.book_difficulty(id).unwrap();
        assert!(before.words > 0);
        assert_eq!(before.new_words, before.words);
        assert!((before.new_percent - 100.0).abs() < 1e-9);
        save_word(&app, "homme", Status::WellKnown);
        let after = app.book_difficulty(id).unwrap();
        assert_eq!(after.words, before.words);
        assert!(after.new_words < before.new_words);
        assert_eq!(after.unique_new_words + 1, before.unique_new_words);
    }

    #[test]
    fn word_progress_has_today_s_counts() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        save_word(&app, "chat", Status::Learning(1));
        let progress = app.word_progress("fr".into()).unwrap();
        assert_eq!(progress.days.len(), 1);
        assert_eq!((progress.days[0].known, progress.days[0].learning), (0, 1));
    }

    #[test]
    fn pasted_text_and_articles_become_txt_books_with_their_titles() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let article = app
            .prepare_article(
                "<html lang=fr><head><title>Le titre</title></head><body><article><p>Bonjour tout le monde.</p></article></body></html>"
                    .into(),
                Some("text/html; charset=utf-8".into()),
            )
            .unwrap();
        assert_eq!(
            (article.title.as_str(), article.language.as_deref()),
            ("Le titre", Some("fr"))
        );
        let book = app.import_book(article.path, "fr".into()).unwrap();
        assert_eq!(book.title, "Le titre");
        let text = app
            .prepare_text(
                None,
                "Il était une fois un renard qui errait.\n\nFin.".into(),
            )
            .unwrap();
        assert_eq!(text.title, "Il était une fois un renard");
        assert!(matches!(
            app.prepare_text(None, "  ".into()),
            Err(AllreadsError::InvalidInput { .. })
        ));
        assert!(matches!(
            app.prepare_article("<html></html>".into(), None),
            Err(AllreadsError::InvalidInput { .. })
        ));
        let picked = app.new_book_path(Some("Notes.txt".into()), "txt".into());
        assert!(picked.ends_with("books/Notes.txt"));
    }

    #[test]
    fn marked_known_words_get_the_dictionarys_meaning() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        app.mark_rest_known(id, 0, 1).unwrap();
        // "lisait" has no entry of its own: the meaning of its dictionary form "lire".
        let lisait = app
            .find_term("fr".into(), "lisait".into())
            .unwrap()
            .unwrap();
        assert!(!lisait.translation.is_empty());
    }

    #[test]
    fn mark_rest_known_skips_earlier_blocks_and_saved_words() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        app.save_term(input("homme", WordStatus::Learning { level: 3 }))
            .unwrap();
        // Block 0 is the heading "Chapitre un"; start at block 1.
        let marked = app.mark_rest_known(id, 0, 1).unwrap();
        assert!(!marked.term_ids.is_empty());
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(statuses_of(&chapter, "chapitre"), [WordStatus::New]);
        assert_eq!(statuses_of(&chapter, "lisait"), [WordStatus::WellKnown]);
        assert_eq!(
            statuses_of(&chapter, "homme"),
            [
                WordStatus::Learning { level: 3 },
                WordStatus::Learning { level: 3 }
            ]
        );
        assert!(app.mark_rest_known(id, 0, 1).unwrap().term_ids.is_empty());
        // Undo puts the words back to new.
        let count = marked.term_ids.len() as u32;
        assert_eq!(app.undo_mark_known(marked.term_ids).unwrap(), count);
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(statuses_of(&chapter, "lisait"), [WordStatus::New]);
    }

    /// A DeepL client pointed at a local server that answers one request.
    fn mock_deepl(status: u16, body: &str) -> (DeepL, std::thread::JoinHandle<String>) {
        let (url, handle) = allreads_core::translate::mock_server::serve_once(status, body);
        (DeepL::with_base_url("test-key:fx", &url), handle)
    }

    /// Step 14's check on the Rust side: the second lookup is instant (cached).
    #[test]
    fn a_second_translation_comes_from_the_cache_without_a_request() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"The man reads."}]}"#);
        let first = app
            .translate_with(&deepl, "L'homme  lit.", None, "fr", "en")
            .unwrap();
        assert_eq!(
            first,
            Translation {
                text: "The man reads.".into(),
                from_cache: false
            }
        );
        server.join().unwrap();
        // The mock server is gone: this only works if no request is made.
        let second = app
            .translate_with(&deepl, "L'homme lit.", None, "fr", "en")
            .unwrap();
        assert_eq!(
            second,
            Translation {
                text: "The man reads.".into(),
                from_cache: true
            }
        );
    }

    #[test]
    fn a_word_is_cached_per_sentence_it_was_translated_in() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"reads"}]}"#);
        app.translate_with(&deepl, "lit", Some("Il lit."), "fr", "en")
            .unwrap();
        server.join().unwrap();
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"bed"}]}"#);
        let bed = app
            .translate_with(&deepl, "lit", Some("Le lit."), "fr", "en")
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            bed,
            Translation {
                text: "bed".into(),
                from_cache: false
            }
        );
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        let reads = app
            .translate_with(&offline, "lit", Some("Il lit."), "fr", "en")
            .unwrap();
        assert_eq!(
            reads,
            Translation {
                text: "reads".into(),
                from_cache: true
            }
        );
    }

    #[test]
    fn translation_errors_are_typed_and_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(456, "{}");
        assert!(matches!(
            app.translate_with(&deepl, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationQuotaExceeded)
        ));
        server.join().unwrap();
        let (deepl, server) = mock_deepl(403, "{}");
        assert!(matches!(
            app.translate_with(&deepl, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationKeyRejected)
        ));
        server.join().unwrap();
    }

    #[test]
    fn being_offline_is_translation_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        assert!(matches!(
            app.translate_with(&offline, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationUnavailable { .. })
        ));
    }

    #[test]
    fn empty_text_or_key_is_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert!(matches!(
            app.translate("chat".into(), None, "fr".into(), "en".into(), "  ".into()),
            Err(AllreadsError::InvalidInput { .. })
        ));
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        assert!(matches!(
            app.translate_with(&offline, "   ", None, "fr", "en"),
            Err(AllreadsError::InvalidInput { .. })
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

    #[test]
    fn list_terms_returns_saved_words_of_one_language() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("Homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.save_term(input("chat", WordStatus::WellKnown)).unwrap();
        let keys: Vec<String> = app
            .list_terms("fr".into())
            .unwrap()
            .into_iter()
            .map(|t| t.term_key)
            .collect();
        assert_eq!(keys, ["chat", "homme"]);
        assert!(app.list_terms("de".into()).unwrap().is_empty());
    }

    #[test]
    fn arrange_words_orders_what_list_terms_listed() {
        use crate::arrange::{WordFilter, WordSort, WordSource, WordView};
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        app.save_term(input("chat", WordStatus::Learning { level: 2 }))
            .unwrap();
        app.save_term(input("été", WordStatus::WellKnown)).unwrap();
        let terms = app.list_terms("fr".into()).unwrap();
        let view = WordView {
            query: String::new(),
            filter: WordFilter::All,
            source: WordSource::All,
            sort: WordSort::Alphabetical,
            waiting_only: false,
            in_anki_only: false,
            only_keys: None,
        };
        let arranged = app.arrange_words("fr".into(), view.clone()).unwrap();
        let keys: Vec<&str> = arranged
            .ids
            .iter()
            .map(|id| {
                terms
                    .iter()
                    .find(|t| t.id == *id)
                    .unwrap()
                    .term_key
                    .as_str()
            })
            .collect();
        assert_eq!(keys, ["chat", "été"]);
        assert_eq!((arranged.counts.all, arranged.counts.learning), (2, 1));
        let known = WordView {
            filter: WordFilter::Known,
            ..view
        };
        assert_eq!(app.arrange_words("fr".into(), known).unwrap().ids.len(), 1);
    }

    #[test]
    fn only_the_most_recently_used_books_stay_open() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let ids: Vec<i64> = (0..4)
            .map(|i| {
                let name = format!("tiny-{i}.epub");
                let path = dir.path().join(&name);
                fs::copy(fixture("tiny.epub"), &path).unwrap();
                app.import_book(path.display().to_string(), "fr".into())
                    .unwrap()
                    .id
            })
            .collect();
        let open: Vec<i64> = app
            .open_books
            .lock()
            .unwrap()
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(open, ids[1..]);
        // Reading the oldest book reopens it and makes it the most recent.
        app.open_chapter(ids[0], 0).unwrap();
        let open: Vec<i64> = app
            .open_books
            .lock()
            .unwrap()
            .iter()
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(open, [ids[2], ids[3], ids[0]]);
    }

    #[test]
    fn a_single_book_is_found_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        assert_eq!(
            app.book(id).unwrap().map(|b| b.title),
            Some("Le Petit Test".to_string())
        );
        assert_eq!(app.book(id + 1).unwrap(), None);
    }

    #[test]
    fn a_stale_chapter_list_is_repaired_when_the_book_opens() {
        let dir = tempfile::tempdir().unwrap();
        let id = new_app(&dir)
            .import_book(copy_in(&dir, "layout.epub"), "fr".into())
            .unwrap()
            .id;
        // Simulate an import from before empty chapters were skipped.
        let app = new_app(&dir);
        {
            let db = app.db().unwrap();
            db.set_chapter_titles(id, &[None, None, None]).unwrap();
            db.store_chapter_cache(id, 0, PARSER_VERSION, b"stale")
                .unwrap();
            db.save_position(id, 2, 5).unwrap();
        }
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(chapter.blocks[0].tokens[0].text, "Texte");
        let book = app.book(id).unwrap().unwrap();
        assert_eq!(book.chapter_count, 2);
        assert_eq!((book.chapter_index, book.paragraph_index), (0, 0));
    }

    #[test]
    fn a_key_that_reads_usage_reports_it() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[(
            200,
            r#"{"character_count":12,"character_limit":500000}"#,
        )]);
        let status = check_with(&DeepL::with_base_url("k", &url)).unwrap();
        assert_eq!(status.characters_used, Some(12));
        assert_eq!(server.join().unwrap().len(), 1);
    }

    #[test]
    fn a_scoped_key_that_can_only_translate_still_works() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[
            (403, r#"{"message":"Forbidden"}"#),
            (200, r#"{"translations":[{"text":"ok"}]}"#),
        ]);
        let status = check_with(&DeepL::with_base_url("k", &url)).unwrap();
        assert_eq!(
            status,
            DeepLKeyStatus {
                characters_used: None,
                character_limit: None
            }
        );
        let requests = server.join().unwrap();
        assert!(requests[1].starts_with("POST /v2/translate "));
    }

    #[test]
    fn a_key_refused_for_both_is_rejected() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[
            (403, r#"{"message":"Forbidden"}"#),
            (403, r#"{"message":"Forbidden"}"#),
        ]);
        assert!(matches!(
            check_with(&DeepL::with_base_url("k", &url)),
            Err(AllreadsError::TranslationKeyRejected)
        ));
        server.join().unwrap();
    }

    #[test]
    fn an_empty_deepl_key_is_invalid_input() {
        assert!(matches!(
            check_deepl_key("  ".into()),
            Err(AllreadsError::InvalidInput { .. })
        ));
    }

    #[test]
    fn unknown_book_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert!(matches!(
            app.open_chapter(42, 0),
            Err(AllreadsError::Missing { .. })
        ));
        assert!(matches!(
            app.chapter_titles(42),
            Err(AllreadsError::Missing { .. })
        ));
        assert!(matches!(
            app.delete_book(42),
            Err(AllreadsError::Missing { .. })
        ));
    }

    #[test]
    fn importing_in_an_unknown_language_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let result = new_app(&dir).import_book(copy_in(&dir, "tiny.epub"), "zz".into());
        assert!(matches!(
            result,
            Err(AllreadsError::Missing { what }) if what == "language zz"
        ));
    }

    #[test]
    fn deleting_a_book_removes_its_cover_and_copied_file() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let path = copy_in(&dir, "layout.epub");
        let summary = app.import_book(path.clone(), "fr".into()).unwrap();
        let cover = summary.cover_path.clone().expect("layout has a cover");
        assert!(Path::new(&cover).is_file());
        app.delete_book(summary.id).unwrap();
        assert!(!Path::new(&cover).exists());
        assert!(!Path::new(&path).exists());
        assert!(app.library().unwrap().is_empty());
    }

    #[test]
    fn deleting_never_touches_a_file_outside_app_storage() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let outside = fixture("tiny.epub");
        let id = app.import_book(outside.clone(), "fr".into()).unwrap().id;
        app.delete_book(id).unwrap();
        assert!(Path::new(&outside).is_file());
    }

    #[test]
    fn typed_errors_for_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert!(matches!(
            app.import_book(fixture("broken.epub"), "fr".into()),
            Err(AllreadsError::InvalidBook { .. })
        ));
        assert!(matches!(
            app.import_book("/no/such/book.epub".into(), "fr".into()),
            Err(AllreadsError::NotFound { .. })
        ));
        let pdf = dir.path().join("book.pdf");
        fs::write(&pdf, b"%PDF").unwrap();
        assert!(matches!(
            app.import_book(pdf.display().to_string(), "fr".into()),
            Err(AllreadsError::UnsupportedFile { .. })
        ));
    }

    #[test]
    fn book_meta_is_read_without_importing() {
        let epub = read_book_meta(fixture("layout.epub")).unwrap();
        assert_eq!(epub.author.as_deref(), Some("Jules Auteur"));
        assert_eq!(epub.language.as_deref(), Some("fr"));
        let txt = read_book_meta(fixture("sample.txt")).unwrap();
        assert_eq!((txt.title.as_deref(), txt.chapters), (Some("sample"), 1));
    }
}
