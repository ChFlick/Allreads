//! Backups: one zip with the reader's words, books and settings, to move
//! to a new phone or another build of the app.
//!
//! The zip holds `backup.json` (what is inside), `allreads.db` (a snapshot
//! of the database) and, unless left out, `books/` and `covers/`. Offline
//! dictionaries and book lists are not included: they can be downloaded
//! again. API keys are never in the database, so never in a backup.
//!
//! Paths to books and covers are stored in the snapshot relative to the data
//! folder (`@data/books/…`), as the folder differs between phones and builds
//! (the preview build has its own). A restore makes them absolute again.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::db::{Database, DbError, SCHEMA_VERSION};

/// The version of the backup layout. Restore refuses newer ones.
pub const FORMAT: u32 = 1;

const MANIFEST: &str = "backup.json";
const DATABASE: &str = "allreads.db";
/// Stands for the data folder in a backup's paths.
const DATA_MARK: &str = "@data/";
/// Folders inside the data folder that a backup carries.
const FOLDERS: [&str; 2] = ["books", "covers"];
/// Where a restore is unpacked.
const WORK_DIR: &str = "backup-work";
/// Where the current data waits while a restore swaps it out.
const OLD_DIR: &str = "backup-old";

/// Largest backup we unpack. A big library with covers is a few hundred MB.
const MAX_RESTORE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Most files a backup may hold (books and covers).
const MAX_RESTORE_ENTRIES: usize = 100_000;
/// Largest `backup.json`.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// What is in a backup, from its `backup.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    pub format: u32,
    /// The app version that made it.
    pub app_version: String,
    /// When it was made (Unix milliseconds).
    pub created_at: i64,
    pub schema_version: i64,
    pub books: u32,
    pub words: u32,
    /// False when it was made without book files (and so without books).
    pub includes_books: bool,
}

/// Why a backup could not be made or restored.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("not an Allreads backup: {0}")]
    NotABackup(String),
    #[error("this backup was made by a newer version of Allreads; update the app first")]
    TooNew,
}

impl From<serde_json::Error> for BackupError {
    fn from(error: serde_json::Error) -> Self {
        BackupError::NotABackup(error.to_string())
    }
}

/// Where a backup's database snapshot is made (apart from [`WORK_DIR`], so a
/// restore cannot remove it while the zip is written).
const SNAPSHOT_DIR: &str = "backup-snapshot";

/// Writes a backup of `db` and the files in `data_dir` to `out`.
///
/// Without `include_books` the backup holds no books at all (their rows go
/// with their files), only words, settings and the rest. This is
/// [`snapshot_backup`] followed by [`BackupSnapshot::write`]; callers that
/// share the database should hold it only for the first.
///
/// # Errors
/// Returns an error if the snapshot or the zip cannot be written; `out` is
/// then left unwritten.
pub fn create_backup(
    db: &Database,
    data_dir: &Path,
    out: &Path,
    include_books: bool,
    app_version: &str,
    now_ms: i64,
) -> Result<BackupInfo, BackupError> {
    snapshot_backup(db, data_dir, include_books, app_version, now_ms)?.write(out)
}

/// A snapshot of the database, ready to be zipped with the files it names.
/// It needs no database, so the zip can be written without holding one.
/// Its folder is removed when it is dropped.
#[derive(Debug)]
pub struct BackupSnapshot {
    folder: PathBuf,
    info: BackupInfo,
    /// The book and cover files to carry: name in the zip, file on disk.
    files: Vec<(String, PathBuf)>,
}

impl Drop for BackupSnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Takes the snapshot for a backup: the quick part that needs the database.
///
/// # Errors
/// Returns an error if the snapshot cannot be made.
pub fn snapshot_backup(
    db: &Database,
    data_dir: &Path,
    include_books: bool,
    app_version: &str,
    now_ms: i64,
) -> Result<BackupSnapshot, BackupError> {
    let folder = fresh_dir(&data_dir.join(SNAPSHOT_DIR))?;
    // Made now, so the folder goes away on an early return.
    let mut snapshot = BackupSnapshot {
        folder,
        info: BackupInfo {
            format: FORMAT,
            app_version: app_version.to_string(),
            created_at: now_ms,
            schema_version: db.schema_version()?,
            books: 0,
            words: 0,
            includes_books: include_books,
        },
        files: Vec::new(),
    };
    let path = snapshot.folder.join(DATABASE);
    db.conn()
        .execute("VACUUM INTO ?1", [path.to_string_lossy()])?;

    // Trim the snapshot and make its paths relative; note the files to carry.
    let conn = Connection::open(&path)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // Parsed chapters are rebuilt when a book opens.
    conn.execute("DELETE FROM chapter_cache", [])?;
    if !include_books {
        conn.execute("DELETE FROM book", [])?;
    }
    let rows: Vec<(i64, String, Option<String>)> = conn
        .prepare("SELECT id, file_path, cover_path FROM book")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, file, cover) in rows {
        let file = carry(data_dir, &file, &mut snapshot.files);
        let cover = cover.map(|cover| carry(data_dir, &cover, &mut snapshot.files));
        conn.execute(
            "UPDATE book SET file_path = ?1, cover_path = ?2 WHERE id = ?3",
            rusqlite::params![file, cover, id],
        )?;
    }
    let count =
        |sql: &str| -> Result<u32, rusqlite::Error> { conn.query_row(sql, [], |row| row.get(0)) };
    snapshot.info.books = count("SELECT COUNT(*) FROM book")?;
    snapshot.info.words = count("SELECT COUNT(*) FROM term")?;
    conn.execute("VACUUM", [])?;
    Ok(snapshot)
}

