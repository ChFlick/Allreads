# Decisions

| Date | Decision | Why |
| --- | --- | --- |
| 2026-11-23 | Build our own app instead of forking Lukaisu | Lukaisu is a WebView port of a server app; we want a native, EPUB-first reader |
| 2026-11-23 | Rust core + Kotlin/Compose UI via UniFFI | Learning Rust; a small Kotlin side; iOS possible later with Swift bindings |
| 2026-11-23 | No in-app review scheduler; push words to AnkiDroid through its API | Anki already does scheduling and sync well; officially supported API, no licence issues |
| 2026-11-23 | `.apkg` export as a fallback | For people without AnkiDroid |
| 2026-11-24 | App name: Allreads (plural), replacing the earlier "Allread"; repo: `ChFlick/Allreads` | Chosen by Christoph |
| 2026-11-24 | Licence: MIT | Chosen by Christoph; resolves the open licence question in the PRD and PLAN |
| 2026-11-24 | Minimum supported Rust is 1.91, checked in CI | Dependencies (uniffi, rbook, scraper, clap in the bindgen) need 1.91; the earlier 1.75 claim was wrong |
| 2026-11-24 | EPUB reading goes through `epub::Book`, which opens the file once | Re-parsing the zip on every call is too slow for chapter navigation; the step 8 `App` will hold the open book |
| 2026-11-24 | Preset files are validated and duplicate codes are rejected at load | A typo in a preset should fail loudly in tests, not silently in the app |
| 2026-11-24 | Upgrade rbook to 0.7.13, which moves zip from 7.x to 9.x | Dependabot flagged zip 7.4.0; rbook 0.6 pins zip 7.x, so the upgrade is the only route to the patched release. The only code change was dropping an unused prelude import |
| 2026-11-24 | Pin rusqlite to 0.39 | refinery 0.9 (the newest that works with our Rust 1.91 minimum) only supports rusqlite up to 0.39. refinery 0.10 needs Rust 1.92 |
| 2026-11-24 | Deleting a term removes its AnkiDroid link and queue entry, but the card stays in AnkiDroid | Closes the open question from the plan: deleting in Allreads never deletes the user's Anki card. Status sync back from Anki is still out of scope |
| 2026-11-24 | Status is stored as a number with a CHECK constraint (1 to 5, 98, 99); a word with no row is "new" | Matches the plan's status model and stops bad values at the database, not just in Rust |
| 2026-11-24 | Rust work runs ahead of the plan order while Android Studio is unavailable; device and Gradle checks are batched | Keeps progress going. The risk (an unproven Android build) is reduced by building the Android libraries in CI next |
| 2026-11-24 | Term keys are lower case, built by one shared `term_key` function (NFC, preset substitutions, lower case, collapsed whitespace); the first-seen form is kept for display | "Le" and "le" must be one term, and ’ and ' must match. German nouns need their capital letter on the card |
| 2026-11-24 | Drop the F-Droid requirement; release APKs on GitHub | Chosen by Christoph. Dependencies no longer need to be F-Droid-safe |
| 2026-11-24 | EPUB parsing uses `rbook` (not the `epub` crate) | Already in use, maintained, handles EPUB 2 and 3, and thread-safe by default |
| 2026-11-24 | HTTP uses the blocking `reqwest` client with rustls, and no `tokio` | The core is synchronous and Kotlin calls it on `Dispatchers.IO`, so an async runtime adds size and complexity for nothing |
| 2026-11-24 | Only terms saved with status 1–4 become Anki cards; PRD goal G2 now says so | Matches F20. Words saved as 5, ignored or known need no review |
| 2026-11-24 | The note type has both card templates (word → meaning, sentence → meaning) | Closes the PRD open question, as step 17 already specified |
| 2026-11-24 | Use `ureq` (rustls) for HTTP instead of blocking `reqwest`; supersedes the earlier blocking-`reqwest` row | `reqwest`'s blocking client still runs a hidden tokio runtime on a background thread. `ureq` is purely blocking, smaller, and has fewer dependencies, with the same calling style |
| 2026-11-24 | Built-in languages are added on start only if missing, never overwritten | Settings the user changes later (step 15) must survive app restarts |
| 2026-11-24 | Chapter titles come from each chapter's first heading; a chapter without one has no title, and the app shows "Chapter N" | Simple and works for EPUB 2 and 3. The EPUB's own navigation can replace it later if headings turn out to be poor |
| 2026-11-24 | Import is split into `prepare_import` (reads the file, no database) and `store_import` (writes) | Parsing a big book must not block other reads while the database lock is held |
| 2026-11-24 | Deleting a book removes its file only if the file is inside the app's data folder | The app must never delete a file it did not copy in |
| 2026-11-24 | The tokenizer is our own clear Rust scan, not a line-by-line port of Lukaisu's marker-string parser; Lukaisu's fixtures are the test | Easier to read and extend. It matches Lukaisu's sentences and words, with three documented differences: an abbreviation's dot is not part of the word, numbers are not words, and non-Latin scripts such as Hebrew are words |
| 2026-11-24 | Elision is a preset setting (`elision_prefixes`, French: `l\|d\|j\|m\|n\|s\|t\|c\|qu\|jusqu\|lorsqu\|puisqu\|quoiqu`); words joined by an apostrophe stay whole unless the part before it is listed | "l'homme" becomes "l'" + "homme", while "aujourd'hui" and English "don't" stay whole. Italian can reuse it later |
| 2026-11-24 | A closing mark after a space (`? »`) stays with its sentence, but only for unambiguous closers (» › ” ’ ) ] 」 』) | French puts a space before ». The opening « and the straight " could start the next sentence instead |
| 2026-11-24 | The chapter cache stores JSON; a binary format (e.g. `postcard`) is an option if the phone check needs it | Simple and readable while debugging. On the host, reading the cache is 6.1 ms against 10.8 ms for a fresh parse, so a binary format could save a few more milliseconds |
| 2026-11-24 | Statuses are joined from all saved terms of the language in one query, not an `IN (...)` list of the chapter's words | One simple query, with no SQLite parameter limit to worry about; 0.2 ms for a 10,000-word chapter against 3,000 terms |
| 2026-11-24 | A token takes the style (italic, bold) of the span where it starts | A word split across styles is rare, and splitting the token would break its term key |
| 2026-11-24 | Choosing "new" in the word sheet un-saves the word (`forget_term`); `save_term` refuses the New status | A word with no row is new, so un-saving is the only honest way back. The Anki card stays, as decided for deleted terms |
| 2026-11-24 | "Mark rest of chapter as known" starts at the current block and only adds unsaved words | Words already being learned must not jump to known by accident |
| 2026-11-24 | DeepL is the only translation service; LibreTranslate and MyMemory are not built | Chosen by Christoph: DeepL's free tier is enough for one main user and its quality is the best. The `Translator` trait keeps adding another service cheap |
| 2026-11-24 | Free alternatives, for later: offline Wiktionary dictionaries (step 23) for single words, Bergamot for offline sentence translation, or a local model through the AI provider (step 22) | All free and private; the offline dictionary is the best free path for word lookups |
| 2026-11-24 | The translation cache is keyed by normalised text, both languages and provider (migration V5 replaces the V1 table); AI explanations will get their own table | Fixes the language-pair collision found in the review. Storing the text itself avoids a hash function and collisions |
| 2026-11-24 | The HTTP client ignores proxy environment variables and uses bundled Mozilla root certificates (rustls with ring) | Same behaviour on a phone and in tests; ring cross-compiles for Android without CMake |
| 2026-11-24 | The DeepL client follows DeepL's `OpenAPI` spec 3.17.0 (pasted by Christoph): word lookups pass their sentence as `context`, which is part of the cache key; 429, 529 and 5xx are retried twice with backoff, 456 and 400 never; errors show DeepL's `message` and `X-Trace-ID` | `context` gives "translation in context" (PRD F11) without being billed. Retries and messages follow DeepL's own guidance |
| 2026-11-24 | The offline French → English dictionary (step 23) is baked into a `personal` Gradle flavour only; a `public` flavour ships without it | Measured at 43 MB as SQLite (14 MB gzipped), well within Christoph's 100 MB budget for his own build, while keeping the public APK small. Built by `dictgen` from kaikki.org Wiktionary data (CC BY-SA, credited in the app) |
| 2026-11-24 | The Android project is written by hand, not generated by Android Studio, and built in CI | Android Studio is not available. GitHub's runners have the SDK and NDK, so CI builds the APK; Kotlin tests run on the JVM through JNA, calling the real Rust library |
| 2026-11-24 | Android Gradle Plugin 8.13 (not 9.x), Kotlin 2.2, Compose BOM 2025.12, compile and target SDK 35, package `io.github.chflick.allreads` | AGP 9 changed the build DSL a lot; 8.13 is the last well-known line and matches the Gradle 8.14 wrapper |
| 2026-11-24 | Gradle builds the Android libraries only for APKs (merge task), and bindings plus a host build for every build | JVM unit tests then run without the NDK |
| 2026-11-24 | `AllreadsError` fields are called `reason`, never `message` | A `message` field clashes with Kotlin's `Exception.message`, and the generated bindings fail to compile. Found by the first Kotlin test |
| 2026-11-25 | Screens reach Rust only through a `Repository` that runs every call on `Dispatchers.IO`; one ViewModel per screen; navigation is a remembered "open book id", with no navigation library yet | Two screens do not need a navigation library. Keeping Rust behind one class makes the threading rule hard to break |
| 2026-11-25 | New words are underlined as well as coloured, and covers are decoded with `BitmapFactory` (no image library) | PRD accessibility: colour must not be the only cue. One small cover per book does not need Coil |
| 2026-11-25 | The reader shows one sentence per row with its own translate button, and a word drawer that opens half-height and pulls up for more; the app has three tabs (Library, Words, Settings) | Christoph's design. Sentence rows make per-sentence translation natural; the half-open drawer keeps the text visible |
| 2026-11-25 | The DeepL key is encrypted with an AES-GCM key held in the Android Keystore; only ciphertext is stored, in `SharedPreferences`. Other settings live in plain `SharedPreferences` | The Keystore key never leaves secure hardware. `EncryptedSharedPreferences` is deprecated, and DataStore is not needed for a few values |
| 2026-11-25 | Material You colours on Android 12+, a serif reading font, and darker status colours in dark mode; the read-aloud buttons wait for step 25 | A cleaner look without custom design work; light text on light highlights would be unreadable |
| 2026-11-25 | Built-in languages are refreshed from the presets on every start unless the user edited them (`edited_by_user`, migration V6); supersedes "added only if missing" | Otherwise preset fixes (like the German and Spanish word characters, or French elision) never reach existing installs |
| 2026-11-25 | German and Spanish use the full Latin word-character range (`À-ÖØ-öø-ȳ` plus `ẞ`), like French and English | Their old classes split loanwords such as "Café", "naïv" and "garçon" |
| 2026-11-25 | Re-saving a term without a parent keeps its existing lemma link | The word drawer re-saves terms; it must never unlink a word from its lemma |
| 2026-11-25 | The app's version comes from the Rust workspace's `Cargo.toml` (Gradle reads it into `versionName` and `BuildConfig`) | One version number; the Kotlin test checks that Rust and the app agree |
| 2026-11-25 | AnkiDroid: the deck is chosen in Settings; a card's sentence translation reuses the one shown while reading, with an opt-in Settings option to fetch it from DeepL when saving; tags are `allreads`, the language code and a book tag | Chosen by Christoph. Reusing avoids spending DeepL quota on every saved word |
| 2026-11-25 | Use AnkiDroid's API library (LGPL v3, from JitPack), falling back to its ContentProvider if the library can't be fetched | LGPL is fine for a separate library in an MIT app; the ContentProvider is what the library wraps |
| 2026-11-25 | v1 order: phone smoke test, AnkiDroid, read-aloud, offline French dictionary, phrases | From a grilling session with Christoph. Read-aloud moves ahead because it was in his reading-view sketch and is mostly Kotlin |
| 2026-11-25 | Untapped words stay new until marked (manual "mark the rest as known" only); five learning levels plus Known and Ignore; meanings in English | Christoph's choices. English keeps DeepL, the Wiktionary dictionary and Anki cards in one language |
| 2026-11-25 | New words get a thin, faint underline drawn by the app, with no fill and no full-strength underline | With manual marking most words on a page are new; Compose's own underline is as loud as the text |
| 2026-11-25 | Parallel mode is dropped; AI "Explain", the book browser and reading stats are deferred past v1; backup stays at step 26 | Per-sentence translation covers parallel reading. The deferred features are conveniences; Anki keeps cards safe meanwhile |
| 2026-11-25 | EPUB pages without text (covers, title pages) are not chapters; a book's stored chapter list is repaired when it opens if it no longer matches the file | Found in the first phone test. Repairing on open fixes books imported earlier without asking the user to re-import |
| 2026-11-25 | A new DeepL key is checked at once with `GET /v2/usage`, which costs no quota, and Settings shows the month's usage | Christoph asked for a check after saving a key. The usage format is from DeepL's documented v2 API and was not in the pasted spec |
| 2026-11-25 | The DeepL key check falls back to translating "ok" (2 characters) when DeepL refuses the usage endpoint; only refusing both counts as a rejected key | A scoped key can be allowed to translate but not to read usage, which made a working key look rejected |
| 2026-11-25 | Anki cards are sentence mining: one sentence card per word (word bold on the front), with an optional word card in Settings; supersedes "both card templates" | Christoph's choice. Context makes words stick and settles ambiguous words; two cards per word would double reviews |
| 2026-11-25 | Cards speak through Anki's `{{tts}}` tag now; audio files on cards come with read-aloud (step 25). One note type per language, because the tag needs a fixed locale | The tag needs no files or storage and works in AnkiDroid and desktop Anki |
| 2026-11-25 | Talk to AnkiDroid through its documented ContentProvider (`FlashCardsContract`) instead of its `api` library | The library is only on JitPack, which this cloud session cannot reach, so builds here would fail. It is a thin wrapper over the same provider, so nothing is lost and no dependency is added |
| 2026-11-25 | Use AnkiDroid's API library (`com.github.ankidroid:Anki-Android:api-v1.1.0` from JitPack, limited to that group) after all; supersedes calling the ContentProvider directly | JitPack is now reachable. It is what other apps use (e.g. AnkiAI-Cards), handles differences between AnkiDroid versions, and saves us relying on provider column names |
| 2026-11-25 | Every push to `main` that passes CI becomes a GitHub pre-release (`v<version>-build.<run>`) with the APK attached; `versionCode` is the CI run number | Christoph asked for it, to install new builds on the phone without digging through Actions artifacts. It is the debug build with the fixed key, so updates install over each other |
| 2026-11-25 | Drop step 20 (`.apkg` and CSV export) from v1 | Christoph uses AnkiDroid, which syncs to desktop Anki through AnkiWeb; backup (step 26) covers getting data out, and `.apkg` risked a second SQLite copy clashing with `rusqlite` |
| 2026-11-25 | Read-aloud v1 speaks the tapped word and single sentences with Android TTS: playing row tinted, no auto-scroll, speed slider, voice picker per language, speak-on-tap off by default; no chapter playback, no audio files on cards; a `Speech` interface keeps room for cloud voices | Christoph's choices in the read-aloud interview. One word or sentence at a time is what he uses; cloud voices cost money and network |
| 2026-11-25 | The offline dictionary (French → English first) is downloaded on demand from a `dictionaries` GitHub release and can be removed; no bundled `personal` flavour. Built by a hand-run workflow; Kotlin downloads, Rust verifies, installs and looks up | Christoph's choice: keeps the APK small and lets each user decide. Verifying in Rust means a broken or partial file is never opened |
| 2026-11-25 | The repository is public; a step 26a makes it presentable (description, topics, README with screenshots, contributing files) before v1.0 | Christoph made it public so the app can download dictionaries from releases without a login. A history scan found no secrets; the commit email and the shared debug keystore are public, and a release key comes at step 27 |
| 2026-11-25 | A capitalised tapped word is sent to DeepL in lower case when the offline dictionary knows a lowercase common word for it ("Pierre" → "pierre"); names and words without a dictionary are sent as they are | DeepL's `context` is only a hint: a lone capitalised word comes back as a name, as in title-case headings like "D'un Coq et d'une Pierre précieuse" |
| 2026-11-25 | Step 24 suggests phrases from the dictionary's multi-word entries when a word is tapped, alongside long-press and drag | Christoph's choice; selecting by dragging is fiddly on a phone, and the dictionary already knows common phrases |
| 2026-11-25 | Backup (F27) leaves v1 and goes on a "Roadmap after v1" list with the book browser, stats, AI Explain and other deferred ideas; steps 21 and 22 are marked done and deferred | Christoph does not need backup; his cards live in AnkiDroid. v1 is now step 19's phone check, 26a and 27 |
| 2026-11-25 | README screenshots are rendered on the JVM by Paparazzi 1.3.5 from sample data, with the layout engine of Android 14 (`compileSdkVersion = 34` in the test environment) | No emulator or phone needed, and they can be re-rendered after UI changes. Paparazzi 2.0 alphas clash with AGP 8.13, and 1.3.5's Android 14 engine lacks a drawing method Compose calls when it believes it runs on 15 |

