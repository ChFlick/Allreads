# Plan 004: Backups, Anki decks and voice replies can't fill the phone's storage or memory

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat f1a2ec2..HEAD -- crates/core/src/backup.rs crates/core/src/backup crates/core/src/apkg.rs crates/core/src/speech/mod.rs`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: security / robustness
- **Planned at**: commit `f1a2ec2`, 2026-12-15

## Why this matters

Three places in the Rust core (`crates/core`) read data of unknown size with no limit:

1. **Restoring a backup** unpacks every wanted zip entry with `io::copy`, with no cap on entry size, total size or entry count. A damaged or crafted backup (a "zip bomb") can fill the phone's storage before any check runs.
2. **Importing an Anki `.apkg`** decompresses the collection database fully into memory (`read_to_end` into a `Vec`). A file with a huge compression ratio runs the app out of memory.
3. **Voice-service replies** are read with `as_reader().read_to_end(...)`. In ureq 3 (locked at 3.5.2) `as_reader()` does not apply the default body-size limit that `read_to_string()` / `read_to_vec()` use, so a misbehaving voice server can stream an unbounded body into memory for up to the 60-second timeout.

Generous caps cost nothing for real files and turn these failures into clear errors.

## Current state

`crates/core/src/backup.rs` — in-app backup/restore. Constants at the top (`:26-37`) include `MANIFEST = "backup.json"`, `DATABASE = "allreads.db"`, `FOLDERS = ["books", "covers"]`. Error type `BackupError` (`:56`) has a variant `NotABackup(String)` and `Io(#[from] io::Error)`.

`backup.rs:261-265` (manifest, no size cap):

```rust
fn read_manifest(zip: &mut ZipArchive<File>) -> Result<BackupInfo, BackupError> {
    let mut text = String::new();
    zip.by_name(MANIFEST)
        .map_err(|_| BackupError::NotABackup(format!("no {MANIFEST} inside")))?
        .read_to_string(&mut text)?;
```

`backup.rs:306-327` (unpack loop):

```rust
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
    io::copy(&mut entry, &mut File::create(target)?)?;
}
```

Tests: `crates/core/src/backup/tests.rs` (helpers `library(dir)` and `restore(backup, dir)`).

`crates/core/src/apkg.rs:56-66` — error type `ApkgError` (`:21`) has `Invalid(String)`:

```rust
let mut entry = archive.by_name(name)?;
let mut bytes = Vec::new();
if name.ends_with('b') {
    // Newest format: the database is zstd-compressed.
    ruzstd::decoding::StreamingDecoder::new(&mut entry)
        .map_err(|e| ApkgError::Invalid(e.to_string()))?
        .read_to_end(&mut bytes)?;
} else {
    entry.read_to_end(&mut bytes)?;
}
drop(entry);
```

Tests: `apkg.rs` `mod tests` at `:233` with a helper `zip_with(dir, entries)`.

`crates/core/src/speech/mod.rs:149-160` — `SpeechError` (`:34`) has `BadResponse(String)` and `Network(String)`:

```rust
pub(crate) fn read(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, Vec<u8>), SpeechError> {
    let mut response = response.map_err(|e| SpeechError::Network(e.to_string()))?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| SpeechError::Network(e.to_string()))?;
    Ok((status, bytes))
}
```

Tests: `speech/mod.rs` `mod tests` at `:252` uses a local mock server (`crate::translate::mock_server::{serve, serve_once}`).

Conventions (`CLAUDE.md`): idiomatic, plain Rust; named constants with a doc comment saying why the number was chosen; tests next to the code. The owner is learning Rust, so keep it simple — `Read::take` is the tool here.

## Commands you will need

| Purpose | Command | Expected on success |
|---|---|---|
| Format | `cargo fmt --all -- --check` | exit 0 |
| Lint | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Tests | `cargo test --workspace` | all ok |
| Focused | `cargo test -p allreads-core backup apkg speech` | all ok |

## Scope

**In scope**: `crates/core/src/backup.rs`, `crates/core/src/backup/tests.rs`, `crates/core/src/apkg.rs`, `crates/core/src/speech/mod.rs`.

**Out of scope**: dictionary and book-list installs (`dictionary/install.rs`, `catalog/install.rs`) — they verify a SHA-256 from the manifest, so their input is trusted. Any change to what a backup contains, or to error types' public variants (add none; reuse the existing ones).

## Git workflow

- Branch: `advisor/004-bound-unpacked-sizes`
- Commit: `fix(core): limit the size of unpacked backups, Anki decks and voice replies`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Cap the backup restore

In `backup.rs` add constants:

```rust
/// Largest backup we unpack. A big library with covers is a few hundred MB.
const MAX_RESTORE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Most files a backup may hold (books and covers).
const MAX_RESTORE_ENTRIES: usize = 100_000;
/// Largest `backup.json`.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
```

- In `read_manifest`, read through `.take(MAX_MANIFEST_BYTES + 1)` and return `BackupError::NotABackup("backup.json is too large".into())` if more than `MAX_MANIFEST_BYTES` bytes were read.
- In the unpack function, before the loop: if `zip.len() > MAX_RESTORE_ENTRIES` return `NotABackup("too many files")`. Keep a running `let mut unpacked: u64 = 0;`. Replace `io::copy(&mut entry, ...)` with copying from `(&mut entry).take(MAX_RESTORE_BYTES - unpacked + 1)`, add the copied byte count to `unpacked`, and if `unpacked > MAX_RESTORE_BYTES` return `NotABackup("the backup unpacks to more than 4 GB")`. The existing error path already removes the work dir (`prepare_restore` at `:288` matches on `unpack(...)`); confirm that by reading it.

**Verify**: `cargo test -p allreads-core backup` → all pass.

### Step 2: Cap the `.apkg` collection

In `apkg.rs` add `const MAX_COLLECTION_BYTES: u64 = 1024 * 1024 * 1024;` (doc: a large Anki collection is a few hundred MB). In both branches read through `.take(MAX_COLLECTION_BYTES + 1)` (for zstd, call `.take` on the `StreamingDecoder`), and if `bytes.len() as u64 > MAX_COLLECTION_BYTES` return `ApkgError::Invalid("the deck's database is too large".into())`.

**Verify**: `cargo test -p allreads-core apkg` → all pass.

### Step 3: Cap voice replies

In `speech/mod.rs` add `const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;` (doc: a long sentence is well under 5 MB of audio). In `read()`, read through `.as_reader().take(MAX_AUDIO_BYTES + 1)`; if more than `MAX_AUDIO_BYTES` were read, return `SpeechError::BadResponse("the audio is too large".into())`.

**Verify**: `cargo test -p allreads-core speech` → all pass.

## Test plan

Write the over-limit tests against smaller limits by making each limit a parameter of a private inner function, e.g. `fn unpack_with_limit(..., max_bytes: u64)` called by the public path with the constant. Tests:
- `backup/tests.rs`: a zip with a `backup.json` and an `allreads.db` entry larger than a test limit of 1 KB → `prepare_restore`-equivalent returns `NotABackup`, and the work dir (`data_dir.join("backup-work")`) does not exist afterwards. Pattern: existing tests in that file.
- `apkg.rs` tests: a deck whose `collection.anki2` entry exceeds a small test limit → `ApkgError::Invalid`. Pattern: the existing `zip_with` tests.
- `speech/mod.rs` tests: a mock server reply larger than a small test limit → `SpeechError::BadResponse`. Pattern: existing `serve_once` tests.
- All existing tests still pass (real-size files are far below the limits).

## Done criteria

- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace` all exit 0
- [ ] 3 new tests exist (one per area) and pass
- [ ] `grep -n "io::copy(&mut entry" crates/core/src/backup.rs` → no output
- [ ] `grep -n "as_reader()" crates/core/src/speech/mod.rs` → the only match is followed by `.take(`
- [ ] `git status --short` lists only in-scope files (and `plans/README.md`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- `prepare_restore` does not clean up its work dir on an `unpack` error — report it rather than restructuring restore.
- `ruzstd::StreamingDecoder` does not implement `Read` in the locked version.
- Any existing test needs its fixture changed to pass.

## Maintenance notes

- If a backup ever carries dictionaries or audio, revisit `MAX_RESTORE_BYTES`.
- Reviewers: check the `+ 1` in each `take` — without it, a file of exactly the limit and a larger file are indistinguishable.
