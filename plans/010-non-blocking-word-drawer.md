# Plan 010: The word drawer opens low and leaves the text usable

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report rather than improvise. When done, update the status row for this plan
> in `plans/README.md`, unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat ffcec4f..HEAD -- android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt android/app/src/main/java/io/github/chflick/allreads/ui/reader/WordSheet.kt android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderViewModel.kt`
> Drift from plans 006–009 is expected; re-locate the excerpts by name. If
> `WordSheet()` or `saveWord()` changed in other ways, STOP.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MED (the drawer's save-on-close behaviour must survive)
- **Depends on**: 009 (same gesture and `open()` code; run after it)
- **Category**: UX
- **Planned at**: commit `ffcec4f`, 2026-12-17

## Why this matters

When a word is tapped, the drawer covers about half the screen and dims and blocks the text behind it (a modal sheet). The user wants it to:
- **not block the text**: the page stays scrollable and other words stay tappable while it is open;
- **open lower**: initially just the word, its meaning and its level, with the rest (sentence card, notes, dictionary) a swipe up away.

## Current state

`android/.../ui/reader/WordSheet.kt`:

```kotlin
fun WordSheet(word: SelectedWord, ..., onSave: (WordFields, close: Boolean) -> Unit, onDismiss: () -> Unit, ...) {   // :148
    val draft = remember(word.text) { WordDraft(word) }
    val close = { draft.toSaveOnClose()?.let { onSave(it, true) } ?: onDismiss() }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState()) {
        WordSheetContent(word = word, ..., onSave = { onSave(it, false) }, draft = draft, ...)
    }
}
```

`WordSheetContent` (`:205`) is a `Column(Modifier.fillMaxWidth().verticalScroll(...))`. Its first block is commented `// --- What the half-open drawer shows: the word, its meaning, its level ---`: the word, IPA/part of speech and a speak button, then the meaning (or "Reveal translation"), then the level chips. The README screenshots render `WordSheetContent` directly (`Screenshots.kt`, e.g. `wordDrawer()`), so they don't depend on the sheet around it.

`WordDraft.toSaveOnClose()` (`:130`) returns the fields to save when the drawer closes, or null.

`ReaderScreen.kt` (`:295-316`) shows `WordSheet(...)` when `state.selected != null`, with `onSave = viewModel::saveWord` and `onDismiss = viewModel::dismissWord`. The reader itself is `ReaderContent(...)` (`:707`, its own `Scaffold` at `:743`, with the `LazyColumn` of sentences at `:877` and the `ListeningBar` at `:855`).

`ReaderViewModel.saveWord(fields, close)` (`:608`) reads `val selected = _state.value.selected ?: return` **synchronously, before** it launches its coroutine. So a save has to be called while the old word is still `selected`. `dismissWord()` (`:602`) sets `selected = null`. `select()` → `open()` replaces `selected` only after its lookups finish, inside a coroutine (plan 009).

## Commands you'll need

```bash
cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon
cd android && ./gradlew recordPaparazziDebug --tests '*Screenshots*' --no-daemon
```

## Scope

**In scope**:
- `WordSheet.kt`: replace `ModalBottomSheet` with a standard (non-modal) bottom sheet, opened to a lower first height.
- `ReaderScreen.kt`: host the sheet so the reader stays interactive, save the open word's edits before another word replaces it, handle Back, and keep the tapped sentence visible above the sheet.
- A small `ReaderViewModel` change only if step 3's check fails.

**Out of scope**:
- The drawer's contents and their order (apart from the peek-height cut-off).
- Other sheets in the reader (contents, text settings, listening options): they stay modal.
- The word list screen's editor.

## Git workflow

- Branch: `advisor/010-non-blocking-word-drawer` from `main` (after 009).
- Commit: `feat(android): a lower word drawer that keeps the text usable`.

## Steps

### Step 1: Choose the sheet host

Use Material 3's `BottomSheetScaffold` in `ReaderScreen` (not in `ReaderContent`, so the screenshots of `ReaderContent` stay unchanged):

```kotlin
val sheetState = rememberStandardBottomSheetState(initialValue = SheetValue.Hidden, skipHiddenState = false)
val scaffoldState = rememberBottomSheetScaffoldState(bottomSheetState = sheetState)
BottomSheetScaffold(
    scaffoldState = scaffoldState,
    sheetPeekHeight = peek,             // step 2
    sheetContent = { state.selected?.let { word -> WordSheetBody(word, ...) } },
) { innerPadding -> ReaderContent(...) }
```

- `LaunchedEffect(state.selected?.text)` calls `sheetState.partialExpand()` when a word is selected and `sheetState.hide()` when it is null.
- Watch `sheetState.currentValue`: when the user swipes it to `Hidden` while a word is selected, run the drawer's close path (save the draft, then `dismissWord`). The hide animation must not run that path a second time.
- Material 3 marks this API `@ExperimentalMaterial3Api`; the file already opts in.

Split `WordSheet` into:
- `rememberWordDraft(word)`, which is `remember(word.text) { WordDraft(word) }`, hoisted to `ReaderScreen` so the reader can flush it (step 3);
- the sheet body, which is `WordSheetContent` as it is.

Delete the `ModalBottomSheet` wrapper. If nothing else uses `WordSheet()`, delete it too; grep first.

**Verify**: `cd android && ./gradlew compileDebugKotlin --no-daemon` passes.

### Step 2: A lower first height

