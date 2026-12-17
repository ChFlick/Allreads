# Plan 008: Settings to show, hide and place each sentence button

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat ffcec4f..HEAD -- crates/core/src/db/preferences.rs crates/ffi/src/records.rs android/app/src/main/java/io/github/chflick/allreads/data/SettingsStore.kt android/app/src/main/java/io/github/chflick/allreads/ui/settings/SettingsScreen.kt android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt`
> `ReaderScreen.kt` drift from plans 006/007 is expected. Other drift: compare
> the excerpts and STOP on a mismatch.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: LOW
- **Depends on**: 007 (needs `SpeakButton`/`TranslateButton` as separate composables, play-left/translate-right default)
- **Category**: feature
- **Planned at**: commit `ffcec4f`, 2026-12-17

## Why this matters

Some readers never use read-aloud, others never translate whole sentences; for them a button on every sentence is wasted width. Others prefer both on one side (e.g. right-handed thumb reach). A setting per button — **Off / Left / Right** — covers all of these.

## Current state

Settings are a Kotlin `data class AppSettings` (`android/.../data/SettingsStore.kt:101`) that is stored **in the Rust core's database** as a `Preferences` record:

- Core: `crates/core/src/db/preferences.rs` — `pub struct Preferences` (fields e.g. `:36` `pub speak_on_tap: bool`, `:42` `pub double_tap_raises: bool`), `impl Default for Preferences` (`:110-162`), stored as JSON under one key; unknown/missing fields must fall back to defaults (check the struct's serde attributes — e.g. `#[serde(default)]` — and follow the same pattern for the new fields).
- FFI: `crates/ffi/src/records.rs` — `AppPreferences` record (`:413` `pub double_tap_raises: bool`) and two `From` conversions (`:493`, `:541`).
- Kotlin: `SettingsStore.kt` — `AppSettings` fields (`:123` `val doubleTapRaises: Boolean = true`), the one-time migration from old SharedPreferences (`:271`, `prefs.getBoolean("double_tap_raises", ...)`; new settings don't need a migration entry), `AppSettings.toPreferences()` (`:280+`) and `toAppSettings()`. Enum settings are stored by `.name` (e.g. `readingFont = readingFont.name`) and parsed back with a fallback.
- Test: `android/app/src/test/.../SettingsMappingTest.kt` `everySettingSurvivesTheDatabase` sets every field to a non-default value and checks the round trip.
- Settings UI: `ui/settings/SettingsScreen.kt` — the reader/text section has `ChoiceChips(choices = ReaderPage.entries, ...)` (`:364-369`) and `SwitchSetting(... doubleTapRaises ...)` (`:371-376`). This section is also shown inside the reader's "Text and page" sheet (`ReaderScreen.kt:287-291`, `textSettings()`), so new options appear in both places automatically — confirm that.
- Strings: `android/app/src/main/res/values/strings.xml` (English only; there is no translated `values-xx`).

After plan 007, `SentenceRow` renders `SpeakButton` left of the text column and `TranslateButton` right of it.

## Commands you'll need

```bash
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --workspace
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon
```

## Scope

**In scope**:
- Two new preferences: `speak_button` and `translate_button`, each a string `"Left" | "Right" | "Off"`; defaults `"Left"` and `"Right"`.
- Core struct + default + a core test that old JSON without these fields loads with the defaults.
- FFI record + conversions.
- Kotlin: `enum class ButtonPlace { Left, Right, Off }`, two `AppSettings` fields, mapping both ways, `SettingsMappingTest` extended.
- Settings UI: two labelled `ChoiceChips` rows ("Read-aloud button", "Translate button") in the reader section next to "Double tap to raise".
- `SentenceRow`: place each button per setting; both on the same side → render them next to each other in the order play, translate.
- `docs/SYSTEMS.md` only if it documents reader settings (grep first).

**Out of scope** — do NOT touch:
- Listening bar, word drawer buttons, any other setting.
- A database migration: preferences are a JSON blob; serde defaults handle old data.

## Git workflow

- Branch: `advisor/008-sentence-button-settings` from `main` (after 007).
- Commits: `feat(core): sentence button placement preferences`, then `feat(android): settings to show and place the sentence buttons`.

## Steps

### Step 1: Core preferences

Add to `Preferences` (with a doc comment each, same style as neighbours):

```rust
/// Where the read-aloud button sits next to each sentence: `Left`, `Right` or `Off`.
pub speak_button: String,
/// Where the translate button sits: `Left`, `Right` or `Off`.
pub translate_button: String,
```

Defaults `"Left".into()` and `"Right".into()`. Make sure missing fields deserialize to these defaults the same way other recently added fields do (look at how e.g. `listen_twice` or `speech_engine` is handled — container-level `#[serde(default)]` or per-field). Add a test in the same file's test module: JSON from before (take an existing test's JSON or serialize `Preferences::default()`, remove the two keys) loads with `speak_button == "Left"` and `translate_button == "Right"`.