## 2026-11-26: a status chip saves the word

In the word drawer, tapping a status chip saves the word at once and the drawer stays open; the Save button is gone. Text typed afterwards (translation, notes, lemma) is saved when the drawer closes. A word that only had text typed into it is saved at level 1 on close. Just opening a word to look at it saves nothing. Why: reading becomes "tap a word, tap a level, read on", and swiping the drawer away no longer loses what was typed. The AnkiDroid card is created on the chip tap and updated with later edits. The sentence buttons (read aloud, translate) stay as they are.

## 2026-11-26: the app's own colours

The app uses its own navy and amber colours, taken from the icon, instead of the wallpaper's colours. Wallpaper colours (Android 12+) are an opt-in switch in Settings → Appearance. Learning levels are one amber hue that fades from level 1 to level 5, and new words get a dotted underline. Why: the app looks the same on every phone and matches its icon, and the reader's colours stay easy to tell apart.

## 2026-11-26: meanings in the book's language, translations on reveal

A setting (Settings → Dictionaries, off by default) makes the word drawer show synonyms in the book's language and the dictionary forms, and hide the DeepL translation, the English definitions and the translation field behind "Reveal translation". DeepL is still asked in the background, so revealing is instant and saved cards still get the translation. Synonyms come from the English Wiktionary (kaikki.org), stored in a new optional `synonym` table in dictionary files. The table is additive, so the format stays 1: old files work without synonyms, and old apps ignore the table. Real monolingual definitions (from the French Wiktionary) are on the roadmap.

