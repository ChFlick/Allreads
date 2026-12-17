# Plan 009: Tapping a word opens it without a noticeable wait

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat ffcec4f..HEAD -- android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderViewModel.kt`
> Drift in `ReaderScreen.kt` from plans 006–008 is expected (re-locate the
> tap handler by name). Any drift in `ReaderViewModel.kt` `select`/`open`:
> compare with the excerpts and STOP on a mismatch.

## Status

- **Priority**: P1 (the user's most noticeable complaint)
- **Effort**: M
- **Risk**: MED (touches the tap gesture and the drawer's loading order)
- **Depends on**: 006 (keeps its flash call in the new gesture code)
- **Category**: performance / UX
- **Planned at**: commit `ffcec4f`, 2026-12-17

## Why this matters

The user reports that tapping a word "takes a while" before the drawer shows, and it should feel seamless. Reading the code, the delay is a chain of waits, each small, that add up:

1. **Double-tap wait (~300 ms, on by default).** With "Double tap to raise" on (`AppSettings.doubleTapRaises = true` by default), `detectTapGestures(onDoubleTap = ...)` holds every single tap for the system double-tap timeout (`ViewConfiguration.doubleTapTimeout`, 300 ms) before calling `onTap`. This applies to **every** word, though a double tap only does something different for words whose level can be raised. For a new word, a double tap just opens the drawer (`raiseLevel` falls back to `select` when `raisedStatus(...)` is null, `ReaderViewModel.kt:797-801`).
2. **Lookups before the drawer appears.** `ReaderViewModel.open()` (`:440-479`) makes up to 4 Rust calls one after another, each hopping to `Dispatchers.IO` (`findTerm`, a second `findTerm` for the lemma, `cardsInSentence`, `markWord`). Only then is `selected` set and the drawer composed.
3. **The drawer's slide-in animation** (`ModalBottomSheet`). Plan 010 replaces the sheet. This plan leaves the animation alone.
4. **The meaning arrives later still.** After `selected` is set, `lookUpSelected` (offline dictionary) runs, then `more(language)` (phrase suggestions, 2 more Rust calls). Only after those does `translateSelected()` (DeepL, network) start. Phrase suggestions therefore delay the DeepL request for no reason.

## Current state

`ReaderScreen.kt`, `SentenceRow` tap handler (≈`:413-431` at ffcec4f; plan 006 adds `flashWord(it)` calls):

```kotlin
.pointerInput(row, doubleTapRaises) {
    fun wordAt(position: Offset): Int? =
        layout?.getOffsetForPosition(position)?.let { row.content.wordAt(it) }
    // With double tap on, a single tap waits a moment for a possible second one.
    detectTapGestures(
        onDoubleTap = if (doubleTapRaises) { { position -> wordAt(position)?.let { ...; onRaise(it) } } } else null,
        onTap = { position -> wordAt(position)?.let(onWord) },
    )
}
```

A second `pointerInput(row)` handles long-press-and-drag selection (`detectDragGesturesAfterLongPress`). Don't break it.

`ReaderViewModel.kt`:

```kotlin
fun raiseLevel(row: ReaderRow, tokenIndex: Int) {            // :787
    val token = row.content.tokens.getOrNull(tokenIndex) ?: return
    val phrase = row.content.phraseRange(tokenIndex)
    ...
    if (phrase == null && token.follows != null) { select(row, tokenIndex); return }
    val status = token.phrase?.status ?: token.status
    val raised = status?.let { raisedStatus(it) }           // uniffi.allreads_ffi.raisedStatus, a pure function
    if (raised == null) { select(row, tokenIndex); return }
    ...
```

```kotlin
private fun open(row, text, status, isPhrase, follows, more: suspend (String) -> Unit) {   // :437
    val language = _state.value.book?.languageCode ?: return
    selectJob?.cancel()
    selectJob = viewModelScope.launch {
        val saved = runCatching { repository.findTerm(language, text) }.getOrNull()
        val family = follows?.takeIf { saved == null }?.let { lemma -> runCatching { repository.findTerm(language, lemma) }.getOrNull() }
        val owner = saved ?: family
        val cards = owner?.let { runCatching { repository.cardsInSentence(it.id, row.sentence) }.getOrNull() }.orEmpty()
        val marks = runCatching { repository.markWord(language, row.sentence, text) }.getOrNull().orEmpty()
        val selected = SelectedWord(...)
        _state.update { it.copy(selected = selected) }
        if (services.settings.settings.value.speakOnTap) speakWord()
        lookUpSelected(language, text)
        more(language)
        val hasCardHere = cards.any { it.sentence.trim() == row.sentence.trim() }
        if (owner?.translation.isNullOrBlank() || (owner != null && !hasCardHere)) translateSelected()
    }
}
```

`Repository` wraps each Rust call in `withContext(Dispatchers.IO)` (`Repository.kt:378`). The Rust side keeps the database behind one `Mutex`, so running the calls in parallel would not help.

The drawer's draft is `remember(word.text) { WordDraft(word) }` (`WordSheet.kt:173`). It reads `word.saved` once when it is created, so `selected` must **not** be shown before `saved` is known. Showing it early would give a saved word an empty draft. This is why the plan keeps the lookups before the drawer shows and makes them faster, instead of showing the drawer first.

## Commands you'll need

```bash
cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --workspace   # only if step 4 changes Rust
cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings
```

## Scope

**In scope**:
- The tap gesture in `SentenceRow`: no double-tap wait for words a double tap can't raise.
- The order of work in `ReaderViewModel.open()`: phrase suggestions must not delay DeepL.
- Only if measurement shows it matters (step 4): one coarse Rust call that returns `saved`, `family`, `cards` and `marks` together.

**Out of scope**: do NOT touch
- The drawer's sheet type and animation (plan 010).
- `WordDraft`'s initialisation, and showing the drawer before `saved` is known.
- The meaning of double tap.

## Git workflow

- Branch: `advisor/009-faster-word-opening` from `main` (after 006, 007 and 008).
- Commits: `perf(android): open words without waiting for a double tap`, `perf(android): start the word's translation before phrase suggestions`, and if step 4 runs, `perf(core): one call for a tapped word's saved data`.

## Steps

### Step 1: Measure (temporary, not committed)

Add temporary timing logs with `android.os.SystemClock.elapsedRealtime()` at these points, and log only durations, never the word itself:
- (a) the pointer down;
- (b) `onWord` called;
- (c) `select()` entered;
- (d) `_state.update { selected = ... }`;
- (e) `lookUpSelected` done;
- (f) `translateSelected` started.

You can't run a phone here. Write down which steps are measurable on the JVM. `Repository` calls are; see `RustBridgeTest.kt` for how tests call the host build. Add a throwaway JVM test that saves ~5,000 terms and times `findTerm`, `cardsInSentence` and `markWord` over 100 calls each. Report the numbers, then **remove the logs and the throwaway test**.

**Verify**: you have per-call timings. If all three Rust calls together average < 15 ms on the JVM, skip step 4.

### Step 2: No double-tap wait for words a double tap can't raise

Replace `detectTapGestures` in the tap `pointerInput` with a hand-written loop using `awaitEachGesture`:

```kotlin
.pointerInput(row, doubleTapRaises) {
    fun wordAt(position: Offset): Int? = layout?.getOffsetForPosition(position)?.let { row.content.wordAt(it) }
    awaitEachGesture {
        awaitFirstDown()
        val up = waitForUpOrCancellation() ?: return@awaitEachGesture   // a scroll or drag took over
        val word = wordAt(up.position) ?: return@awaitEachGesture
        up.consume()
        if (!doubleTapRaises || !canRaise(row, word)) {
            flashWord(word); onWord(word)                                 // opens at once
            return@awaitEachGesture
        }
        val second = withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown() }
        if (second == null) {
            flashWord(word); onWord(word)
        } else {
            second.consume()
            waitForUpOrCancellation()?.consume()
            flashWord(word); haptics.performHapticFeedback(HapticFeedbackType.Confirm); onRaise(word)
        }
    }
}
```

Notes for the executor:
- `canRaise(row, token)` mirrors `raiseLevel`'s checks without side effects. Put it as an `internal fun` next to `raiseLevel` in `ReaderViewModel.kt` (or a top-level function in the same file) so both use the same rule:
  - `false` if the token is a form that follows its word (`phrase == null && token.follows != null`);
  - otherwise `raisedStatus(token.phrase?.status ?: token.status ?: return false) != null`.
  - Make `raiseLevel` call it.
- Check `raisedStatus`'s Rust definition and confirm it is a pure function without database access, so it is cheap on the main thread. If it touches the database, STOP.
- A second tap on a **different** word within the timeout should open the first word and then handle the new tap. Simplest: if `wordAt(second.position) != word`, call `onWord(word)` and let the next loop iteration handle the second tap. That iteration may miss it, because its down was already consumed. Accept that and note it in the report.
- Keep plan 006's `flashWord` calls.
- The long-press `pointerInput` stays unchanged. Check that a long press still starts a drag selection and does not also open the word. `waitForUpOrCancellation` returns the up only after the long press, so the up will open the word. `detectTapGestures` avoided this with its own long-press timeout. Handle it: if `up.uptimeMillis - down.uptimeMillis > viewConfiguration.longPressTimeoutMillis`, return without opening.

**Verify**: `cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon` passes. Add a JVM unit test for `canRaise` that checks:
- New → false;
- Learning(1) → true;
- WellKnown → false, as `raisedStatus` decides;
- a token with `follows` → false.

Build tokens the way the existing reader tests do; see `ReaderTextTest.kt`.

### Step 3: DeepL before phrase suggestions

In `open()`, start phrase suggestions in their own child coroutine so they don't hold back the translation:

```kotlin
_state.update { it.copy(selected = selected) }
if (speakOnTap) speakWord()
launch { more(language) }                  // child of selectJob: cancelled with it
lookUpSelected(language, text)
val hasCardHere = ...
if (...) translateSelected()
```

Keep `lookUpSelected` before `translateSelected`. The translation uses the dictionary's `commonForm`, and the local dictionary lookup is fast.

**Verify**: Gradle tests pass. Re-read `suggestPhrases`: its `_state.update` matches on `state.selected?.text == text`, so a late result for an older word is still ignored.

### Step 4 (only if step 1 says the lookups are slow): one coarse call

Add `App::word_details(language, text, follows: Option<String>, sentence) -> WordDetails { saved, family, cards, marks }` in the FFI crate, reusing the existing functions in one database lock. Add a Rust test. Add `Repository.wordDetails(...)` and use it in `open()`. This follows CLAUDE.md's "a few coarse calls that return plain records".

**Verify**: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test --workspace` pass, as do the Gradle tests.