**Verify**: `cargo test -p allreads-core preferences` → the new test passes; `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` clean.

### Step 2: FFI

Add both `String` fields to `AppPreferences` in `crates/ffi/src/records.rs` and to both `From` impls.

**Verify**: `cargo test --workspace` passes.

### Step 3: Kotlin settings

- In `SettingsStore.kt`: `enum class ButtonPlace { Left, Right, Off }`; `val speakButton: ButtonPlace = ButtonPlace.Left`, `val translateButton: ButtonPlace = ButtonPlace.Right`; map in `toPreferences()` (`.name`) and `toAppSettings()` (parse by name, fallback to the default — reuse the same helper the other enums use).
- `SettingsMappingTest.everySettingSurvivesTheDatabase`: set `speakButton = ButtonPlace.Off, translateButton = ButtonPlace.Left`.

**Verify**: `cd android && ./gradlew testDebugUnitTest --no-daemon` → BUILD SUCCESSFUL (this regenerates the bindings from the host Rust build).

### Step 4: Settings UI

In `SettingsScreen.kt`, right before the double-tap `SwitchSetting`, add for each button a `Text(label, style = labelLarge)` + `ChoiceChips(choices = ButtonPlace.entries, selected = ..., label = { ... }, onSelect = { place -> services.settings.update { it.copy(speakButton = place) } })`. New strings in `values/strings.xml`: `read_aloud_button` "Read-aloud button", `translate_button` "Translate button", `button_left` "Left", `button_right` "Right", `button_off` "Off".

**Verify**: compiles; `lintDebug` reports no unused/missing strings.

### Step 5: Reader

`SentenceRow` gets `speakPlace: ButtonPlace, translatePlace: ButtonPlace` (passed from `ReaderContent` via `settings`). Layout:

```
Row {
    if (speakPlace == Left) SpeakButton(...)
    if (translatePlace == Left) TranslateButton(...)
    Column(weight(1f)) { ... }
    if (speakPlace == Right) SpeakButton(...)
    if (translatePlace == Right) TranslateButton(...)
}
```

Margins: if nothing is on a side, that side needs its own padding so text doesn't touch the screen edge — add `Modifier.padding(start = 16.dp)` / `end = 16.dp` on the text column when that side is empty (tune to match plan 007's look). The listening bar (drawn left of the text) needs ≥ 8 dp free on the left; check it with play set to Off.

When translate is **Off**, a sentence can still be translated? No — then there is no way to open the translation panel from the sentence. That's the user's explicit choice; keep it. But an already-open translation (state restored) must still be closable: if translate is Off and `translation != null`, show the translate button anyway (on the right) so the panel can be closed.

Add Paparazzi screenshots in `Screenshots.kt` (copy `reader()`): `readerButtonsRight` (both Right) and `readerButtonsOff` (both Off).

**Verify**: `cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon` → BUILD SUCCESSFUL; record screenshots and look at the two new ones.

## Test plan

- Core: old preferences JSON loads with the defaults (step 1).
- Kotlin: `SettingsMappingTest` round-trips the new fields (step 3).
- Screenshots: default, both-right, both-off.
- **Phone check (for the user)**: change each setting in Settings and in the reader's "Text and page" sheet; the reader updates at once; after an app update, existing users see play-left/translate-right.

## Done criteria

- [ ] Two preferences in core/FFI/Kotlin with defaults Left/Right; old data loads.
- [ ] Settings UI shows both choices; the reader follows them.
- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test --workspace`, Gradle tests + lint pass.
- [ ] Status row updated in `plans/README.md`.

## STOP conditions

- `Preferences` deserialization is strict (no serde default) and old JSON would fail or reset all settings — report before changing the loading strategy.
- The reader-settings section turns out not to be shared with the reader's text sheet and adding it there needs more than one call.

## Maintenance notes

- If the app ever gets translations, the five new strings need them.
