//! `App`'s calls for the library: importing, listing and deleting books, and
//! the reading position.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use allreads_core::db::book::Book as BookRow;
use allreads_core::db::Database;
use allreads_core::library::{self, OpenedBook};

use crate::app::App;
use crate::error::{lock, AllreadsError};
use crate::records::{saturate_u32, BookMeta, BookSummary, PreparedText};

/// How many opened books `App` keeps in memory.
const OPEN_BOOKS: usize = 3;

impl App {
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
    pub(crate) fn opened_book(&self, book_id: i64) -> Result<Arc<OpenedBook>, AllreadsError> {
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

    pub(crate) fn book_row(&self, book_id: i64) -> Result<BookRow, AllreadsError> {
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

#[cfg(test)]
mod tests {
    use allreads_core::text::PARSER_VERSION;

    use super::*;
    use crate::test_support::*;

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