## 2026-11-26: learning features

- **Difficulty** is the share of a book's running words that are not saved at all ("new"). Learning words count as not new. The dot's thresholds (5 % and 12 %) follow the usual advice that 95–98 % known words is comfortable reading for learning. Word counts per book are stored once (`book_word`), so the share is one query as words are saved.
- **Progress** is stored as one row per language and day (`word_count_day`), rewritten whenever words are saved, forgotten or marked known. History starts on the day of the update; there is no way to reconstruct earlier days.
- **Web articles** are imported as TXT books: the core picks the article out of the page (title, language, paragraphs) and the app writes it as a text file. No reader-mode service is involved; the page is fetched by the phone.
- **Double tap** raises a learning word one level (5 → known) without the drawer, keeps the card's sentence, and offers Undo. It is a setting (on by default) because Compose must wait for a possible second tap before handling a single one.

## 2026-11-26: names and word forms in the difficulty

Names are left out of a book's share of new words and get no "new" underline in the reader; a form ("lisait") counts as known when its dictionary form ("lire") is saved, but only in the share: the reader keeps colouring each spelling on its own. Why: the share should say how much there is to learn, and names and inflections inflate it; colouring forms by their lemma would hide forms a learner may not recognise. Linking forms into one word in the reader and for cards is on the roadmap as "Word families".

