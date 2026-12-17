# Plan 006: A tapped word flashes, so the reader sees the tap landed

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat ffcec4f..HEAD -- android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt`
> If the file changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition. Plans 007–010 also edit this file; if they
> landed first, that drift is expected — re-locate the excerpts by name.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none (run before 007–010, which edit the same function)
- **Category**: UX
- **Planned at**: commit `ffcec4f`, 2026-12-17

## Why this matters

Tapping a word in the reader gives no immediate sign that the tap registered: the drawer appears only after the lookups finish (see plan 009). A short, faint highlight behind the tapped word (a "flash") confirms the tap at once, even before the drawer opens.

## Current state

File: `android/app/src/main/java/io/github/chflick/allreads/ui/reader/ReaderScreen.kt`, function `SentenceRow` (starts `:331`).

The text is one `Text` with two `drawBehind` modifiers and two `pointerInput` gesture handlers. The second `drawBehind` already paints a drag selection behind words using the text layout (`:403-412`):

```kotlin
.drawBehind {
    layout?.let { textLayout ->
        selection?.let { tokens ->
            val chars = row.content.charRange(tokens)
            drawPath(textLayout.getPathForRange(chars.first, chars.last + 1), selectionColor)
        }
        drawHighlights(textLayout, row.content.marks, dark, rowStyle.fontSize.toPx())
        drawFaintUnderlines(textLayout, newWords, underline)
    }
}
```

The tap handler (`:413-431`):

```kotlin
.pointerInput(row, doubleTapRaises) {
    fun wordAt(position: Offset): Int? =
        layout?.getOffsetForPosition(position)?.let { row.content.wordAt(it) }
    detectTapGestures(
        onDoubleTap = if (doubleTapRaises) {
            { position ->
                wordAt(position)?.let {
                    haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                    onRaise(it)
                }
            }
        } else {
            null
        },
        onTap = { position -> wordAt(position)?.let(onWord) },
    )
}
```

`selection` is `var selection by remember(row) { mutableStateOf<IntRange?>(null) }` (`:360`); `selectionColor` is `MaterialTheme.colorScheme.primary.copy(alpha = 0.25f)` (`:361`).

## Commands you'll need

```bash
cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon   # Kotlin tests + lint; expect BUILD SUCCESSFUL
cd android && ./gradlew recordPaparazziDebug --tests '*Screenshots*' --no-daemon   # only if you want to look at the reader screenshots
```

The machine has limited disk; if Rust is rebuilt, prefix with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`.

## Scope

**In scope**:
- `ReaderScreen.kt`, `SentenceRow` only: a fading highlight behind the tapped word, started on single tap and on double tap.

**Out of scope** — do NOT touch:
- How fast the drawer opens (plan 009), the drawer itself (plan 010), the sentence buttons (plans 007/008).
- A persistent highlight of the word while its drawer is open — not asked for; note it in your report as a possible follow-up only.
- The long-press drag selection.

## Git workflow

- Branch: `advisor/006-word-tap-flash` from `main`.
- Commit message: `feat(android): flash the tapped word`, ending with the session's Co-Authored-By/Claude-Session lines if the dispatcher gave them.
- Don't push or open a PR unless the dispatcher says so.

## Steps

### Step 1: Add the flash state

In `SentenceRow`, next to `selection`, add:

- `var flashed by remember(row) { mutableStateOf<Int?>(null) }` — the token index being flashed.
- `val flash = remember(row) { androidx.compose.animation.core.Animatable(0f) }` — its strength, 1 → 0.
- `val scope = rememberCoroutineScope()`.
- A colour: `val flashColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.30f)`.

A helper inside `SentenceRow`:

```kotlin
fun flashWord(token: Int) {
    flashed = token
    scope.launch {
        flash.snapTo(1f)
        flash.animateTo(0f, tween(durationMillis = 450))
    }
}
```

**Verify**: it compiles — `cd android && ./gradlew compileDebugKotlin --no-daemon` → BUILD SUCCESSFUL. Add missing imports (`rememberCoroutineScope`, `kotlinx.coroutines.launch`, `Animatable`) as needed.

### Step 2: Draw it

In the second `drawBehind`, inside `layout?.let { textLayout -> ... }`, **before** the `selection` drawing, add:

```kotlin
flashed?.let { token ->
    val strength = flash.value
    if (strength > 0f) {
        val chars = row.content.charRange(token..token)
        drawPath(
            textLayout.getPathForRange(chars.first, chars.last + 1),
            flashColor.copy(alpha = flashColor.alpha * strength),
        )
    }
}
```

Reading `flash.value` inside `drawBehind` makes Compose redraw (not recompose) each animation frame — that's the cheap path, keep it there.

**Verify**: compiles as above.

### Step 3: Trigger it

In the tap handler, flash before calling the action:

- `onTap = { position -> wordAt(position)?.let { flashWord(it); onWord(it) } }`
- In `onDoubleTap`: `wordAt(position)?.let { flashWord(it); haptics...; onRaise(it) }`.

**Verify**: `cd android && ./gradlew testDebugUnitTest lintDebug --no-daemon` → BUILD SUCCESSFUL, no new lint warnings in `ReaderScreen.kt`.

## Test plan

- No unit test: this is drawing only. The existing Paparazzi reader screenshots must still pass (`testDebugUnitTest` runs `Screenshots` in verify mode only if configured; if `verifyPaparazziDebug` is the project's check, run it and expect no diffs, since nothing is flashed in a static screenshot).
- **Phone check (for the user)**: tap a word → a faint tint appears behind just that word and fades in about half a second; double tap a learning word → the same flash; it looks right in light, dark and sepia pages.

## Done criteria

- [ ] Single and double taps flash the tapped word; nothing else changes.
- [ ] `./gradlew testDebugUnitTest lintDebug` passes.
- [ ] Status row updated in `plans/README.md`.

## STOP conditions

- `row.content.charRange` doesn't accept a one-token range, or `getPathForRange` paints the wrong span for words with punctuation — report with an example sentence.
- Paparazzi screenshot diffs appear in reader screenshots.

## Maintenance notes

- Plan 009 changes how the tap handler decides between single and double tap; it must keep calling `flashWord` on the first tap so the feedback stays immediate.