Set the peek height so the half-open drawer shows the first block: the word row, the meaning and the level chips. Start with `peek = min(240.dp, screenHeight * 0.4f)` (use `LocalConfiguration.current.screenHeightDp`). Tune it with a Paparazzi screenshot of the sheet over the reader: add `readerWithDrawer()` to `Screenshots.kt`, rendering `BottomSheetScaffold` with `SheetValue.PartiallyExpanded` and a sample word. Copy `wordDrawer()`'s sample. If Paparazzi can't render a partially expanded `BottomSheetScaffold`, skip this screenshot and say so.

The sheet's inner `verticalScroll` and the sheet's own drag must cooperate. Material 3 connects them through nested scroll: scrolling the content up first expands the sheet, then scrolls. Keep `verticalScroll` on `WordSheetContent`.

**Verify**: in the screenshot, the word, the meaning and the level chips are visible, the sentence card is not, and the text above is not dimmed.

### Step 3: Save the open word before another one replaces it

With a modal sheet, a tap outside closed the drawer, which saved first. Now a tap on another word goes straight to `viewModel.select(...)`. In `ReaderScreen`, wrap the reader's `onWord`, `onSelectRange` and `onRaise` actions:

```kotlin
fun flushOpenWord() {
    draft?.toSaveOnClose()?.let { viewModel.saveWord(it, close = false) }
}
onWord = { row, index -> flushOpenWord(); viewModel.select(row, index) }
```

Check in `saveWord` that everything after the `launch` that updates `selected` matches on the saved word's text, or uses the `selected` captured before the launch. If it writes into whatever `selected` is at that moment, the old word's result could overwrite the new word. In that case change those updates to `state.selected?.takeIf { it.text == selected.text }`, the pattern `suggestPhrases` already uses. This is the only `ReaderViewModel` change allowed.

A save with `close = false` doesn't close the drawer. The new word replaces it once its lookups finish, and the drawer moves to `partialExpand()` again if the user had pulled it up. That's intended: a new word starts low.

**Verify**: write a JVM test of `WordDraft.toSaveOnClose` if none exists: an edited translation gives fields, an untouched draft gives null. Gradle tests pass.

### Step 4: Back, the listening bar and the hidden sentence

- **Back**: `BackHandler(enabled = state.selected != null) { close() }`. The modal sheet did this for free.
- **The tapped sentence must stay visible.** When a word opens and its row lies behind the sheet, scroll the list so the row sits just above the sheet's top. Use `listState.layoutInfo.visibleItemsInfo` to find the row, and if its bottom is greater than `viewportEndOffset - peekPx`, call `listState.animateScrollBy(...)`. Also add `peek` to the `LazyColumn`'s bottom `contentPadding` while a word is selected, so the last sentence of a chapter can be scrolled above the sheet. `ReaderContent` will need a `bottomInset: Dp` parameter, defaulting to `0.dp` so the screenshots stay unchanged.
- **Listening bar**: listening already pauses when a word opens (`select()` calls `listener.pause()`). Check that the `ListeningBar` (the `ReaderContent` bottom bar) does not draw over the sheet or the sheet over it in a broken way. If they overlap, hide the bar while a word is selected.
- **Tapping empty space**: with the modal gone, a tap on the page outside any word does nothing. Optionally close the drawer on such a tap: plan 009's gesture loop has a `wordAt(...) == null` branch. Do this only if it is a one-line change, and mention it in the report.

**Verify**: Gradle tests and lint pass; re-record the screenshots and check that no existing screenshot changed except the new one.

## Test plan

- `WordDraft.toSaveOnClose` unit test (step 3).
- Existing screenshots unchanged, plus a new partially expanded drawer screenshot (step 2, if Paparazzi can render it).
- **Phone check (for the user)**:
  - Tap a word: the drawer opens low, the text is not dimmed and can be scrolled.
  - Tap another word while the drawer is open: it switches to that word. If you had edited the first word's meaning, the edit is saved (check it in Words).
  - Swipe the drawer up: it shows the sentence card, notes and dictionary, and the content scrolls.
  - Swipe it down, or press Back: it closes and saves edits, as before.
  - A word in the last lines of a chapter can be read above the drawer.
  - Listening: the bar and the drawer don't overlap badly.
  - TalkBack can reach the drawer's controls.

## Done criteria

- [ ] The drawer is non-modal; the text scrolls and stays tappable while it is open.
- [ ] Its first height shows the word, the meaning and the level, and is lower than before.
- [ ] Switching words, swiping down and pressing Back all keep the save-on-close behaviour.
- [ ] Checks pass and the status row is updated in `plans/README.md`.

## STOP conditions

- `BottomSheetScaffold` around the reader breaks the reader's own `Scaffold` (top bar, snackbar or listening bar) in a way that needs restructuring `ReaderContent`. Report the options rather than rewriting the screen.
- `saveWord` can't safely save a word that is no longer `selected` without a larger ViewModel change.
- The sheet's drag and the content's scroll fight each other: the content won't scroll, or the sheet won't expand. Report it with the Material 3 version from the Compose BOM in `android/gradle/libs.versions.toml`.

## Maintenance notes

- Plan 009's gesture code now also runs while the drawer is open. A double tap on a learning word while another word is open raises that word and leaves the drawer on the open word; that's acceptable.
- If a future screen needs the drawer outside the reader, reuse `WordSheetContent` with a new host rather than bringing back `WordSheet()`.
