# Plan 007: Sentence buttons take less room — play on the left, translate on the right

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat ffcec4f..HEAD -- android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt`
> Plan 006 edits the same function first (expected drift). Any other
> mismatch with the excerpts below is a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: 006 (same function; run after it)
- **Category**: UX
- **Planned at**: commit `ffcec4f`, 2026-12-17

## Why this matters

Every sentence in the reader has two 40 dp buttons stacked side by side on its right (read aloud, translate). Together with the list's padding that is ~88 dp of every line lost to buttons on a ~400 dp phone, so the text wraps far more than it needs to. Splitting them — play in the left margin, translate in the right margin — and making each slot narrower gives the text back most of that width.

## Current state

File: `android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt`.

The list (`:877-880`) pads 20 dp left and 8 dp right:

```kotlin
LazyColumn(
    state = listState,
    modifier = Modifier.fillMaxSize().padding(padding),
    contentPadding = PaddingValues(start = 20.dp, end = 8.dp, top = 8.dp, bottom = 24.dp),
```

`SentenceRow` (`:331`) is `Row { Column(Modifier.weight(1f)) { text, translation... }; IconButton(speak, 40.dp); TranslateButton(...) }` (`:373-520`):

```kotlin
        IconButton(onClick = onSpeak, modifier = Modifier.size(40.dp)) {
            Icon(
                when (listenPlaying) { ... PlayArrow / PauseIcon / StopIcon ... },
                contentDescription = ...,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        TranslateButton(shown = translation != null, onClick = onTranslate)
```

`TranslateButton` (`:523-544`) is an `IconButton(Modifier.size(40.dp))` showing either `KeyboardArrowUp` (hide) or the text "文A" with a semantics content description.

The text's `drawBehind` paints the listening wash and an amber bar **outside** the text's bounds to the left: `padX = 8.dp`, bar at `-padX - bar - 3.dp` (≈ 14 dp left of the text). A play button on the left must not sit on top of that bar.

## Commands you'll need

```bash
cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon
cd android && ./gradlew recordPaparazziDebug --tests '*Screenshots*' --no-daemon   # re-record README screenshots; copy changed reader ones to docs/screenshots
```

## Scope

**In scope**:
- `ReaderScreen.kt`: `SentenceRow` layout, `TranslateButton` size, the list's horizontal `contentPadding`.
- Re-recorded Paparazzi screenshots for the reader (`docs/screenshots/` copies of the ones that changed).

**Out of scope** — do NOT touch:
- Settings to hide/move the buttons (plan 008). Hard-code play-left / translate-right here, but put both buttons behind two small private composables (`SpeakButton(...)`, the existing `TranslateButton(...)`) so plan 008 only has to choose where each goes.
- What the buttons do.
- The listening bar, the word drawer.

## Git workflow

- Branch: `advisor/007-compact-sentence-buttons` from `main` (after 006 merged).
- Commit: `feat(android): split and shrink the sentence buttons`.

## Steps

### Step 1: Extract `SpeakButton`

Move the speak `IconButton` block into `@Composable private fun SpeakButton(playing: Boolean, listenPlaying: Boolean?, onClick: () -> Unit)` with exactly the same icon and description logic. Call it where the old block was.

**Verify**: `cd android && ./gradlew compileDebugKotlin --no-daemon` → BUILD SUCCESSFUL. Behaviour unchanged.

### Step 2: Make both slots narrow

Both buttons: a slot `Modifier.size(width = 32.dp, height = 40.dp)`, icon `Modifier.size(20.dp)` (the "文A" text keeps `labelMedium`). Use `IconButton` so it stays a proper button for TalkBack; Material's `IconButton` enforces a 48 dp minimum *touch* target through `minimumInteractiveComponentSize` — that's fine and intended (the touch area can overlap the margin; the *layout* slot is what shrinks). If the layout still reserves 48 dp, wrap the content in `CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 0.dp)` **only around the layout**, and instead give the button a `Modifier.semantics { }`-free 40 dp tall touch area. Prefer not overriding the minimum unless the slot measurably stays 48 dp wide (check in the screenshot).

**Verify**: compiles.

### Step 3: Play left, translate right

Restructure the `Row` in `SentenceRow`:

```
Row(verticalAlignment = Alignment.Top) {
    SpeakButton(...)                    // 32 dp, left margin
    Column(Modifier.weight(1f)) { ... } // unchanged text + translation
    TranslateButton(...)                // 32 dp, right margin
}
```

Then fix the margin and the listening bar:

- `contentPadding` start: from `20.dp` to `4.dp`; end: from `8.dp` to `4.dp`. The 32 dp play slot now *is* the left margin, so the text starts ~36 dp from the edge (was 20 dp; it has to move a little right to make room for play, but the right side gains 8+40 = 48 dp → net ≈ +32 dp of text width). Tune these so the text's left edge sits at ≥ 32 dp and the right at ≥ 32 dp from the screen edges.
- The listening bar/wash in `drawBehind` is drawn relative to the text, so it now lands between the play button and the text. Keep the wash; move the amber bar so it does not overlap the play icon: reduce `padX` to `4.dp` and draw the bar at `-padX - bar` (directly left of the wash). Check it in the `readerListening` screenshot.
- Headings (`row.headingLevel != null`) and rows that are not sentences still get both buttons today — keep that.

**Verify**: `cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon` → BUILD SUCCESSFUL. Then `recordPaparazziDebug --tests '*Screenshots*'` and open the `reader` and `readerListening` light/dark PNGs (under `android/app/src/test/snapshots/images/`): play sits left of each sentence, translate right, the amber bar doesn't overlap the play icon, and lines are visibly longer than in `docs/screenshots/`.

### Step 4: Screenshots

Copy the re-recorded reader screenshots that the README uses into `docs/screenshots/` (same file names as now; check `README.md` for which ones it references).

**Verify**: `git status` shows only `ReaderScreen.kt`, snapshot images, and `docs/screenshots/*` changed.

## Test plan

- Paparazzi screenshots re-recorded and eyeballed (step 3).
- **Phone check (for the user)**: play and translate are easy to hit with a thumb (no mis-taps onto the word next to them); TalkBack still reads "Read the sentence aloud" / "Translate the sentence"; the listening bar is visible and doesn't cover the play button; on a tablet/landscape, the centred column still looks balanced.

## Done criteria

- [ ] Play on the left, translate on the right, each slot ≤ 32 dp wide.
- [ ] Text column is wider than before (compare screenshots).
- [ ] Checks pass; reader screenshots updated.
- [ ] Status row updated in `plans/README.md`.

## STOP conditions

- A button's touch target ends up smaller than 40 dp in either direction — report rather than ship it.
- The play button and the first word of a sentence overlap so that tapping the first word triggers play (or vice versa).
- Screenshot diffs outside the reader screens.

## Maintenance notes

- Plan 008 will make each button's visibility and side a setting; keep `SpeakButton`/`TranslateButton` self-contained so they can be placed on either side.
