# Plan 003: Stopping read-aloud can't be overtaken by audio that was about to start

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat f1a2ec2..HEAD -- android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt`
> If the file changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `f1a2ec2`, 2026-12-15

## Why this matters

Allreads reads sentences aloud with cloud voice services. `CloudSpeech.speak()` fetches audio on a background thread, checks a generation counter to see if the user stopped or asked for something else meanwhile, then switches to the main thread to play. `stop()` bumps the counter and releases the player. The check happens *before* the switch to the main thread, and `play()` doesn't check again. If `stop()` runs in that gap (the user taps stop, or leaves the reader, whose ViewModel calls stop when cleared), `play()` still creates and starts a new `MediaPlayer` — audio plays after the user stopped it, possibly with no screen left to stop it from.

## Current state

File: `android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt`.

Fields (`:31`, `:34`):

```kotlin
private var player: MediaPlayer? = null
private val generation = java.util.concurrent.atomic.AtomicLong(0)
```

`speak()` (`:91-110`):

```kotlin
suspend fun speak(engine: SpeechEngine, settings: AppSettings, text: String, localeTag: String, rate: Float, id: String, context: String = "") {
    val request = generation.incrementAndGet()
    val (service, key, input) = request(engine, settings, text, localeTag, context)
    val path = repository.speakToFile(service, key, input)
    // Stopped, or asked for something else, while the audio was fetched: stay quiet.
    if (generation.get() != request) return
    try {
        withContext(Dispatchers.Main) { play(path, rate, id) }
    } catch (unplayable: java.io.IOException) {
        // ... deletes the file, fetches again ...
        val again = repository.speakToFile(service, key, input)
        if (generation.get() != request) return
        try {
            withContext(Dispatchers.Main) { play(again, rate, id) }
        } catch (error: java.io.IOException) { ... }
    }
}
```

`play()` (`:151`) begins `release()` then `val media = MediaPlayer()`. `stop()` (`:186-189`) is `generation.incrementAndGet(); release()`.

Conventions: Kotlin, KDoc/inline comments in plain English explaining *why*.

## Commands you will need

| Purpose | Command | Expected on success |
|---|---|---|
| Kotlin tests | `cd android && ./gradlew testDebugUnitTest` | `BUILD SUCCESSFUL` |
| Lint | `cd android && ./gradlew lintDebug` | `BUILD SUCCESSFUL` |

## Scope

**In scope**: `android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` only.

**Out of scope**: the phone's own TTS engine path, `ListeningPlayer`, `ReaderViewModel`. Don't change `stop()`.

## Git workflow

- Branch: `advisor/003-stop-means-stop`
- Commit: `fix(android): stopped read-aloud stays stopped`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Check the generation again on the main thread

Give `play()` the request number and make it return without doing anything when the generation moved on:

```kotlin
private fun play(path: String, rate: Float, id: String, request: Long) {
    // stop() may have run while we switched to the main thread.
    if (generation.get() != request) return
    release()
    ...
```

Update both calls in `speak()` to pass `request`. `play()` runs on the main thread, and so do `stop()` calls from the UI, so a check at the start of `play()` cannot be overtaken by another main-thread `stop()`.

**Verify**: `grep -n "play(" android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` → both call sites pass `request`; `cd android && ./gradlew testDebugUnitTest lintDebug` → `BUILD SUCCESSFUL`.

## Test plan

There is no JVM-testable seam (MediaPlayer). Tell the operator to check on a phone: start a cloud voice reading a long sentence and press stop immediately, ten times → it never starts speaking after stop; also leave the reader during loading → no audio afterwards.

## Done criteria

- [ ] `cd android && ./gradlew testDebugUnitTest lintDebug` → `BUILD SUCCESSFUL`
- [ ] `play` has a `request: Long` parameter checked against `generation` as its first statement
- [ ] `git status --short` lists only `CloudSpeech.kt` (and `plans/README.md`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- `stop()` is called from a non-main thread anywhere (`grep -rn "\.stop()" android/app/src/main/java/io/github/chflick/allreads` and check callers of `CloudSpeech.stop`) — then a plain check is not enough; report it.
- The excerpts don't match the live code.

## Maintenance notes

- Any new path that starts playback must take the request number and check it on the main thread, the same way.
