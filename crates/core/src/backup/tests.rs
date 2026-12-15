use std::fs;

use super::*;
use crate::db::book::NewBook;
use crate::db::term::{NewTerm, Status};
use crate::db::tests_support::french_db;

/// A library in `dir`: one book with a cover, and one saved word.
fn library(dir: &Path) -> Database {
    let db = french_db();
    fs::create_dir_all(dir.join("books")).unwrap();
    fs::create_dir_all(dir.join("covers")).unwrap();
    fs::write(dir.join("books/conte.epub"), b"book bytes").unwrap();
    fs::write(dir.join("covers/1.jpg"), b"cover bytes").unwrap();
    db.insert_book(&NewBook {
        title: "Conte".into(),
        author: None,
        language_code: "fr".into(),
        file_path: dir.join("books/conte.epub").display().to_string(),
        cover_path: Some(dir.join("covers/1.jpg").display().to_string()),
    })
    .unwrap();
    db.save_term(&NewTerm {
        language_code: "fr".into(),
        text: "chat".into(),
        lemma: None,
        status: Status::Learning(2),
        translation: "cat".into(),
        parent_id: None,
        first_card: None,
    })
    .unwrap();
    db
}

fn restore(backup: &Path, dir: &Path) -> Database {
    let prepared = prepare_restore(backup, dir).unwrap();
    finish_restore(prepared, dir).unwrap();
    Database::open(&dir.join(DATABASE)).unwrap()
}

#[test]
fn a_backup_moves_words_and_books_to_another_data_folder() {
    let (old, new, out) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let db = library(old.path());
    let zip = out.path().join("allreads.zip");
    let info = create_backup(&db, old.path(), &zip, true, "1.0.0", 42).unwrap();
    assert_eq!((info.books, info.words, info.includes_books), (1, 1, true));
    assert_eq!(inspect_backup(&zip).unwrap(), info);
    // Nothing is left behind in the data folder.
    assert!(!old.path().join(SNAPSHOT_DIR).exists());

    // The new folder already has data, which the restore replaces.
    fs::create_dir_all(new.path().join("books")).unwrap();
    fs::write(new.path().join("books/other.epub"), b"x").unwrap();
    fs::write(new.path().join("dictionary.sqlite"), b"kept").unwrap();
    let restored = restore(&zip, new.path());

    let book = &restored.books().unwrap()[0];
    let file = PathBuf::from(&book.file_path);
    assert!(file.starts_with(new.path()), "{}", book.file_path);
    assert_eq!(fs::read(file).unwrap(), b"book bytes");
    let cover = PathBuf::from(book.cover_path.as_ref().unwrap());
    assert_eq!(fs::read(cover).unwrap(), b"cover bytes");
    assert!(!new.path().join("books/other.epub").exists());
    assert!(new.path().join("dictionary.sqlite").exists());
    assert_eq!(restored.terms("fr").unwrap()[0].translation, "cat");
    assert!(!new.path().join(OLD_DIR).exists());
}

#[test]
fn without_books_a_backup_keeps_only_the_words() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let db = library(dir.path());
    let zip = out.path().join("words.zip");
    let info = create_backup(&db, dir.path(), &zip, false, "1.0.0", 42).unwrap();
    assert_eq!((info.books, info.words, info.includes_books), (0, 1, false));

    let restored = restore(&zip, dir.path());
    assert!(restored.books().unwrap().is_empty());
    assert_eq!(restored.terms("fr").unwrap().len(), 1);
    assert!(!dir.path().join("books/conte.epub").exists());
}

#[test]
fn other_files_and_newer_backups_are_refused_and_change_nothing() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let db = library(dir.path());
    let text = out.path().join("notes.zip");
    fs::write(&text, b"not a zip").unwrap();
    assert!(matches!(
        inspect_backup(&text),
        Err(BackupError::NotABackup(_))
    ));
    assert!(prepare_restore(&text, dir.path()).is_err());
    assert!(!dir.path().join(WORK_DIR).exists());

    // A backup from a later version.
    let zip = out.path().join("newer.zip");
    create_backup(&db, dir.path(), &zip, true, "1.0.0", 42).unwrap();
    let newer = out.path().join("newer2.zip");
    {
        let mut source = ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let mut writer = ZipWriter::new(File::create(&newer).unwrap());
        for index in 0..source.len() {
            let mut entry = source.by_index(index).unwrap();
            let name = entry.name().unwrap().to_string();
            writer
                .start_file(name.as_str(), SimpleFileOptions::default())
                .unwrap();
            if name == MANIFEST {
                let mut json = String::new();
                entry.read_to_string(&mut json).unwrap();
                writer
                    .write_all(json.replace("\"format\": 1", "\"format\": 99").as_bytes())
                    .unwrap();
            } else {
                io::copy(&mut entry, &mut writer).unwrap();
            }
        }
        writer.finish().unwrap();
    }
    assert!(matches!(inspect_backup(&newer), Err(BackupError::TooNew)));
    assert!(dir.path().join("books/conte.epub").exists());
}

