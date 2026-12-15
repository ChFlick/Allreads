# Plan 002: One panic in the Rust core no longer breaks the app until it is restarted

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat f1a2ec2..HEAD -- crates/ffi/src`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `f1a2ec2`, 2026-12-15

## Why this matters

Allreads is an Android app with a Rust core (`crates/core`) exposed through UniFFI wrappers (`crates/ffi`). The FFI `App` object keeps its state behind `std::sync::Mutex`es: the SQLite database, open dictionaries, open books, caches. UniFFI turns a Rust panic into an error for Kotlin, but if the panic happened while a mutex guard was held, the mutex is **poisoned**. Every later `lock()` then fails, and the code maps that to a permanent "a lock is poisoned after an earlier crash" error. One rare panic (say, in a malformed EPUB) makes every database call fail until the user kills the app — the whole app looks broken.

The data behind these locks stays consistent after a panic: rusqlite transactions roll back when dropped during unwinding, and the other mutexes hold caches. So it is safe to recover the guard and carry on. After this plan, a panic fails only the one call that panicked.

## Current state

Files:
- `crates/ffi/src/app.rs` — the `App` struct and most FFI methods (3,688 lines). Lock sites at lines 100, 133, 242, 278, 504, 1727, 1745, 1908, 3502, 3512.
- `crates/ffi/src/arrange.rs` (lines 175, 288), `crates/ffi/src/backup.rs` (82, 83, 85), `crates/ffi/src/catalog.rs` (19, 95, 170, 188), `crates/ffi/src/vocab_check.rs` (101, 113, 126, 135, 216, 265) — more lock sites.
- `crates/ffi/src/error.rs:255-260` — the error helper:

```rust
/// The error for a lock left poisoned by an earlier panic.
pub(crate) fn poisoned() -> AllreadsError {
    AllreadsError::Database {
        reason: "a lock is poisoned after an earlier crash".into(),
    }
}
```

`crates/ffi/src/app.rs:96-101`:

```rust
pub(crate) fn db(&self) -> Result<MutexGuard<'_, Database>, AllreadsError> {
    if self.needs_restart.load(Ordering::SeqCst) {
        return Err(AllreadsError::RestartNeeded);
    }
    self.db.lock().map_err(|_| poisoned())
}
```

Typical other sites: `let mut open = self.dictionaries.lock().map_err(|_| poisoned())?;` (`app.rs:133`) and multi-line forms like `self.listed_words.lock().map_err(|_| crate::error::poisoned())?.insert(...)` (`app.rs:503-506`).

Find them all with: `grep -n "poisoned()" crates/ffi/src/*.rs`.

Leave `crates/ffi/src/explain.rs:325` and `:359` (`.lock().unwrap()`) alone: they are in test code for a listener.

Conventions (from `CLAUDE.md`): clear, idiomatic Rust; avoid unnecessary generics, macros and lifetimes. The project owner is learning Rust, so prefer a small, plainly named helper. Minimum Rust 1.91 (`Mutex::clear_poison` is stable since 1.77, fine).

## Commands you will need

| Purpose | Command | Expected on success |
|---|---|---|
| Format | `cargo fmt --all -- --check` | exit 0 |
| Lint | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Tests | `cargo test --workspace` | all `test result: ok` |
| FFI tests only | `cargo test -p allreads-ffi` | all pass |

## Scope

**In scope**:
- `crates/ffi/src/error.rs`
- `crates/ffi/src/app.rs`, `arrange.rs`, `backup.rs`, `catalog.rs`, `vocab_check.rs` — only the lock call sites

**Out of scope**:
- `crates/core` — no changes there.
- `needs_restart` / `AllreadsError::RestartNeeded` — a different, deliberate mechanism after restoring a backup.
- The Kotlin side.

## Git workflow

- Branch: `advisor/002-recover-poisoned-locks`
- Conventional commit, e.g. `fix(ffi): recover locks poisoned by a panic`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Add a helper that recovers a poisoned lock

In `crates/ffi/src/error.rs`, replace `poisoned()` with:

```rust
use std::sync::{Mutex, MutexGuard};

/// Locks `mutex`, recovering it if an earlier panic poisoned it. A panic
/// rolls back any open database transaction and the other locks only hold
/// caches, so the data behind the lock is still usable.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        mutex.clear_poison();
        poisoned.into_inner()
    })
}
```

(Merge the `use` into the existing imports at the top of the file.) Delete `poisoned()` once Step 2 has removed all callers.

**Verify**: `cargo build -p allreads-ffi` → compiles (warnings about the now-unused `poisoned` are fine until Step 2).

### Step 2: Use the helper at every lock site

Replace each `X.lock().map_err(|_| poisoned())?` / `X.lock().map_err(|_| crate::error::poisoned())?` with `lock(&X)` (import `crate::error::lock` where needed). Examples:

- `self.db.lock().map_err(|_| poisoned())` in `db()` → `Ok(lock(&self.db))`
- `let mut open = self.dictionaries.lock().map_err(|_| poisoned())?;` → `let mut open = lock(&self.dictionaries);`
- ```rust
  self.listed_words
      .lock()
      .map_err(|_| crate::error::poisoned())?
      .insert(language_code, listed);
  ```
  → `lock(&self.listed_words).insert(language_code, listed);`

Some functions may now never return `Err` from that line; keep their signatures as they are (other lines still return errors). If clippy reports `unnecessary_wraps` for a function, apply its suggestion only if the function is private; otherwise add nothing and report it.

**Verify**: `grep -rn "poisoned()" crates/ffi/src` → no output. `cargo clippy --all-targets -- -D warnings` → exit 0.

### Step 3: Add a regression test

In `crates/ffi/src/app.rs`'s `mod tests` (starts at line 2015; it has a helper `fn new_app(dir: &tempfile::TempDir) -> Arc<App>` at line 2029), add:

```rust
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
```

If `app.db` is not accessible from the test module (field privacy), STOP and report.

**Verify**: `cargo test -p allreads-ffi a_panic_while` → `1 passed`.

## Test plan

- The new test above (panic → poisoned → recovered).
- Full suite: `cargo test --workspace` → all pass.

## Done criteria

- [ ] `cargo fmt --all -- --check` exits 0
- [ ] `cargo clippy --all-targets -- -D warnings` exits 0
- [ ] `cargo test --workspace` exits 0, including the new test
- [ ] `grep -rn "poisoned()" crates/ffi/src` → no output
- [ ] `git status --short` lists only files under `crates/ffi/src` (and `plans/README.md`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- A lock site holds something other than the database or a cache (e.g. a half-written file handle where continuing would corrupt data) — report which one.
- The lock sites differ from the list above by more than a few lines' offset.
- The test cannot reach `app.db`.

## Maintenance notes

- New mutexes in `App` should use `lock(&...)` too; reviewers should reject new `.lock().unwrap()` in non-test code.
- The panic itself still surfaces to Kotlin as an error for that one call; finding the panic's cause is separate work.
