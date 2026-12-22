//! What the tests of `App`'s calls share: an app in a temporary folder, the
//! fixtures, and small downloads made on the spot.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use allreads_core::translate::deepl::DeepL;

use crate::app::App;
use crate::records::{Chapter, TermInput, WordStatus};
use allreads_core::db::term::Status;

pub(crate) fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures")
        .join(name)
        .display()
        .to_string()
}

pub(crate) fn new_app(dir: &tempfile::TempDir) -> Arc<App> {
    App::new(dir.path().display().to_string()).expect("app opens")
}

/// Copies a fixture into the app's data folder, as Kotlin's file picker would.
pub(crate) fn copy_in(dir: &tempfile::TempDir, name: &str) -> String {
    let books = dir.path().join("books");
    fs::create_dir_all(&books).unwrap();
    let target = books.join(name);
    fs::copy(fixture(name), &target).unwrap();
    target.display().to_string()
}

pub(crate) fn save_word(app: &App, text: &str, status: Status) {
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

pub(crate) fn input(text: &str, status: WordStatus) -> TermInput {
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

/// A gzipped tiny French dictionary and its checksum, as the release would have.
pub(crate) fn tiny_dictionary_download(dir: &std::path::Path) -> (String, String) {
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
    let mut encoder =
        flate2::write::GzEncoder::new(fs::File::create(&gz).unwrap(), flate2::Compression::fast());
    encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
    encoder.finish().unwrap();
    let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
    (gz.display().to_string(), sum)
}

pub(crate) fn statuses_of(chapter: &Chapter, key: &str) -> Vec<WordStatus> {
    chapter
        .blocks
        .iter()
        .flat_map(|b| &b.tokens)
        .filter(|t| t.term_key.as_deref() == Some(key))
        .filter_map(|t| t.status)
        .collect()
}

/// A DeepL client pointed at a local server that answers one request.
pub(crate) fn mock_deepl(status: u16, body: &str) -> (DeepL, std::thread::JoinHandle<String>) {
    let (url, handle) = allreads_core::translate::mock_server::serve_once(status, body);
    (DeepL::with_base_url("test-key:fx", &url), handle)
}
