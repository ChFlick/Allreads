# Plan 001: Saved API keys survive Keystore hiccups and never leave the phone in Android backups

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat f1a2ec2..HEAD -- android/app/src/main/AndroidManifest.xml android/app/src/main/res/xml android/app/src/main/java/io/github/chflick/allreads/data/ApiKeyStore.kt android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt docs/DECISIONS.md`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: security / bug
- **Planned at**: commit `f1a2ec2`, 2026-12-15

## Why this matters

Allreads keeps the user's DeepL, AI ("Explain") and voice-service API keys encrypted with an AES key in the Android Keystore. Two problems put those keys at risk:

1. **Any exception while decrypting deletes the key.** A short-lived Keystore error (they happen on some phones, under load or just after boot) is treated as "this key can never be decrypted", so the saved key is wiped and the user must paste it again.
2. **Android Auto Backup is on.** It copies the `secrets` preferences (ciphertext plus the key's last four characters), the database and the books to Google's cloud and to new phones. The project's own decision record says Auto Backup is *not* used. On a new phone the copied ciphertext cannot be decrypted, so the keys get silently deleted anyway (problem 1's code path).

A third, smaller leak: the voice-list cache key contains `key.hashCode()` of the secret and is written to a file on disk, contradicting the class comment that the key "never reaches storage".

After this plan: keys are only deleted when they truly can't be decrypted, Auto Backup is off (matching the decision record), and no derivative of a key is written to disk.

## Current state

Files:
- `android/app/src/main/java/io/github/chflick/allreads/data/ApiKeyStore.kt` — encrypts/decrypts the keys in `SharedPreferences("secrets")`.
- `android/app/src/main/AndroidManifest.xml` — `<application android:allowBackup="true" ...>` at line 30. There is no `android:dataExtractionRules` and no `android:fullBackupContent`. `android/app/src/main/res/xml/` holds only `shared_files.xml` (a FileProvider config — do not touch).
- `android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` — voice lists cached per key (lines ~60-83).
- `docs/DECISIONS.md` — decision log, newest entries at the bottom; format `## YYYY-MM-DD: title` then a paragraph.

`ApiKeyStore.kt:45` (the same pattern is at `:70` for voice keys and `:87` for AI keys):

```kotlin
fun deeplKey(): String? = read(DEEPL) ?: null.also { if (prefs.contains(DEEPL)) clearDeeplKey() }
```

`ApiKeyStore.kt:103-111`:

```kotlin
/** The decrypted secret stored under [name], or null. */
private fun read(name: String): String? {
    val stored = prefs.getString(name, null) ?: return null
    return runCatching {
        val bytes = Base64.decode(stored, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, bytes, 0, IV_SIZE))
        String(cipher.doFinal(bytes, IV_SIZE, bytes.size - IV_SIZE), Charsets.UTF_8)
    }.getOrNull()
}
```

`secretKey()` (`ApiKeyStore.kt:125-136`) loads the `AndroidKeyStore` entry `allreads_api_keys`, and **generates a new AES key if the entry is missing**. So on a restored phone the alias is absent, a fresh key is generated, and `doFinal` throws `javax.crypto.AEADBadTagException` (the ciphertext was made with a different key).

`CloudSpeech.kt:67` and `:71`:

```kotlin
val cacheKey = "${engine.name}:${settings.localSpeechUrl}:${key.hashCode()}:$language"
...
val diskKey = "voices:$cacheKey"
```
`diskKey` is passed to `lists?.read(...)` / `lists?.write(...)` (a file-backed cache).

`docs/DECISIONS.md:171` (in "2026-12-01: backups as one zip with a database snapshot") says: "Android's own Auto Backup was not used: it depends on a Google account, has a 25 MB limit and does not help across differently signed builds."

Conventions: Kotlin, 4-space indent, KDoc comments in plain English on public functions. Keep the existing public API of `ApiKeyStore` (callers are in `ui/settings`, `ui/reader`, `speech`).