impl BackupSnapshot {
    /// What the backup will hold.
    #[must_use]
    pub fn info(&self) -> &BackupInfo {
        &self.info
    }

    /// Zips the snapshot and its files into `out`: the slow part, which
    /// needs no database.
    ///
    /// # Errors
    /// Returns an error if the zip cannot be written (for example a book was
    /// deleted meanwhile); `out` is then left unwritten.
    pub fn write(self, out: &Path) -> Result<BackupInfo, BackupError> {
        let partial = out.with_extension("partial");
        let result = self.write_zip(&partial).and_then(|()| {
            fs::rename(&partial, out)?;
            Ok(())
        });
        if result.is_err() {
            let _ = fs::remove_file(&partial);
            let _ = fs::remove_file(out);
        }
        result.map(|()| self.info.clone())
    }

    fn write_zip(&self, partial: &Path) -> Result<(), BackupError> {
        let mut zip = ZipWriter::new(File::create(partial)?);
        let options = SimpleFileOptions::default();
        zip.start_file(MANIFEST, options)?;
        zip.write_all(serde_json::to_string_pretty(&self.info)?.as_bytes())?;
        let database = (DATABASE.to_string(), self.folder.join(DATABASE));
        for (name, path) in std::iter::once(&database).chain(&self.files) {
            zip.start_file(name.as_str(), options)?;
            io::copy(&mut File::open(path)?, &mut zip)?;
        }
        zip.finish()?.sync_all()?;
        Ok(())
    }
}

/// The path to store for `path`: relative to the data folder when it is in
/// one of the carried folders and exists (it is then added to `files`),
/// otherwise unchanged.
fn carry(data_dir: &Path, path: &str, files: &mut Vec<(String, PathBuf)>) -> String {
    let full = PathBuf::from(path);
    let Some(relative) = relative_to(data_dir, &full) else {
        return path.to_string();
    };
    if !full.is_file() || !FOLDERS.iter().any(|folder| relative.starts_with(folder)) {
        return path.to_string();
    }
    let name = relative.to_string_lossy().replace('\\', "/");
    if !files.iter().any(|(known, _)| *known == name) {
        files.push((name.clone(), full));
    }
    format!("{DATA_MARK}{name}")
}

/// `path` relative to `data_dir`, comparing as given and as resolved
/// (Android's data folder has two names: `/data/user/0/…` and `/data/data/…`).
fn relative_to(data_dir: &Path, path: &Path) -> Option<PathBuf> {
    if let Ok(relative) = path.strip_prefix(data_dir) {
        return Some(relative.to_path_buf());
    }
    let (dir, file) = (data_dir.canonicalize().ok()?, path.canonicalize().ok()?);
    file.strip_prefix(dir).ok().map(Path::to_path_buf)
}

/// Reads what a backup holds, without unpacking it.
///
/// # Errors
/// Returns `NotABackup` for another kind of file and `TooNew` for a backup
/// this version cannot restore.
pub fn inspect_backup(path: &Path) -> Result<BackupInfo, BackupError> {
    let mut zip =
        ZipArchive::new(File::open(path)?).map_err(|e| BackupError::NotABackup(e.to_string()))?;
    let info = read_manifest(&mut zip)?;
    if zip.by_name(DATABASE).is_err() {
        return Err(BackupError::NotABackup("no database inside".into()));
    }
    Ok(info)
}

fn read_manifest(zip: &mut ZipArchive<File>) -> Result<BackupInfo, BackupError> {
    let mut text = String::new();
    zip.by_name(MANIFEST)
        .map_err(|_| BackupError::NotABackup(format!("no {MANIFEST} inside")))?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(BackupError::NotABackup("backup.json is too large".into()));
    }
    let info: BackupInfo = serde_json::from_str(&text)?;
    if info.format > FORMAT || info.schema_version > SCHEMA_VERSION {
        return Err(BackupError::TooNew);
    }
    Ok(info)
}

/// A backup unpacked and checked, ready to replace the current data.
#[derive(Debug)]
pub struct PreparedRestore {
    dir: PathBuf,
    pub info: BackupInfo,
}

/// Unpacks the backup at `path` next to the current data and checks it: the
/// database opens, migrates to this version and passes `SQLite`'s integrity
/// check, and its paths are made absolute for `data_dir`. Nothing current is
/// touched yet; [`finish_restore`] swaps it in.
///
/// # Errors
/// Returns `NotABackup`, `TooNew`, or a file or database error; the unpacked
/// files are then removed.
pub fn prepare_restore(path: &Path, data_dir: &Path) -> Result<PreparedRestore, BackupError> {
    prepare_restore_with_limit(path, data_dir, MAX_RESTORE_BYTES)
}