#[test]
fn the_zip_is_written_after_the_database_is_let_go() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let db = library(dir.path());
    let snapshot = snapshot_backup(&db, dir.path(), true, "1.0.0", 7).unwrap();
    // A word saved after the snapshot is not in the backup.
    db.save_term(&NewTerm {
        language_code: "fr".into(),
        text: "chien".into(),
        lemma: None,
        status: Status::Learning(1),
        translation: String::new(),
        parent_id: None,
        first_card: None,
    })
    .unwrap();
    drop(db);
    assert_eq!(snapshot.info().words, 1);
    let zip = out.path().join("later.zip");
    let info = snapshot.write(&zip).unwrap();
    assert_eq!(inspect_backup(&zip).unwrap(), info);
    assert!(!dir.path().join(SNAPSHOT_DIR).exists());
}

#[test]
fn a_book_deleted_before_the_zip_leaves_no_file_behind() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let db = library(dir.path());
    let snapshot = snapshot_backup(&db, dir.path(), true, "1.0.0", 7).unwrap();
    fs::remove_file(dir.path().join("books/conte.epub")).unwrap();
    let zip = out.path().join("broken.zip");
    assert!(snapshot.write(&zip).is_err());
    assert!(!zip.exists());
    assert!(!zip.with_extension("partial").exists());
    assert!(!dir.path().join(SNAPSHOT_DIR).exists());
}

/// Copies a backup, replacing its database with `database` and its schema
/// version with `schema_version`, as an app from an older version would have
/// written it.
fn rewrite_backup(from: &Path, to: &Path, database: &Path, schema_version: i64) {
    let mut source = ZipArchive::new(File::open(from).unwrap()).unwrap();
    let mut writer = ZipWriter::new(File::create(to).unwrap());
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        writer
            .start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        if name == MANIFEST {
            let mut json = String::new();
            entry.read_to_string(&mut json).unwrap();
            let json = json.replace(
                &format!("\"schema_version\": {SCHEMA_VERSION}"),
                &format!("\"schema_version\": {schema_version}"),
            );
            writer.write_all(json.as_bytes()).unwrap();
        } else if name == DATABASE {
            writer.write_all(&fs::read(database).unwrap()).unwrap();
        } else {
            io::copy(&mut entry, &mut writer).unwrap();
        }
    }
    writer.finish().unwrap();
}

#[test]
fn a_backup_from_before_sentence_cards_restores_one_card_per_word() {
    let (old, new, out) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let db = library(old.path());
    let zip = out.path().join("current.zip");
    create_backup(&db, old.path(), &zip, false, "1.0.0", 42).unwrap();

    // The database an app before sentence cards wrote, with words in context.
    let previous = out.path().join("previous.db");
    crate::db::migration_tests::write_database_at_previous_schema(&previous);
    let old_backup = out.path().join("previous.zip");
    rewrite_backup(&zip, &old_backup, &previous, 20);
    assert_eq!(inspect_backup(&old_backup).unwrap().schema_version, 20);

    let restored = restore(&old_backup, new.path());
    let cards = |text: &str| {
        let id = restored.find_term("fr", text).unwrap().unwrap().id;
        restored.cards_for_term(id).unwrap()
    };
    // Each word with a sentence or notes has exactly one card with its context.
    let homme = cards("homme");
    assert_eq!(homme.len(), 1);
    assert_eq!(homme[0].fields.sentence, "L’Homme s’arrêta.");
    assert_eq!(homme[0].fields.meaning, "man");
    assert_eq!(cards("lit").len(), 1);
    assert_eq!(cards("lit")[0].fields.notes, "a bed");
    assert_eq!(cards("chien").len(), 1);
    // A word without context gets none. A word with an Anki note has its
    // card made, and its link is moved to that card by the next migration.
    assert!(cards("oiseau").is_empty());
    assert_eq!(cards("chat").len(), 1);
    let chat = restored.find_term("fr", "chat").unwrap().unwrap().id;
    assert_eq!(restored.anki_link(chat).unwrap().unwrap().note_id, 555);
}

#[test]
fn a_backup_that_unpacks_to_more_than_the_limit_is_refused_and_cleaned_up() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let db = library(dir.path());
    let zip = out.path().join("allreads.zip");
    create_backup(&db, dir.path(), &zip, true, "1.0.0", 42).unwrap();
    // The database alone is far bigger than 1 KB.
    let result = prepare_restore_with_limit(&zip, dir.path(), 1024);
    assert!(matches!(result, Err(BackupError::NotABackup(_))));
    assert!(!dir.path().join(WORK_DIR).exists());
}