## Commands you will need

| Purpose | Command | Expected on success |
|---|---|---|
| Kotlin tests | `cd android && ./gradlew testDebugUnitTest` | `BUILD SUCCESSFUL` |
| Lint | `cd android && ./gradlew lintDebug` | `BUILD SUCCESSFUL` |

Both need the Android SDK (they also build the host Rust library). If the SDK is missing, STOP and report.

## Scope

**In scope** (the only files you should modify):
- `android/app/src/main/java/io/github/chflick/allreads/data/ApiKeyStore.kt`
- `android/app/src/main/AndroidManifest.xml` (only the `allowBackup` attribute)
- `android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` (only the `cacheKey` line)
- `docs/DECISIONS.md` (append one entry)

**Out of scope**:
- The in-app backup feature (`crates/core/src/backup.rs`, `ui/settings/BackupSection.kt`) — it is a separate, deliberate mechanism and stays as is.
- `res/xml/shared_files.xml`.
- Changing the encryption scheme, alias or key storage format — existing users' keys must keep decrypting.

## Git workflow

- Branch: `advisor/001-keep-api-keys-safe`
- Conventional commits, e.g. `fix(android): keep API keys on Keystore errors; turn off Auto Backup`
- End each commit message with the trailer lines the operator gives you, if any.
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Only treat a key as lost when it truly can't be decrypted

In `ApiKeyStore.kt`, change `read()` so it distinguishes:
- **Lost for good** → return a "lost" result, and the callers clear it: `javax.crypto.AEADBadTagException`, `java.security.InvalidKeyException` (this includes `android.security.keystore.KeyPermanentlyInvalidatedException`, a subclass), and `IllegalArgumentException` from `Base64.decode` (corrupt stored value).
- **Anything else** (e.g. `java.security.KeyStoreException`, `java.security.ProviderException`, `java.security.UnrecoverableKeyException`, generic `Exception`) → return null **without** clearing, so the key is kept and the next call can try again.

Suggested shape: a private sealed result or two functions. For example:

```kotlin
private sealed interface Stored {
    data class Key(val value: String) : Stored
    data object None : Stored      // nothing saved
    data object Lost : Stored      // saved but can never be decrypted
    data object Unavailable : Stored // Keystore failed this time; keep it
}
```

Then rewrite the three getters so they clear only on `Lost`:

```kotlin
fun deeplKey(): String? = when (val stored = read(DEEPL)) {
    is Stored.Key -> stored.value
    Stored.Lost -> null.also { clearDeeplKey() }
    Stored.None, Stored.Unavailable -> null
}
```

Do the same for `voiceKey(engine)` and `aiKey(provider)`. Update the KDoc of `deeplKey()` (lines 40-44) to say a key is removed only when it can never be decrypted, and kept after a passing Keystore error.

**Verify**: `grep -n "runCatching" android/app/src/main/java/io/github/chflick/allreads/data/ApiKeyStore.kt` → no match inside `read()` (a broad `runCatching` must not remain there). `cd android && ./gradlew testDebugUnitTest` → `BUILD SUCCESSFUL`.

### Step 2: Turn off Android Auto Backup

In `AndroidManifest.xml` change `android:allowBackup="true"` to `android:allowBackup="false"`. Do not add other attributes.

**Verify**: `grep -n 'allowBackup' android/app/src/main/AndroidManifest.xml` → exactly one line, containing `"false"`. `cd android && ./gradlew lintDebug` → `BUILD SUCCESSFUL`.

### Step 3: Stop writing a hash of the key to disk

In `CloudSpeech.kt` (`voices()`), replace `${key.hashCode()}` in `cacheKey` with the key's saved hint (its last four characters, already stored in plain text for the Settings screen). The hints are exposed by `ApiKeyStore.voiceKeyHints` (`StateFlow<Map<SpeechEngine, String>>`). `CloudSpeech` already has the store as the constructor parameter `private val apiKeys: ApiKeyStore` (`CloudSpeech.kt:24-30`). Its private `key(engine)` (`:56-59`) falls back to the OpenRouter AI key when the engine is OpenRouter, so mirror that for the hint:

```kotlin
val keyHint = apiKeys.voiceKeyHints.value[engine]
    ?: if (engine == SpeechEngine.OpenRouter) apiKeys.aiKeyHints.value[AiProviderChoice.OpenRouter] else null
val cacheKey = "${engine.name}:${settings.localSpeechUrl}:${keyHint.orEmpty()}:$language"
```

(`AiProviderChoice` is in `io.github.chflick.allreads.data`; `key(engine)` refers to it by its full name — do the same or add an import.)

The intent — a different key (another account) gets a different cache entry — is kept, because a new key almost always has a different last four characters; a collision only shows a cached voice list for a day.

**Verify**: `grep -n "hashCode" android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` → no matches. `cd android && ./gradlew testDebugUnitTest` → `BUILD SUCCESSFUL`.

### Step 4: Record the decision

Append to the end of `docs/DECISIONS.md`:

```markdown
## <today's date>: Auto Backup off; API keys kept on passing Keystore errors

The manifest had `allowBackup="true"`, contrary to the backup decision above, so Android copied the database, books and encrypted API keys to the cloud and to new phones. It is now off; the in-app backup is the way to move. A saved key is now only removed when it can never be decrypted (bad tag, invalidated key, corrupt value); a passing Keystore error keeps it. The voice-list cache is keyed by the key's hint, not a hash of the key.
```

**Verify**: `tail -5 docs/DECISIONS.md` shows the new entry.

## Test plan

`ApiKeyStore` uses the Android Keystore, which the JVM unit tests can't load, so there is no unit test for Step 1. Keep the logic that maps exceptions to `Stored` in a small pure function, e.g. `internal fun outcomeOf(error: Throwable): Stored` (`Lost` or `Unavailable`), and add a JVM test for it:
- New file `android/app/src/test/java/io/github/chflick/allreads/ApiKeyOutcomeTest.kt`, modelled on `android/app/src/test/java/io/github/chflick/allreads/BareWordTest.kt` (plain JUnit, no Android).
- Cases: `AEADBadTagException` → `Lost`; `InvalidKeyException` → `Lost`; `IllegalArgumentException` → `Lost`; `KeyStoreException` → `Unavailable`; `ProviderException` → `Unavailable`; `RuntimeException` → `Unavailable`.

On a phone (tell the operator; you cannot do this): save a DeepL key, restart the app, translate a word → still works.

## Done criteria

- [ ] `cd android && ./gradlew testDebugUnitTest` → `BUILD SUCCESSFUL`, and `ApiKeyOutcomeTest` exists with the 6 cases passing
- [ ] `cd android && ./gradlew lintDebug` → `BUILD SUCCESSFUL`
- [ ] `grep -c 'allowBackup="false"' android/app/src/main/AndroidManifest.xml` → `1`
- [ ] `grep -n "hashCode" android/app/src/main/java/io/github/chflick/allreads/speech/CloudSpeech.kt` → no output
- [ ] `git status --short` lists only in-scope files (plus the new test file and `plans/README.md`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- The excerpts above don't match the live code.
- Making the change requires touching callers of `deeplKey()` / `voiceKey()` / `aiKey()` (their signatures must stay `String?`).
- Lint reports a new error about backup rules (e.g. it demands `dataExtractionRules`) — report it rather than adding XML files.

## Maintenance notes

- If Auto Backup is ever wanted again, add `dataExtractionRules` and `fullBackupContent` that exclude `sharedpref/secrets.xml` — the ciphertext is useless on another phone.
- Reviewers: check that every `catch` path in `read()` is classified on purpose; a too-broad `Lost` brings the original bug back.
- Deferred: showing the user a "key could not be read, try again" message on `Unavailable`. Today callers see "no key" and ask for one; that is acceptable for now.