## 2026-11-26: importing words from Anki

Import is for colouring the reader and avoiding duplicate cards, not for managing Anki cards: Allreads never edits imported notes and never sends words imported from Anki to AnkiDroid. Otherwise imported words are regular words (editable, re-levelled, forgotten as usual) with a badge saying where they came from. Sources in order: AnkiDroid on the phone, text/CSV, `.apkg`. The word field (and an optional meaning field) is picked by hand per note type with cleaned samples; cleanup strips HTML, media, brackets, anything after a separator, and a leading article. Status is one chosen level, or follows Anki's review progress (mature → Known). The more known status always wins; re-imports add and upgrade, never remove. The import sits in the Words tab's menu. Plan: IMPLEMENTATION_PLAN, "Import words from Anki".

## 2026-11-27: design review

The changes from the design review were all taken (see POLISH). Words list swipes: left raises a level (as the reader's double tap), right forgets the word (its AnkiDroid card stays); both need half the row's width and offer Undo. Undo after a forget restores the word's level, translation, notes and dictionary form, but not its card sentence or import badge. (Changed later on 2026-11-27: the core keeps a forgotten word for a day, and Undo brings it back whole, card link included.)

## 2026-11-27: forgetting a word suspends its Anki card

Forgetting a word in Allreads (drawer or Words swipe) suspends the cards Allreads made for it in AnkiDroid and tags the note `allreads-forgotten`, so it stops coming up in reviews but keeps its history. Cards of words imported from Anki are never touched. The suspension waits a minute (the Undo window) and goes through the sync queue, so Undo or saving the word again in that time leaves the card alone. AnkiDroid's API can suspend and delete but not un-suspend (checked in its `CardContentProvider`), so a word saved again after its card was suspended gets a fresh card and the suspended one is deleted. Settings → AnkiDroid offers "Delete them from AnkiDroid…" for all forgotten cards at once, with a confirmation. No "delete instead of suspend" setting for now.

## 2026-11-27: feature branches and preview builds

Bigger features (starting with "Find a book") are built on `feature/…` branches and merged into `main` when done, so `main` keeps shipping. CI checks every branch push and keeps its APK as a workflow artifact. Branch builds are "Allreads Preview" (`io.github.chflick.allreads.preview`), which installs next to the normal app with its own library, so a branch's database migrations never touch the real data; it shares AnkiDroid's note types and cards. Only a pushed `preview-*` tag publishes a GitHub pre-release, to keep the Releases page tidy.

## 2026-11-27: finding new books

A "Find a book" screen searches a per-language catalog of public-domain books, built by a hand-run workflow and downloaded like the dictionaries, so searching and the difficulty comparison work offline and nothing about the reader's vocabulary leaves the phone. Live search through a web service was rejected for that reason. Each catalog book carries word counts made with the core's own counting (names left out, forms grouped under their dictionary form), so the app can say how much of a book is new to the reader without downloading it. French first, from Project Gutenberg; newer public-domain sources (for France, authors who died before 1956: French Wikisource, the Bibliothèque numérique romande) to be checked for their terms later. A catalog of 5–15 MB per language is fine. Plan: IMPLEMENTATION_PLAN, "Find a book".

## 2026-11-27: book sources and catalog format for "Find a book"

Checked by querying each source. **French Wikisource comes first**, ahead of Gutenberg: its OPDS feed lists 9,335 texts ready for export (CC BY-SA 3.0, with EPUBs from its export tool), 3,240 of them from 1900–1949, which answers the wish for newer books (Arsène Lupin, Colette, Proust, *La Guerre des boutons*). Gutenberg follows in the same catalog. StoryWeaver (1,496 French children's stories with reading levels) is the planned beginners' shelf once its licence and downloads are checked. Open Library, LibriVox and data.bnf.fr add information (covers, popularity, audiobooks, death years) but no books. Not used: Open Library's own ebooks (scans or DRM loans), Gallica (blocks automated access), and the Bibliothèque numérique romande and Ebooks libres et gratuits (non-commercial terms).

The catalog keeps every word exactly, as one packed blob of word counts per book (about 2 bytes per word), instead of SQLite rows and instead of dropping words met once. Measured on 20 novels: 18 KB per book; leaving out words met once would have miscounted 5–6 % of a book's words, as much as the "fits me" threshold.

## 2026-11-27: Find a book merged before its book list exists

The app side of Find a book (book lists, the screen, Get) is merged into `main` now, although no book list is published yet: the real French list needs the books downloaded and counted, which waits. Until a list is published, the screen says so, and Settings shows no "Book lists" part. Left for the roadmap with the list itself: the phone check, what to do when a list was counted with other rules or another dictionary than the app has (the count stamp), subject chips, and ranking by common words for beginners. "Best fit" for now: books at most 5 % new first, those teaching the most words ahead, then the rest by share of new words.

## 2026-11-27: vocabulary check from Lexique, tuned against wrong "known" marks

The vocabulary check uses Lexique 3.82 (CC BY-SA 4.0) for French word frequencies and FrequencyWords (OpenSubtitles) for other languages, packed into the dictionary download. Sources plug in through one interface in dictgen and end up in the same table, so adding a provider later touches nothing else. It aims at few wrong marks rather than many marks: made-up words correct for over-claiming, only bands known at 90 % or more are marked, "no" answers stay new, and an unreliable result marks only the words answered "yes". Marked words are known (no Anki cards), carry the source "Vocabulary check", and can be undone. Plan: IMPLEMENTATION_PLAN, "Vocabulary check".

## 2026-11-27: vocabulary check, after an accuracy review

Checked against the real French ranks. One curve for all words stays: cognates (about 40 % of the words from rank 500 on) do not lower the accuracy of the safe choice, while separate curves for cognates and other words marked more at about 95 % right. Made-up words must use only letter sequences common in real words and must not be one letter from a common word, so a "yes" to one really is a guess. An unreliable result (more than 30 % "yes" to made-up words) offers nothing and asks for a retake, rather than marking the "yes" answers.

## 2026-11-28: OkHttp for downloads

The dictionary list loaded quickly in the phone's browser but took very long in the app. Android's `HttpURLConnection` tries a server's addresses one after another, so a broken route (most likely IPv6 on that network) cost a full timeout before the next address. OkHttp (Apache 2.0) tries IPv4 and IPv6 at once and uses whichever answers first, so all downloads now go through it (`HttpFetcher`). Version 5.3.2: newer versions need a newer compile SDK than the project uses. Moving the files to other storage (Cloudflare R2, GitHub Pages) was considered and dropped, as the server was never the slow part.

## 2026-11-29: word forms follow their word, without saving them

A word list of dictionary forms coloured few words in books, as every form was new. Instead of saving each form as a word (thousands of rows, a cluttered word list, cards to avoid), the reader gives a form without a level of its own the level of its dictionary form, looked up when a chapter opens. It is on by default and can be switched off in Settings; each import also chooses for its own words (`term.forms_follow`). The vocabulary check still saves forms, grouped under their word in the list.

## 2026-11-30: dictionary forms by likelihood; difficulty and Find a book as the reader colours

Wiktionary links many words to several dictionary forms (affixes, Old French, pronoun paradigms), and taking the first alphabetically gave "elles" → "-eau" and "est" → "estre". A word's dictionary form is now the most common plausible candidate by word frequency, with a word that is more common itself, or has meanings of its own and no far more common candidate (×10), staying itself. The drawer's suggestion and book counting use the same rule; Words → Check forms flags only stored forms the dictionary does not back (never a plausible one like "suis" → "suivre").

Book difficulty and Find a book's estimate now take the levels the reader shows: forms follow their word only with the switch on and for words whose import allowed it, a saved form passes its level on to its dictionary form's other forms, and ignored words pass nothing on (before, an ignored dictionary form made its forms count as known). So the three numbers agree.

Rejected: saving only dictionary forms for the vocabulary check. Its forms come from the frequency source (Lexique), which links more forms than the dictionary's cautious pick, and stored forms work with the switch off and before a book is counted.

## 2026-11-30: book lists first without word counts

The French book list is published from Wikisource's catalog feed alone, so no book is downloaded to build it: 8,225 finished texts with title, author, year and EPUB link. Find a book shows them as "words not counted yet" until counts come (a later step that downloads each book once); a book is counted as soon as it is imported. Parts of larger works (sub-pages) are left out, as the feed gives no length and they are mostly single poems or plays.

## 2026-11-30: book list counts per dictionary form, top 20,000

Counting every word form of 8,225 books would make a ~40 MB download. Measured on 200 sample books: counts per dictionary form, for the 20,000 most common across the list, are a third of the size and give the same share of new words for readers knowing up to 15,000 dictionary forms (words beyond count as new, which they almost always are). Storing only which words occur, without counts, was rejected: up to 26 points off for beginners. With "forms follow their word" switched off, a book list still judges forms by their dictionary form, as it no longer keeps them apart.

## 2026-12-01: list rules and settings in the core

Before backup and a possible iOS app, the rules that decide what a list shows moved from Kotlin into the core: settings (one JSON value in the `setting` table, so a backup of the database carries them), difficulty bands, library and book-list arranging, the word list, and chapter stats. The core keeps each list's last load (`list_terms`, `catalog_books`) so the app sends only the view (search, filters, order) and gets ids back, instead of sending thousands of words on every keystroke. Alphabetical order folds accents ("été" with "ete") rather than following the phone's collator, so both platforms agree. Kotlin keeps labels, layout and anything tied to Android (TTS, AnkiDroid, the Keystore).

## 2026-12-01: backups as one zip with a database snapshot

Test builds and releases are signed with different keys, so moving to 1.0 means uninstalling, which deletes the data. A backup is one zip the reader saves where they like: `backup.json`, a `VACUUM INTO` snapshot and the book files, with paths stored relative to the data folder. Dictionaries and book lists are left out (they can be downloaded again) and the DeepL key is never in the database. Restore replaces everything rather than merging, after a confirm, and restarts the app: merging words from two phones would need rules for every table and is not needed for moving. Android's own Auto Backup was not used: it depends on a Google account, has a 25 MB limit and does not help across differently signed builds.

## 2026-12-01: elided words keyed as their full word

French elisions ("s'", "c'", "l'", "qu'") were their own words, so each one was a new word to learn and counted in "% new" even for a reader who knows *se* and *ce*. The preset now names the full word for each prefix (`elision_prefixes = "l=le|s=se|…"`) and the token is keyed as it; the text on the page is unchanged. "l'" stands for *le* or *la* and "s'" in "s'il" for *si*; keying them as *le* and *se* is right almost always and the dictionary entry still helps. Phrases are keyed with the full word ("de une pierre"), the same from a saved phrase and from the page. Dropping elisions from colouring and counts was rejected: "qu'" and "jusqu'" are worth looking up.

## 2026-12-01: AI Explain through OpenRouter, behind a provider trait

Explain starts with OpenRouter only, since its free models make the feature usable without paying, and it speaks the OpenAI-compatible API that most hosts and local servers share. Providers sit behind an `AiProvider` trait so others (Anthropic, a local model) can be added or swapped without touching prompts, parsing or the cache. The answer is in the reader's native language unless a setting says otherwise, and does not name the model, which is chosen in Settings. It is asked for from the drawer and the sentence's translation panel rather than a new button on every row.

## 2026-12-01: settings read on the main thread at start

The rule is that Kotlin calls the core on `Dispatchers.IO`. Reading the settings at start is the one exception: the theme, reader font and page colour are needed before the first frame, or dark-mode readers see a white flash on every start. It is one row of under 1 KB from a database that is already open, well under a millisecond; on the first start after the upgrade it also writes the moved settings once. Changes are written on a single background thread, in order. Holding the splash screen until the settings load on IO was rejected: every screen would have to handle "settings not loaded yet" to save less than a millisecond.

## 2026-12-01: Google Gemini as a second Explain provider

Google's free tier covers its Gemini chat models, so it is a second way to use Explain without paying. It goes through Google's OpenAI-compatible endpoint, so it reuses the same client rather than a new `AiProvider`; only the model list (no prices, many models that do not chat) and the wrong-key answer differ. Each provider keeps its own key, so switching never sends one provider's key to another.

## 2026-12-01: streamed Explain answers through a listener

Streaming is tried next to the whole-answer way, behind an experimental setting, to see whether it is worth keeping. The answer crosses the FFI several times a second through a listener Kotlin implements, against the "few coarse calls" rule; it is throttled to at most one call per 150 ms and only for this feature. The core stays synchronous: the listener is called on the thread Kotlin started the request on (`Dispatchers.IO`), and returns false to stop it. UniFFI's async support was not used, as one callback does the job with less to learn. Streamed answers ask for headed sections instead of JSON, since a half-written JSON object cannot be shown.

## 2026-12-02: sentence cards decided (plan "Sentence cards")

These settle the questions the plan left open, as the owner decided them.

- **A card added by hand is always queued for AnkiDroid**, at any level, including for a word imported with a card in Anki. Why: the owner decided a hand-added card is a deliberate choice.
- **The automatic first card is made at any level but queued only at levels 1 to 4**, and never for a word imported with a card in Anki (no duplicate card). Why: the owner decided the automatic card follows today's levels rule, and a known word still keeps the sentence it was saved from (review fix, 2026-12-02). A word that later moves to levels 1 to 4 has its never-sent cards queued, as a word did before cards.
- **Deleting a card already sent to AnkiDroid suspends its note**, as forgetting a word does. The suspension's term key is empty, so saving the word again does not cancel it. Why: the same rule the owner chose for forgetting a word.
- **Notes belong to the card.** The Words editor edits notes per card. Explain's "Save to notes" writes to the card of the sentence the drawer shows, else to the word's first card, else to a new card for that sentence.
- **Changing a word's level never changes its cards**, and saving a word again queues nothing. Editing a card queues it, so its note is updated.
- **The old context and notes columns stay on `term` and `forgotten_term`** (unused), so backups from before sentence cards still restore. Why: the owner decided the old columns stay, so older backups restore.

## 2026-12-02: streamed Explain answers by default

After the phone test, streaming stays and becomes the default. The preference was renamed to `explain_whole` (off by default) instead of flipping `stream_explain`'s default, because a stored `false` could not be told apart from a choice: everyone gets streaming, and turning it off waits for the whole answer.

## 2026-12-02: voices behind a provider trait, phone engines chosen in the app

Read aloud can use natural voices: online (ElevenLabs, Gradium) and local. Like Explain, the services sit behind a `VoiceProvider` trait in the core, which fetches and caches the audio; Kotlin only plays files. On-phone neural voices such as Maise install themselves as Android text-to-speech engines, so rather than a special integration Allreads lets the reader pick any installed engine. A local server is supported through the OpenAI-compatible `/audio/speech`, which most self-hosted voice servers offer. "Before and after a chapter" was dropped from the roadmap at the owner's request.

## 2026-12-03: card audio through a second note type

AnkiDroid's API cannot add a field to an existing note type, so sentence audio comes with a new note type "Allreads v2 (Language)" with an Audio field. Each sent note remembers its version; old notes keep working, and the reader can recreate all of Allreads' notes as v2. A recording, once in Anki, is never replaced, even when the voice changes. When the voice fails, the reader chooses between the phone's voice and waiting.

## 2026-12-05: German, with split verbs built in now

German comes with its own rules rather than a bare preset. Separable verbs are built in from the start, because a word in two places changes how tokens map to saved words; they reuse the reader's phrase marks (one id on both tokens), so no new FFI type was needed. Detection is conservative (the particle must end the clause, the joined verb must be known or saved). Cards show a noun's article and plural by default, for French as well, from a new optional table in the dictionary file (no format bump: older files have none and show no article). German Wikisource has no export feed, so the German book list comes from Project Gutenberg's catalog.

## 2026-12-05: dictionary readings stored once, behind a view

The German dictionary was 96 MB installed, 60 MB of it grammar tags: 441,000 form rows but only 2,101 distinct tag texts (a German adjective form has a dozen readings). Each distinct text is now stored once (`reading`), with `form_link` pointing to it, and `form` became a view with the old columns. Measured: German 96 → 33 MB installed (15.4 → 12.2 MB download), French 45 → 30 MB, and lookups as fast as before. Chosen over a format bump with the app reading the new tables directly (same size, but every installed dictionary would have to be downloaded again), over shorter adjective readings (loses information, and gains less), and over storing lemmas once (0.5 MB). Switching the download from gzip to xz would save another 30 % (12.2 → 8.4 MB) and stays open; it needs a decompressor in the app.

## 2026-12-07: dictionaries and book lists download as xz

Downloads switch from gzip to xz (`xz -9e`), about a third smaller (German measured 15.4 → 10.1 MB on an older build). The app unpacks with the `liblzma` crate, which builds xz's C library for each Android ABI; chosen over the pure-Rust `lzma-rs` for unpacking speed on the phone. The installer still takes gzip, told apart by the first bytes, so nothing breaks during the switch. Old app versions are not supported (they would fail to install an xz file). Build stamps gain the time of day, so a rebuild on the same day shows "Update available".

## 2026-12-07: definitions in the book's language as a second, smaller file

Definitions in the book's language come from that language's own Wiktionary (kaikki.org extracts every edition) as a separate download (`fr-fr`) next to the dictionary to English, rather than a second full dictionary: forms, frequencies, articles and the vocabulary check stay with `fr-en`, which already works, and the other edition tags forms differently. The file keeps only words `fr-en` knows (the app reaches definitions through it), which took French from 98 MB to 22 MB installed (6.3 MB download). The same file format is reused, so installing and opening need no new code; the app tells the two apart by the pair (`fr-en` vs `fr-fr`). Definitions are shown in the drawer, not put on cards.

## 2026-12-07: meaning questions in the vocabulary check, scored to only lower

Made-up words catch guessing but not a reader who honestly recognises a word without knowing it. After the yes/no rounds the check now asks 6 words answered "yes" with four meanings. Their answers can only lower what is marked: a wrong pick is a "no", and the share of right picks caps how real the other "yes" answers are from that band on. Chosen over letting right picks raise the curve (the check aims at few wrong marks) and over a meaning question for every "yes" (too long). Tuned on simulated readers: asking first in the band where the chance of knowing falls below 95 % (asking the band before it wasted the questions on words the reader knows fully), 6 questions rather than 8, and 2 right picks added before scoring, so one slip costs a careful reader 3–8 % of the marks while readers who say "yes" to 60 % of the words they have only seen get about a third fewer wrong marks.

## 2026-12-07: word frequencies from books as well as subtitles

German and Spanish were ranked by film subtitles only (FrequencyWords), which puts "okay" and "corten" (cut!) above words every novel uses. The Dictionaries workflow now averages them with 300 Project Gutenberg books in the language, counted with the app's own rules, each book weighing the same and a word kept only when in two books. Chosen over Gutenberg alone (mostly 19th-century writing, which would push modern words down), over the Book lists workflow's cached counts (an Actions cache expires after a week unused, and the dictionaries would then depend on a book-list run), and over larger corpora such as Google Books n-grams (gigabytes to download per language). French keeps Lexique, which already mixes books and films.

## 2026-12-15: Auto Backup off; API keys kept on passing Keystore errors

The manifest had `allowBackup="true"`, contrary to the backup decision above, so Android copied the database, books and encrypted API keys to the cloud and to new phones. It is now off; the in-app backup is the way to move. A saved key is now only removed when it can never be decrypted (bad tag, invalidated key, corrupt value); a passing Keystore error keeps it. The voice-list cache is keyed by the key's hint, not a hash of the key. Only saving creates the Keystore's AES key, and only when its alias is absent; reading never does, so a glitch can't replace the key. An absent alias means the saved keys are lost; an alias that can't be read this time keeps them.

## 2026-12-21: the database writes ahead to a log

The database now uses SQLite's write-ahead log with `synchronous = NORMAL`, instead of the default rollback journal. The reader saves often (every level, every scroll position), and the log needs far fewer waits for the phone's storage. The price: a power cut can lose the last save, though never damage the file. Backups are not affected: they are written with `VACUUM INTO`, and a closed database is one file again.