fn prepare_restore_with_limit(
    path: &Path,
    data_dir: &Path,
    max_bytes: u64,
) -> Result<PreparedRestore, BackupError> {
    let dir = fresh_dir(&data_dir.join(WORK_DIR))?;
    match unpack(path, data_dir, &dir, max_bytes) {
        Ok(info) => Ok(PreparedRestore { dir, info }),
        Err(error) => {
            let _ = fs::remove_dir_all(&dir);
            Err(error)
        }
    }
}

fn unpack(
    path: &Path,
    data_dir: &Path,
    dir: &Path,
    max_bytes: u64,
) -> Result<BackupInfo, BackupError> {
    let mut zip =
        ZipArchive::new(File::open(path)?).map_err(|e| BackupError::NotABackup(e.to_string()))?;
    if zip.len() > MAX_RESTORE_ENTRIES {
        return Err(BackupError::NotABackup("too many files".into()));
    }
    let info = read_manifest(&mut zip)?;
    for folder in FOLDERS {
        fs::create_dir_all(dir.join(folder))?;
    }
    let mut unpacked: u64 = 0;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        // Only known names, and never a path out of the folder ("../").
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let wanted = name == Path::new(DATABASE)
            || FOLDERS
                .iter()
                .any(|folder| name.starts_with(folder) && name.components().count() > 1);
        if !wanted {
            continue;
        }
        let target = dir.join(&name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // One byte more than allowed, so going over the limit shows.
        let room = max_bytes - unpacked + 1;
        unpacked += io::copy(&mut (&mut entry).take(room), &mut File::create(target)?)?;
        if unpacked > max_bytes {
            return Err(BackupError::NotABackup(
                "the backup unpacks to more than 4 GB".into(),
            ));
        }
    }

    let database = dir.join(DATABASE);
    if !database.is_file() {
        return Err(BackupError::NotABackup("no database inside".into()));
    }
    {
        let conn = Connection::open(&database)?;
        let check: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(BackupError::NotABackup(format!(
                "damaged database: {check}"
            )));
        }
        let mut base = data_dir.to_string_lossy().into_owned();
        if !base.ends_with('/') {
            base.push('/');
        }
        let mark_len = i64::try_from(DATA_MARK.len()).unwrap_or(6);
        for column in ["file_path", "cover_path"] {
            conn.execute(
                &format!(
                    "UPDATE book SET {column} = ?1 || substr({column}, ?2 + 1)
                     WHERE {column} LIKE ?3"
                ),
                rusqlite::params![base, mark_len, format!("{DATA_MARK}%")],
            )?;
        }
    }
    // Brings an older backup up to this version's schema.
    Database::open(&database)?;
    Ok(info)
}

/// Replaces the database and book files in `data_dir` with the prepared
/// backup. Close the database first and open it again after.
///
/// If a step fails, the current data is put back as it was.
///
/// # Errors
/// Returns a file error if the files cannot be moved.
pub fn finish_restore(
    prepared: PreparedRestore,
    data_dir: &Path,
) -> Result<BackupInfo, BackupError> {
    let old = fresh_dir(&data_dir.join(OLD_DIR))?;
    let names: Vec<&str> = std::iter::once(DATABASE).chain(FOLDERS).collect();
    let journals = ["allreads.db-wal", "allreads.db-shm", "allreads.db-journal"];

    let mut moved: Vec<&str> = Vec::new();
    let swap = (|| -> io::Result<()> {
        for name in names.iter().chain(&journals) {
            let current = data_dir.join(name);
            if current.exists() {
                fs::rename(&current, old.join(name))?;
                moved.push(name);
            }
        }
        for name in &names {
            fs::rename(prepared.dir.join(name), data_dir.join(name))?;
        }
        Ok(())
    })();

    if let Err(error) = swap {
        // Put back what was there, and take out what came from the backup.
        let mut put_back = true;
        for name in names.iter().chain(&journals) {
            let target = data_dir.join(name);
            if moved.contains(name) {
                let _ = remove_any(&target);
                put_back &= fs::rename(old.join(name), &target).is_ok();
            } else if names.contains(name) && target.exists() && !prepared.dir.join(name).exists() {
                let _ = remove_any(&target);
            }
        }
        let _ = fs::remove_dir_all(&prepared.dir);
        // Anything that could not be put back stays in `old` rather than being lost.
        if put_back {
            let _ = fs::remove_dir_all(&old);
        }
        return Err(error.into());
    }
    let _ = fs::remove_dir_all(&prepared.dir);
    let _ = fs::remove_dir_all(&old);
    Ok(prepared.info)
}

fn remove_any(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// An empty folder at `path`, left over contents removed.
fn fresh_dir(path: &Path) -> io::Result<PathBuf> {
    if path.exists() {
        remove_any(path)?;
    }
    fs::create_dir_all(path)?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests;