## Test plan

- `canRaise` unit test (step 2).
- The existing tests and screenshots pass unchanged.
- **Phone check (for the user)**, with "Double tap to raise" left on:
  - tapping a new word opens the drawer with no pause;
  - double-tapping a learning word raises it and does not open the drawer;
  - a single tap on a learning word opens after a short wait. That wait is expected, and the flash from 006 shows the tap registered;
  - a long press and drag still selects a phrase without also opening a word;
  - scrolling the page never opens a word;
  - for an unsaved word, the DeepL meaning appears sooner than before.

## Done criteria

- [ ] Words that can't be raised open without the double-tap wait.
- [ ] Phrase suggestions no longer delay the DeepL request.
- [ ] Timing numbers reported; step 4 done or skipped with the numbers as the reason.
- [ ] Checks pass, temporary logs removed, and the status row updated in `plans/README.md`.

## STOP conditions

- `raisedStatus` is not a pure function (it reads the database or does I/O).
- Removing `detectTapGestures` breaks the long-press selection or LazyColumn scrolling in a way you can't fix within the gesture code.
- Step 1 shows a single Rust call above 100 ms on the JVM. That is a bigger problem than this plan; report it.

## Maintenance notes

- Plan 010 shows the drawer as a non-modal sheet. With it, taps on the text keep working while the drawer is open, so this gesture code also runs then.
- If the drawer is ever shown before `saved` is known, `WordDraft` must be rebuilt when `saved` arrives (key the `remember` on a "loaded" flag).
