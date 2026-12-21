# Implementation plan

Nov 23, 2026 · Christoph Butz

## How to use this plan

There are 27 steps in 6 phases, and each step is sized for an evening or two. Each one ends with a **Done when** check, and most say which Rust concept it teaches.

- Do the steps in order; each one builds on the last. Phase 2 ends with the MVP and phase 3 with daily-use Anki.
- Write logic and tests in `crates/core` first, expose it through `crates/ffi`, then build the screen.
- Keep the FFI surface small: a few coarse calls returning plain records, never chatty per-word calls.
- Core code is synchronous; Kotlin calls it on `Dispatchers.IO`. Move to UniFFI async only if a step needs it.
- References: [The Rust Book](https://doc.rust-lang.org/book/), [Rustlings](https://github.com/rust-lang/rustlings), the [UniFFI user guide](https://mozilla.github.io/uniffi-rs/) and the [AnkiDroid API wiki](https://github.com/ankidroid/Anki-Android/wiki/AnkiDroid-API).

## Status and next work items (as of 2026-11-24, kept as history)

This section and the next one record how v1 was planned. The app has shipped since; `PROGRESS.md` says what is done.

Android Studio is not available yet, so the Rust side runs ahead of the plan order. Device and Gradle checks for steps 1, 2, 3, 5, 6 and 7 stay open and are batched for when the Android project exists. Step 8 is done; see `PROGRESS.md`.

The biggest open risk is that the M0 pipeline (Rust built for Android, called from Kotlin) is still unproven. The next items, in order:

1. **Android libraries in CI.** Add a job that runs `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 build --release` with the NDK preinstalled on GitHub's Ubuntu runner (check that it is there on the first run). Bundled SQLite and zip compile C code, so this is the first real test of the cross-build.
   - **Done when** CI builds all three `.so` files. This is step 1's check, run in CI instead of locally.
   - *Done 2026-11-24:* the runner had NDK 30 preinstalled; the release libraries are about 7.4 MB (arm64) and 5.4 MB (armv7) before stripping.
2. **Step 9, Rust side.** See the additions under step 9 below.
   - **Done when** a Rust test imports the EPUB fixtures, reopens the database, and lists them with title, language and position.
   - *Done 2026-11-24:* see `library::tests` and the `App` tests in `crates/ffi`.
3. **Step 10, text pipeline.** See the additions under step 10. *Done 2026-11-24.*
4. **Step 11, `open_chapter`, Rust side.** Includes the chapter cache and the benchmark. The 300 ms check on a phone stays open. *Rust side done 2026-11-24.*
5. **Step 13, Rust side.** `App::save_term`, plus "mark rest of chapter as known" (F8) as one batch call. *Done 2026-11-24.*
6. **Step 14, translator.** Tested against a local mock HTTP server; real calls need a key. *Rust side done 2026-11-24, DeepL only.*

Android work to do in one batch once Android Studio is available: step 2's project, step 5's Gradle task and phone check, the Kotlin checks for steps 6 and 7, then the screens for steps 9, 12 and 13.

## v1 scope and order (settled 2026-11-25, after a grilling session)

1. **Phone smoke test** of the CI APK, and fixes. First run done 2026-11-25; its bugs are fixed (see `PROGRESS.md`).
2. **AnkiDroid** (steps 17a, 16, 17b, 18, 19), as planned in Phase 3. Step 20 (export) was dropped.
3. **Read-aloud** (step 25): a play button per sentence and a speak button in the word drawer. Done 2026-11-25.
4. **Offline French→English dictionary** (step 23), downloaded on demand in the app (decided 2026-11-25).
5. **Phrases** (step 24).

Kept as they are: untapped words stay new until marked (only "Mark the rest of this chapter as known"); five learning levels plus Known and Ignore; meanings in English (DeepL, dictionary and Anki agree); per-sentence translation only.

Dropped: parallel mode (the translation half of step 21; per-sentence buttons already cover it).

Deferred past v1: AI "Explain" (step 22), and all of step 26: the book browser, stats and backup. All but stats have been built since. See "Roadmap after v1" below.

**What is left for v1 (2026-11-25):** step 19's phone check, then 26a (make the repository presentable) and 27 (release).

## Roadmap after v1

Ideas kept for later, roughly in order of interest. None is planned in detail.

- **Sentence cards** (planned 2026-11-26, first after v1; see the plan below): a word can have several cards, one per sentence and meaning.
- **Import words from Anki** (planned 2026-11-26; see the plan below): words studied in Anki show as known or learning in the reader, without duplicate cards.
  - Later (2026-11-27): recent AnkiDroid versions expose each card's interval, queue (suspended) and FSRS stability in the provider's card columns (`FlashCardsContract.Card.INTERVAL`, `RAW_QUEUE`, `FSRS_STABILITY`). Reading those would give exact levels instead of the `prop:ivl>=…` search buckets. Older versions lack the columns, so keep the searches as the fallback.
- **Find a book** (planned 2026-11-27; the app side merged into `main` the same day; see the plan below): search public-domain books by title, author and subject, ranked by how well they fit the words you know. Open items, roughly in order:
  - **The real French book list** (plan step 5): read Wikisource's OPDS feed, download and count the books politely, leave out short pieces, add LibriVox and Open Library information, and a hand-run workflow that publishes it next to the dictionaries. Waits until downloading the books is fine. Until then the screen says no lists are published.
  - **Phone check** (plan step 6): find, get and read a book; compare the predicted share of new words with the library card's after import.
  - **Count stamp mismatch:** a list records the rules and dictionary it was counted with, but the app does not compare that with its own. Decide what to do when they differ (for example without the dictionary installed, forms then count as new in the library but not in the list): a note on the screen, or a newer list.
  - **Subject chips:** filter by subject (stories, novels, plays, children's books). Needs cleaned-up subjects from the sources first.
  - **Best fit for beginners:** until the reader knows about 1,000 words, rank by how common a book's words are in general instead of by the share of new words.
  - **Hide the menu item** until a book list is published or installed, if the empty screen turns out to confuse.
  - **More sources:** Gutenberg (in the same list), StoryWeaver as a beginners' shelf (check its licence and downloads), Open Library covers, and "audiobook available" from LibriVox.
- **Vocabulary check** (planned 2026-11-27, done and merged 2026-11-29; see the plan below): a short test at setup that marks the common words the reader already knows, so a first book does not show half its words as new.
- **Listening** (2026-11-27, planned 2026-12-03; see the plan below): a listening mode that reads the whole chapter aloud, sentence after sentence, highlighting the current sentence and following it down the page, with pause and speed (read-aloud already speaks single sentences); and audio on Anki cards: a recording of the sentence saved with each card through AnkiDroid's media support (planned 2026-12-03; see the plan below).
- **Motivation** (2026-11-27): a reading log kept only on the phone (minutes and words read per day, a streak, books finished), next to the known-words chart; and milestones that give the count meaning, e.g. "1,000 known words: about 80 % of a typical novel", from book-list coverage.
- **Read-along with LibriVox** (2026-11-27): LibriVox recordings name their source text, so a book from Find a book could play its audiobook while the reader follows the sentence being read.
- **TalkBack support** (2026-11-27): make the app usable with Android's screen reader. Today the menus, buttons and lists read out, but the reader's words do not: a sentence is one drawn text, so there is nothing for TalkBack to tap, and swipes and double taps have no spoken equivalent. Plan: give each sentence row TalkBack actions ("Look up a word…" opening a list of its words, Read aloud, Translate); speak a word's level with it ("perle, level 3"); offer menu actions for the Words swipes (raise a level, forget) and for the double-tap raise; then a pass over labels, heading semantics and 48 dp touch targets, checked with TalkBack on a phone.
- **Word families** (2026-11-26): treat the forms of a word as one word, so "lisait", "lis" and "lu" share the status of "lire" in the reader, can be marked known together, and do not each make their own card. Builds on the dictionary's form → lemma links (already used for the book difficulty) and on sentence cards (a form met in a new sentence adds a card to the family instead of a new word). Open questions: whether a form keeps its own status once saved on its own, how a family shows in Words, and what happens to forms already saved separately.

### Sentence cards (planned 2026-11-26, replanned 2026-12-02)

**Why.** Allreads is used for sentence mining, where the unit is the sentence card, not the word. Today a word (one per spelling and language) has one translation, one example sentence and one Anki note. Meeting "lit" again in another sentence with another meaning ("bed" in *« Il dort dans son lit »*, "reads" in *« Il lit un livre »*) can only overwrite. Worse, re-saving a word at a new level replaces its sentence but keeps the old translation, so the Anki card can pair *« Il lit un livre »* with "bed".

**Model.** The word (`term`) keeps what is about the word: status (level and colour in the reader), lemma, display text, its general translation (shown in the reader and Words). A new **card** holds what is about one sentence: the sentence, the word's meaning in it, the sentence translation, the book and chapter, notes, and its own AnkiDroid note. A word has zero or more cards.

**Decisions (the recommended defaults, taken 2026-12-02):**
1. The first save of a word in a sentence makes its first card automatically (mining stays one tap). Later sentences get a card only through "+ Card for this sentence" in the drawer.
2. "+ Card" works for any saved word, known ones included, for a meaning not known yet. The automatic first card follows today's rule (levels 1–4 queue it for AnkiDroid); a card added by hand is always queued.
3. Notes belong to the card (they usually explain that sentence). Explain's "Save to notes" writes to the card of the sentence in the drawer.
4. Changing a word's level never changes its cards.
5. Words imported from Anki (`card_elsewhere`) get no automatic card; "+ Card" still adds one on purpose, and that one is sent.
6. Backups carry cards with no change (they are in the database snapshot).

**Steps**, each with its check (migration V21 at the time of writing):
1. **Core: card table and migration.** New `card` table: id, term id (`ON DELETE CASCADE`), sentence, meaning, sentence translation, source book, source chapter, notes, created. The migration turns every saved word with context (`context_sentence`, `context_translation`, `source_book`, `source_chapter`, `notes`) into its first card, with the word's translation as the card's meaning. `save_term` with a sentence makes the first card if the word has none, and otherwise leaves cards alone; new `add_card`, `update_card`, `delete_card`, `cards_for_term`, and `card_for_sentence(term, sentence)`. The old term columns stay (unused) so older backups still restore.
   - **Done when** core tests show: a migrated database has one card per word with context; re-saving a word at another level or in another sentence leaves its cards alone; two cards for one word are listed in order; forgetting a word removes its cards.
2. **Core: Anki per card.** `anki_link` and `anki_outbox` move from the term to the card (migration: existing links and queue rows move to the word's first card). `pending_notes` builds one note per queued card (Word = the term's display text, Meaning = the card's meaning, Sentence, Sentence translation, Source, Notes). Suspending (`anki_suspend`, keyed by term) suspends every card's note of a forgotten word. Everything that today queues a term (`queue_for_anki`, re-queue on edit, "waiting for AnkiDroid" counts) works per card; a word counts as waiting while any of its cards waits.
   - **Done when** core tests show a word with two cards yields two pending notes, recording a push for one leaves the other queued, editing a card re-queues only that card, and the waiting count is right.
3. **FFI.** `SavedTerm` gains `cards: Vec<SavedCard>` (filled by `list_terms` and the drawer's lookup); `TermInput` keeps its context fields (they make the first card); new `add_card(term_id, CardInput)`, `update_card(card_id, CardInput)`, `delete_card(card_id)`. Anki calls take card ids where they took term ids. Few and coarse, as the FFI rules ask.
   - **Done when** the Kotlin bindings build and FFI tests cover adding, editing, listing and deleting cards and the pending notes per card.
4. **Android: AnkiSync per card.** Drain per card. The duplicate check (`findNote`) matches on the Sentence field and the Word together, so a second card for "lit" is not mistaken for the first.
   - **Done when** `AnkiSyncTest` covers two cards for one word becoming two notes, and a re-queued card updating its own note. **Phone check:** AnkiDroid marks notes with the same first field (Word) as duplicates; check that both notes are added and how the marker looks.
5. **Android: drawer.** A saved word tapped in a sentence it has a card for shows that card's meaning and notes. In a new sentence it shows its cards ("1 card: « Il dort dans son lit », bed") and "+ Card for this sentence" with DeepL's in-context meaning, editable with ✎. Level chips change only the status.
   - **Done when** screenshots show both cases and, on the phone, adding a second card sends a second note to AnkiDroid.
6. **Android: Words.** A word lists all its meanings ("lit: bed; reads") and its number of cards; the editor lists the cards, each editable and deletable.
   - **Done when** the editor can change and delete a card, and the change reaches AnkiDroid (phone check).

**Risks.** The migration touches every saved word and the Anki links; test it on a copy of a real database (a backup) before merging. AnkiDroid's duplicate marker (step 4) may push the note type's first field towards something unique per card, which would mean a new note-type version.

- **Backup and restore** (F27, from step 26): the database, books and covers as one zip, saved through the system file picker or shared; restore on a new phone. Dropped from v1 on 2026-11-25.
- **Book browser** (from step 26): find and download books from Standard Ebooks and Project Gutenberg (OPDS catalogues) without leaving the app.
- **Stats** (F25, from step 26): known words per language, new words per day, % known per chapter.
- **AI "Explain"** (step 22): planned in detail on 2026-12-01, see "Explain with AI" below.
- **More dictionaries:** German and Spanish → English through the same Dictionaries workflow.
- **Monolingual definitions** (done 2026-12-07, see SYSTEMS "Definitions in the book's language"): real definitions in the book's language from that language's own Wiktionary, as a second download per language (`fr-fr`).
- **Voices** (done 2026-12-02, see SYSTEMS "Read aloud"): any phone engine, ElevenLabs, Gradium or a local OpenAI-compatible speech server. Still open: audio files saved into Anki cards (the audio cache makes this cheap), word timestamps for Listening, and Gradium's open on-device Phonon model.
- **Whole-chapter read-aloud** (dropped from step 25 in v1).
- **CSV export** (step 20 was dropped): only if someone asks.
- **iOS:** the Rust core with UniFFI's Swift bindings.


1. **Install the toolchain.** Install `rustup` (stable), Android Studio with SDK 35 and NDK r27, the Android targets, and `cargo-ndk`:
   - `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
   - `cargo install cargo-ndk`
   - Set `ANDROID_NDK_HOME`.
   - Start The Rust Book chapters 1–6 and the first Rustlings exercises alongside.
   - **Done when** `cargo ndk -t arm64-v8a build` succeeds on an empty library crate.
2. **Create the repo.** Set up the workspace layout from the plan (`crates/core`, `crates/ffi`, `android/`, `data/languages/`), plus the licence, README, `rustfmt.toml` and `clippy` settings.
   - Create the Android project in `android/` (Empty Compose Activity, minSdk 26).
   - **Done when** both `cargo build` and the Android project build locally.
3. **Set up CI.** Add GitHub Actions jobs: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and a Gradle `assembleDebug` that also builds the Rust library.
   - **Done when** CI is green on `main`.
4. **Port the language presets.** Convert Lukaisu's presets (split rules, word characters, RTL, TTS locale) into `data/languages/*.toml`, starting with French, German, Spanish and English. Load them in Rust with `serde` + `toml`.
   - *Learn:* structs, `derive`, `Result`.
   - **Done when** a unit test loads every preset.

## Phase 1 (M0): Rust ↔ Kotlin spike

5. **Hello from Rust.** In `crates/ffi`, add `uniffi::setup_scaffolding!()` and `#[uniffi::export] fn core_version() -> String`.
   - Add a Gradle task that runs `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o app/src/main/jniLibs build --release`, then `uniffi-bindgen generate --library <lib.so> --language kotlin`. Make `preBuild` depend on it, and add JNA (`net.java.dev.jna:jna:<version>@aar`).
   - Show the version string on screen.
   - **Done when** it runs on the emulator and on your phone.
6. **Records and errors across the boundary.** Add `#[derive(uniffi::Record)] struct BookMeta { title, author, language, chapters }` and a `#[derive(uniffi::Error)]` enum built with `thiserror`.
   - *Learn:* enums, `Result`, the `?` operator.
   - **Done when** an invalid path raises a typed Kotlin exception.
7. **EPUB spike.** Add `fn read_epub_meta(path) -> BookMeta` and `fn chapter_text(path, index) -> Vec<String>` using `rbook`, with XHTML stripped to paragraphs by `scraper`. Show them in a Compose `LazyColumn`.
   - Test with a French Gutenberg EPUB (for example *Le Comte de Monte-Cristo*).
   - **Done when** a full chapter scrolls smoothly on your phone. M0 is complete.

## Phase 2 (M1): reading MVP

8. **Database and the `App` object.** Add a schema for Language, Book, Term, SentenceCache, ReadingStat, AnkiLink and `anki_outbox`, with `refinery` migrations and repository functions. Expose `#[derive(uniffi::Object)] struct App { db: Mutex<Connection> }`, created once with the app's data directory.
   - *Learn:* ownership, `Arc` and `Mutex`, modules.
   - **Done when** repository tests pass against an in-memory database.
9. **Book import and library.** On the Kotlin side, the system file picker (`OpenDocument`) copies the file into app storage and calls `app.import_book(path, lang)`. Rust extracts the metadata, cover and table of contents and stores the book.
   - Build a library screen with covers, a language badge and progress.
   - **Done when** importing three EPUBs and one TXT lists them correctly after an app restart.
   - *Added 2026-11-24:*
     - Embed the built-in presets in the library (`include_str!`) and store them in the database when `App` opens. Android has no `data/languages/` folder at runtime, and `insert_book` needs the language row.
     - Add a migration for the table of contents (`book_chapter`: book, index, title). The V1 schema has no place for it.
     - Store the cover in the app's data folder and keep its path on the book.
     - `App` keeps opened books in memory (`rbook::Epub` is thread-safe), so chapter reads stop re-parsing the file. Move `read_epub_meta` and `chapter_text` onto `App` and remove the free functions.
     - TXT import wraps the whole file as one chapter, split on blank lines.
10. **Text pipeline.** Build `core::text`: XHTML becomes blocks (heading or paragraph, with italic and bold spans). Then split sentences and tokenize words with `unicode-segmentation` plus the preset rules (French elision "l'homme" → "l'" + "homme", hyphens, numbers).
    - Use Lukaisu's parser tests as cases, written as `insta` snapshots.
    - *Learn:* iterators, traits, `&str` versus `String`.
    - **Done when** the snapshots for French, German and English sample texts are stable.
    - *Added 2026-11-24:*
      - Replace `epub::html_to_paragraphs`, which returns plain strings, with blocks that keep their kind (heading or paragraph) and italic and bold spans. PRD F4 needs both.
      - Port Lukaisu's sentence-end rule (`findLatinSentenceEnd`) and use `parser-fixtures.json` (English, French and German cases) as golden tests.
      - Those fixtures have no elision, hyphen or decimal cases, so add our own: "l'homme" splits into "l'" + "homme", but "aujourd'hui" stays whole; "peut-être" is one word; "3,14" is not a word.
      - Term key (decided 2026-11-24): one shared `term_key` function. It applies Unicode NFC (with `unicode-normalization`), then the preset's character substitutions, then lower case, then trims and collapses inner whitespace to one space. NFC matters because EPUBs can store "é" as "e" plus a combining accent, which would otherwise not match.
      - Everything that matches words uses `term_key`: tokens in `open_chapter`, `save_term` and `find_term` (which today only trim), phrase matching (step 24), lemma links and dictionary lookups (steps 16 and 23), and vocabulary search (F17).
      - Keep the form as first seen in a `display_text` column (a migration) for the word sheet and the Anki card. German nouns lose meaning in lower case ("Haus" is a noun, "haus" is not a word).
      - Check in preset validation that each preset's word-character class compiles as a regex.
11. **`open_chapter`.** Return `Chapter { blocks: [Block { kind, tokens: [Token { text, is_word, term_key, status, sentence }] }] }`. Join tokens with terms through one query into a `HashMap`, and cache the parsed chapter as a blob.
    - Add a `criterion` benchmark.
    - **Done when** a 10,000-word chapter opens in under 300 ms on your phone.
    - *Added 2026-11-24:* the chapter cache needs a migration (`chapter_cache`: book, chapter index, parser version, blob). A cached chapter is reused only when its parser version matches, so tokenizer changes never show stale tokens. Statuses are always joined fresh, never cached.
12. **Reader screen.** Render each block in a `LazyColumn` as an `AnnotatedString`, with a background style per status. On tap, use `pointerInput` + `TextLayoutResult.getOffsetForPosition` to find the character offset, then the token. Save the scroll position as chapter + block.
    - **Done when** taps hit the right word and reopening the book resumes in place.
    - *Changed 2026-11-25 (Christoph's sketch):* the reader shows one sentence per row with a translate button on the right; the translation appears under the sentence. Tapping a word opens a bottom drawer that starts half open and pulls up for more context. The app has three tabs: Library (start screen), Words and Settings.
13. **Word sheet and saving.** A `ModalBottomSheet` shows the word, its sentence, status chips (1–5, known, ignore) and a translation field. `app.save_term(...)` saves it, then the chapter's statuses are refreshed without a full reload.
    - **Done when** saving a word recolours every occurrence in the chapter.
14. **Translator.** Add a `Translator` trait with a DeepL implementation (`ureq` with rustls; LibreTranslate dropped 2026-11-24), and cache results in SentenceCache. The key lives in the Android Keystore and is passed in per call.
    - *Learn:* trait objects, `Box<dyn Trait>`, HTTP and `serde_json`.
    - **Done when** tapping a new word shows a translation in under 1 s, and instantly the second time.
    - *Added 2026-11-24:* never hold the database lock during an HTTP call. Read the cache, release the lock, translate, then lock again to store the result. The key is never logged and never stored.
15. **Settings and polish.** Add language setup from presets, translator settings, font size, line spacing, dark theme, and "mark rest of chapter as known".
    - **Done when** you read a full chapter of a French novel on your phone and save words without friction. M1 is complete.
    - *Added 2026-11-24:* settings such as the translator choice and the Anki deck id need a `setting` table (a migration). API keys never go in it; they stay in the Android Keystore.

## Phase 3 (M2): AnkiDroid integration

*Planned in detail 2026-11-25.* Order: **17a** (Rust) first, since it can be fully built and tested without a phone, then 16, 17b, 18 and 19 in Kotlin. (Step 20, export, was dropped.)

**How a saved word becomes a card.** Saving a word with status 1–4 stores the term with its context and queues it in `anki_outbox`. Kotlin's `AnkiSync` drains the queue: Rust builds each note's fields, Kotlin calls `addNote` (or `updateNoteFields` when an `AnkiLink` exists), and Rust records the note id and removes the term from the queue. If AnkiDroid is missing or a call fails, the term stays queued and is retried on the next drain (app start, resume, permission granted, after each save). Statuses 5, Known and Ignore never create cards; forgetting a word suspends the card Allreads made for it once the Undo window has passed (see DECISIONS, 2026-11-27); editing a word that has a card updates that card.

**The AnkiDroid API (checked in AnkiDroid's source, 2026-11-25).** Library `com.ichi2.anki:api`, LGPL v3 (fine as a separate library in an MIT app). Calls used: `addNewCustomModel`, `addNewDeck`, `getModelList`, `getDeckList`, `addNote` (returns the note id), `updateNoteFields` (returns false if the note was deleted in Anki). Needs the runtime permission `com.ichi2.anki.permission.READ_WRITE_DATABASE` and a `<queries>` entry for `com.ichi2.anki`. Risk: version 2.0.0 is not on Maven Central; older versions come from JitPack (`com.github.ankidroid:Anki-Android:api-v1.1.0`), which CI can reach but the cloud session cannot. Fallback: call AnkiDroid's ContentProvider directly (the library is a thin wrapper). *Decided at step 16: the library from JitPack (`api-v1.1.0`), now that the session can reach it.*

**Choices (Christoph, 2026-11-25).**
- The deck is chosen in Settings: an existing AnkiDroid deck, or a new one (suggested name "Allreads").
- The card's sentence translation reuses the translation already shown while reading. A Settings option, off by default, fetches one from DeepL when saving a word without one.
- Tags: `allreads`, the language code, and a short book tag.
- Cards are **sentence mining** (Christoph, 2026-11-25): one card per saved word by default. Front: the sentence with the word in bold. Back: the word, translation, dictionary form, sentence translation and source. Recognition only (target language → English). A Settings option adds a second, word → meaning card.
- **Audio:** from the start, the card template speaks the front with Anki's built-in `{{tts …}}` tag, using the device's voice (no files). Audio files saved into the cards come with read-aloud (step 25), via `addMediaFromUri`.
- **One note type per language** (e.g. "Allreads (French)"), because the `{{tts}}` tag needs a fixed locale, taken from the preset's `tts_locale`. The note type's fields, templates and CSS are defined in Rust, so Kotlin only hands them to AnkiDroid.

17a. **Rust side (core first).**
    - Migration V7: three term columns (the sentence the word was saved in, that sentence's translation, and its source such as "Book title, chapter 3"), and a `setting` table (key, value) for the Anki note type and deck ids. API keys never go in it.
    - `save_term` takes the optional sentence, sentence translation and source, and queues the term when its status is 1–4 or it already has a card.
    - A note builder turns a term into the six fields (Word, Lemma, Translation, Sentence with the word in bold, Sentence translation, Source) and its tags. Text is HTML-escaped; the word is found by tokenizing the sentence and matching term keys, so case and apostrophe style don't matter. Unit and snapshot tests.
    - The note type per language: name, fields, the sentence card (and the optional word card), templates with the `{{tts}}` tag, and CSS.
    - FFI: `pending_anki_notes()`, `record_anki_push(term_id, note_id)`, `record_anki_failure(term_id)`, and getters and setters for the Anki ids and the deck.
    - **Done when** the Rust tests cover queuing rules, field building and escaping, and `cargo test` passes.

16. **Connect to AnkiDroid.** Add AnkiDroid's API library (`com.ichi2.anki.api`), the `com.ichi2.anki.permission.READ_WRITE_DATABASE` permission, and a `<queries>` entry for `com.ichi2.anki` (needed on Android 11+). Detect whether AnkiDroid is installed and request the runtime permission.
    - **Done when** the settings screen shows "Connected to AnkiDroid" or a clear install prompt.
    - *Planned 2026-11-25:* an `AnkiBridge` interface plus its AnkiDroid implementation (installed? permission granted? and the calls above), so sync logic can be tested on the JVM with a fake. Settings gets an AnkiDroid section: "Connected", "Grant access" or "Install AnkiDroid", and the deck picker.
17. **Note type and deck.** On first use, create the app's note type with `AddContentApi.addNewCustomModel`:
    - fields: Word, Lemma, Translation, Sentence (with the word in bold), Sentence translation, Source;
    - two card templates: word → meaning, and sentence → meaning.
    - Pick or create a deck, and store both ids in settings.
    - **Done when** the note type and deck appear in AnkiDroid.
    - *Planned 2026-11-25:* on first sync, create the "Allreads" note type with six fields and two card templates (word → meaning; sentence → meaning with the word in bold) and clean CSS. The deck comes from Settings. If the note type or deck was deleted in Anki, it is recreated.
18. **Push and update.** Rust builds an `AnkiNote` record (HTML fields, sentence with `<b>word</b>`, book and chapter as the source). Kotlin's `AnkiBridge` calls `addNote`, or `updateNoteFields` if an AnkiLink exists, and records the note id through `app.record_anki_link`.
    - Push on save for statuses 1–4; never create duplicates.
    - **Done when** editing a term's translation updates the same card.
    - *Planned 2026-11-25:* `AnkiSync.drain()` in Kotlin, written against `AnkiBridge`; a JVM test with a fake AnkiDroid covers add, update, a note deleted in Anki (re-added), and never creating duplicates. Before adding a note without a link, look the word up with `findDuplicateNotes` on the Word field and relink, so forgetting and re-saving a word does not make a second card. Pass each note's `queue_id` back to `record_anki_push`, so a word edited during a push stays queued.
19. **Outbox and retry.** When AnkiDroid isn't available, the push goes into `anki_outbox` in Rust. Drain the queue on app start and after permission is granted.
    - **Done when** words saved with AnkiDroid uninstalled arrive after it's reinstalled.
    - *Planned 2026-11-25:* drain on app start, on resume and after the permission is granted; count attempts; Settings shows "N words waiting for AnkiDroid".
20. ~~`.apkg` and CSV export~~ *Dropped 2026-11-25.* AnkiDroid syncs cards to desktop Anki through AnkiWeb, and the whole database is backed up at step 26. A CSV export can come back with backup if someone asks.
    - M2 is complete when step 19 passes: save 20 words while reading, sync AnkiDroid, and review them on desktop.

## Phases 4–6 (M3–M5): translation and AI, audio, library and release

21. *(Sentence translation is done by the per-row translate button, step 12; parallel mode was dropped 2026-11-25.)* **Sentence translation and parallel mode.** Add `translate_sentence` with caching. Parallel mode renders a muted translation under each sentence and pre-translates the visible blocks in the background.
    - **Done when** parallel mode stays smooth while scrolling a chapter.
    - *Added 2026-11-24:* the sentence cache keeps case, since case changes a translation, but normalises the text first (NFC, character substitutions, collapsed whitespace) so the same sentence always hits the cache. The key must also include the source and target language. V1 keys only by hash and provider, so a French-to-English and a French-to-German translation of the same sentence would collide. Fix this with a migration before step 14 writes to the cache.
22. *(Deferred past v1; see the roadmap.)* **AI "Explain".** Add an `AiProvider` trait with OpenAI-compatible (which covers many hosts, including local models) and Anthropic implementations. The prompt includes the target and native language, the sentence and the word, and asks for meaning in context, grammar and why this form. Answers are cached per sentence + word, and the sheet shows a cost estimate before the call.
    - **Done when** "Explain" answers in the sheet and repeats are free.
    - *Added 2026-11-24:* the cache key combines the normalised sentence, the word's `term_key` and the native language.
23. **Offline dictionaries.** A separate binary, `crates/dictgen`, filters kaikki.org Wiktionary JSONL into a compact SQLite file per language pair, published as a GitHub release asset. The app downloads it on demand and uses it for lookups and lemma linking (F12, F16).
    - *Learn:* streaming large files, CLI tools with `clap`.
    - **Done when** French → English lookups work in flight mode.
    - *Added 2026-11-24:* `dictgen` stores headwords and inflected forms by `term_key`, so lookups match tokens directly.
    - *Measured 2026-11-24 (French → English spike):*
      - The raw kaikki.org French extract is 593 MB (404,127 entries). Filtered to word, part of speech, English definitions, IPA and form → lemma links, it is **43 MB as SQLite and 14 MB gzipped**. That is 103,460 words, 127,613 definitions and 333,157 inflected forms.
      - Capping definitions at three per word saves almost nothing; the form links are most of the size, and they are what powers lemma suggestions.
      - Lookups take under 0.5 ms. Spot checks were good: "lit" gives both "third-person singular of lire" and "bed"; "allait" gives "imperfect of aller"; "aujourd'hui", "peut-être" and "l'" match our tokenizer's keys.
      - To fix in `dictgen`: keep the form tags so labels say the person and tense (some only say "inflection of manger:"), and drop duplicate form rows.
    - *Planned 2026-11-24, personal build:* superseded 2026-11-25, see below.
    - *Scoped with Christoph 2026-11-25: download on demand, no bundled flavour.*
      - **Scope:** French → English only in v1; `dictgen` stays generic, so other pairs are a workflow input later.
      - **Hosting:** a separate GitHub Actions workflow, run by hand (not on every push), downloads the kaikki.org extract, runs `dictgen`, and uploads `fr-en.sqlite.gz` plus a small `dictionaries.json` manifest (pair, version date, download and installed size, SHA-256) to a fixed `dictionaries` release.
      - **Settings → Dictionaries:** each pair with its sizes ("14 MB download, 43 MB on the phone"), Download with progress, Remove, and the installed version's date. On mobile data the app asks before downloading. No update checks: Remove and Download again gets the newest.
      - **Interrupted downloads** start over; a partial file is deleted and never used.
      - **The word drawer** shows definitions with part of speech, and the dictionary form ("lisait → lire, imperfect, 3rd person"), tappable to show that entry. The Lemma field is prefilled from it and stays editable. With no dictionary installed, a French word's drawer shows a small "Get the offline dictionary" link.
      - **Licence:** Wiktionary data is CC BY-SA. Credit Wiktionary and kaikki.org in Settings → About and next to the download; the file keeps its own licence.
      - **Split of work:** Kotlin downloads the `.gz` to a temporary file with progress (no callbacks across the FFI). Rust then installs it: checks the SHA-256, unpacks, checks the schema, and moves it into place, so a broken file is never opened. Rust opens it read-only for `lookup`, which takes the word's term key and returns entries, senses and form → lemma links. Removing deletes the file.
      - *Built 2026-11-25 (23a):* 43 MB installed and 10.8 MB to download, smaller than the spike, because the form table has no rowid and no separate index (its primary key starts with the term key), and each form's readings are merged into one row.
      - **Sub-steps:** 23a `dictgen` and its workflow (with the measured fixes: keep form tags, drop duplicate form rows); 23b core install, lookup and FFI with tests on a tiny fixture dictionary; 23c the Settings section, download and drawer.
24. **Phrase selection.** Long-press and drag across tokens to select a phrase, saved as a multi-word term. Phrases are matched in `open_chapter` (longest match first).
    - **Done when** a saved idiom is highlighted wherever it appears.
    - *Decided 2026-11-25:* the offline dictionary also suggests phrases. Tapping a word shows the dictionary's multi-word entries found around it in the sentence (e.g. "pierre précieuse: gemstone" when tapping "Pierre"), with "Save as phrase". Long-press and drag stays, for phrases the dictionary does not know. The French dictionary has about 17,500 multi-word entries.
    - *Added 2026-11-24:* a phrase's key is the `term_key` of the whole phrase. Matching compares the keys of consecutive word tokens, so punctuation and line breaks between words don't break a match.
25. **Read-aloud.** *Scoped with Christoph 2026-11-25.* Android `TextToSpeech`, all in Kotlin: the reader already has each sentence's text and the preset has its `tts_locale`, so Rust needs no new calls.
    - **What is spoken:** the tapped word (a speaker button in the word drawer) and one sentence (a play button on each sentence row, next to translate). No whole-chapter playback in v1.
    - **While a sentence plays,** its row is tinted; no auto-scroll. Tapping play again, or another play button, stops it first. Leaving the reader stops speech.
    - **Settings:** a speed slider (0.5× to 1.5×); a "Speak words when tapped" switch, off by default; and a voice picker per language in the library, listing the installed voices for that language with a test button. Without a choice, the best installed voice for the preset's locale is used, offline voices first.
    - **No voice installed** for the book's language: the speaker buttons explain this and open Android's text-to-speech settings to download one.
    - **Built for a cloud voice later:** a `Speech` interface (speak word, speak sentence, stop, voices) with the phone's TTS behind it, so a provider such as Google Cloud or Azure can be added as another implementation.
    - **Anki cards** keep Anki's `{{tts}}` tag; no audio files for now (revisit with cloud voices).
    - **Done when** on a phone: the word button and sentence buttons speak in the book's language at the chosen speed and voice, the playing row is tinted, and a missing voice leads to the TTS settings. M4 is complete.
26. *(Deferred past v1, backup included, 2026-11-25; see the roadmap.)* **Library, stats and backup.** Browse Standard Ebooks and Project Gutenberg through their OPDS catalogues (parsed in Rust with `quick-xml`) and download books in the chosen language. Add a stats screen (F25), and back up and restore everything as one zip file (F27).
    - **Done when** you can find, download and start a new French book without leaving the app.
26a. **Make the repository presentable.** *Added 2026-11-25, after the repository went public.* Before v1.0, once the screens have settled:
    - **GitHub page:** a one-line description, topics (android, rust, language-learning, epub, anki, uniffi, kotlin, jetpack-compose), and the latest release linked.
    - **README:** what it is and who it is for, the feature list, screenshots (library, reader with colours, word drawer, Settings), how to install from Releases, the privacy promise (no telemetry; keys stay on the phone), how it works (Rust core, UniFFI, Compose), how to build, the CI badge, and credits (Lukaisu presets, Wiktionary and kaikki.org under CC BY-SA, DeepL, AnkiDroid).
    - **Screenshots:** taken on a phone, or with Compose screenshot tests, in light and dark mode, stored in `docs/screenshots/`.
    - **Repository files:** `CONTRIBUTING.md` (how to build, the checks to run, conventional commits), issue templates for bugs and feature ideas, and a short `SECURITY.md` on how to report a problem.
    - **Done when** someone landing on the GitHub page can tell what the app does, see it, and install it in a few minutes.
27. **Release.** Set up a release keystore and signing, reproducible-build settings, and fastlane metadata with screenshots.
    - Publish signed APKs on GitHub releases. F-Droid was dropped on 2026-11-24.
    - **Done when** the app installs from a GitHub release APK. M5 is complete, and v1.0 is out.

### Vocabulary check (planned 2026-11-27, merged 2026-11-29)

**Why.** On a new install every word is new, so a first book shows half its words underlined even for a reader who knows a lot. Marking the common words they know fixes the first impression, but only if the marks are right: a wrong "known" hides a word they still need.

**Data, from pluggable sources.** dictgen reads word frequencies through one small interface, a frequency source that yields word forms with how common they are and, if it knows it, their dictionary form, so another provider is one more implementation. Two to start:
- **Lexique 3.82** for French (CC BY-SA 4.0, New, Pallier et al.): forms with their dictionary forms, gender, and frequencies from books and film subtitles.
- **FrequencyWords** for other languages (film subtitles from OpenSubtitles, licence to check before use): forms only; dictgen takes their dictionary forms from the dictionary's own "form of" links.

Whatever the source, the dictionary file gets the same table (dictionary forms by rank, with their forms and the source's name), so the check and the app never depend on which provider it was. Credit in About for each source, as for Wiktionary.

**The test.** About 6 dictionary forms from each of about 10 frequency bands (top 250, 250–500, 500–1,000, 1,000–2,000 … up to about 24,000) and about 10 made-up French-looking words (spliced from real ones; the dictionary confirms they are not words). Yes/no, about 70 taps, 2–3 minutes; it stops once two bands in a row are mostly unknown.

**Scoring, conservatively.**
- Each band's share of yes is corrected for false yeses on made-up words.
- Bands are marked known up to the first one below 90 % after correction.
- Words answered "no" stay new, even inside marked bands.
- Real words answered "yes" above the cut-off are marked one by one.
- With more than 30 % yes on made-up words, the result is not trusted: only the yes-words are marked, and a retake is offered.

**Applying.** The result says how many words it will mark before doing anything. Marked words (with their forms) are saved as known with the source "Vocabulary check", so the Imported filter finds them; known words get no Anki cards, so nothing needs cleaning up in AnkiDroid. Settings offers "Undo vocabulary check", which removes the marked words not changed since.

Steps, each with its check:

1. **Core: building and scoring the test.** **Done when** simulated learners (knowing the top N words, with slips and some over-claiming) get at least 97 % of their marked words right while most of what they know is marked, and over-claimers are caught.
2. **dictgen: frequency sources into the dictionary** (the source interface, Lexique and FrequencyWords), and the Dictionaries workflow downloads them. **Done when** sample files of both build the same kind of table and the core reads ranks and forms from it.
3. **Core and FFI: marking and undo.** **Done when** a test applies a result, the words and their forms read as known, and undo removes exactly the untouched ones.
4. **App: the check.** A card on first run and an entry in Settings, the test screen, the result with its count, and undo. **Done when** screenshots show the screens and a JVM test runs a check against the real core.
5. **Phone check.**

### Vocabulary check: meanings and book frequencies (planned and merged 2026-12-07)

**Why.** Made-up words catch guessing, but not a reader who honestly recognises a word without knowing what it means, the most common error in yes/no tests. And German and Spanish are ranked by film subtitles only, which pushes spoken words up ("corten", cut!, at rank 4,000 in Spanish; "definitivamente" at 1,200) and literary ones down, so the cut-off is off for a reader of novels.

**1. Meaning questions.** After the yes/no rounds, 6 words answered "yes" are asked again, from the band where the chance of knowing a word falls below 95 % (where a "yes" to a word only recognised does the most harm), then outwards, rarer bands first. They are asked: "What does *huella* mean?" with 4 choices and "I don't know".
- The right choice is the word's first meaning, shortened (no brackets, up to the first ";", at most three comma parts). Wrong choices are first meanings of other ranked words with the same part of speech, from the same or a neighbouring band, sharing no content word with any of the word's meanings or with each other.
- **Scoring only lowers.** A word answered wrong (or "I don't know") counts as "no" and is never marked; one answered right is marked even past the cut-off. From the share answered right (with 2 right answers added, so one slip weighs less), corrected for the 1-in-4 chance of a lucky pick, comes the chance that a "yes" is real in the asked bands and every rarer band; each such band's share is the lower of that estimate and today's (the made-up-word correction). Bands more common than the asked ones are left as they are.
- A word without a usable meaning, or without three wrong choices, is not asked; with fewer than 3 askable words the step is skipped.
- After a pick the right choice shows for a moment, then the next question; no going back.
- **Core:** `VocabCheck::meaning_questions(meaning)` (the caller gives each word's part of speech and meanings, so the core stays free of the dictionary) and `answer_meaning`. **FFI:** `App::vocabulary_meaning_questions(session)` reads the dictionary; `VocabCheckSession::answer_meanings`. **App:** a `Meaning` state in the check after the last yes/no word.
- **Done when** simulated readers who say "yes" to 60 % of the real words they only recognise (but to no made-up word) get about a third fewer wrong marks (92–96 % right today, at least one point better on average and never worse); careful readers still get at least 97 % right and keep at least 90 % of their marks; and a check on a phone asks the meaning questions and shows the result.
- Measured while planning: asking the first edge band's words first wasted the questions on bands the reader knows fully; 8 questions did worse than 6 (they spread over more bands); 2 added right answers balanced careful readers' marks against catching recognisers.

**2. Book frequencies for German and Spanish.** A new frequency source, `books`: a folder of EPUBs, counted with the app's own rules. Each book counts equally (its per-million shares are averaged over the books), and a word must appear in at least two books, so one novel's names and pet words do not rise.
- dictgen takes several `--frequencies`/`--frequency-source` pairs and averages them, as Lexique averages its book and film counts. The stored source name joins them ("FrequencyWords + Project Gutenberg").
- The Dictionaries workflow downloads 300 Gutenberg books in the language (spread evenly over the catalog, from the mirror, a pause between downloads) for every language but French, which keeps Lexique.
- Found while measuring: Gutenberg's English header and licence share chapters with the text, so only the text between the "*** START OF" and "*** END OF" lines counts; and 7 of the 300 Spanish books were readers with English notes ("to" rose to rank 342), so books with 1 % or more "the", "and", "of" are left out.
- **Done when** the Spanish ranks built here move subtitle words down and book words up (checked on a list of examples), the vocabulary check tests still pass, and the workflow publishes German and Spanish with both sources.

### Find a book (planned 2026-11-27)

**Why.** Finding something to read at the right level is the hardest part of learning by reading. Allreads already knows every word's status and can count a book's new words, but only for books already imported.

**How.** A catalog file per language, built by a hand-run workflow and downloaded in the app like a dictionary. It lists public-domain books (title, author, subjects, length, source link) and, for each, its word counts made with the core's own counting. The app compares those counts with the saved words locally: no search service, nothing leaves the phone.

**Fit to the reader.** For each book: the share of its running words that are new (names left out, forms counted with a saved dictionary form, as for library books), and the words worth learning (new words that occur five or more times). "Fits me" is at most 5 % new and "A stretch" 5–12 %, the same thresholds and dots as the library cards. "Best fit" puts the fitting books first, those with the most words worth learning ahead, then the rest by share of new words. (The beginners' ranking by common words was moved to the roadmap.)

**Size.** Every word is kept, exactly: each book's word counts are one packed blob (word ids sorted by how common they are across the catalog, stored as varint gaps, with varint counts), about 2 bytes per word. Measured on 20 French novels (1.9 M running words): 18 KB per book, against 180 KB as SQLite rows. Estimate for 500 books: about 11 MB on the phone, about 5 MB to download compressed. Dropping words met once was rejected: it miscounts 5–6 % of a book's running words, as much as the "fits me" threshold.

**Sources** (checked 2026-11-27, see DECISIONS):
- **French Wikisource**, first: an OPDS feed of 9,335 texts marked ready for export, all CC BY-SA 3.0, with author, year and an EPUB link through Wikisource's export tool; 3,240 of them from 1900–1949 (Leblanc's Arsène Lupin, Leroux, Colette, Proust, Pergaud, Alain-Fournier, Radiguet). Proofread texts, EPUBs that open and count cleanly. Short pieces (single poems, articles) are left out by length after counting.
- **Project Gutenberg**: its catalog file and a mirror (Gutenberg asks automated tools not to crawl its website). Added to the same catalog; a book in both keeps one entry.
- **StoryWeaver**: modern illustrated children's stories with reading levels, 1,496 in French (506 at level 1, 488 at level 2), with read counts. A separate "Stories" shelf for beginners. Licence (believed CC BY 4.0) and how downloads work still to check.
- **Extra information, not books:** Open Library links its records to Gutenberg numbers and gives covers, first publication year and reading counts. LibriVox recordings name their source text (a Gutenberg number or a Wikisource page), so a catalog book can show "audiobook available"; read-along is a roadmap idea of its own. data.bnf.fr gives authors' death years for checking French public domain (names can be ambiguous).
- **Not used:** Open Library's own ebooks (Internet Archive scans with OCR text, or DRM-protected loans); Gallica (refuses automated access, mostly scans); the Bibliothèque numérique romande and Ebooks libres et gratuits (non-commercial use only, which an MIT-licensed app should not build on).

Steps, each with its check:

1. **Spike: catalog size and counting.** Count 20 French books with `word_tally`, store them in the planned format, and measure. **Done when** the numbers give a size estimate for 500 books and the format is fixed in DECISIONS. *Done 2026-11-27 with 20 Wikisource novels (Gutenberg was down): see Size above.*
2. **Core: catalog format and `catalog_fit`.** Open a catalog file, search title, author and subjects (accent-insensitive), and compute each book's fit against the saved words in one query. **Done when** core tests on a small generated catalog give the expected new shares, words worth learning and "fits me" order.
3. **Packed word counts.** Store each book's counts as one packed blob (see Size) instead of `book_word` rows; `Catalog::fit` reads the blobs. **Done when** the catalog tests pass on the new format and a round-trip test covers the packing.
4. **App: download and the screen,** built against a test catalog made from the fixture books (no real books needed). The catalog download in Settings (with the dictionaries), and Library → ＋ Import → Find a book: search pill, Fits me / A stretch / length / subject chips, sort, rows with the difficulty dot and words worth learning, and a detail sheet with the most frequent new words. Get downloads the EPUB and imports it. **Done when** screenshots show the screen and a JVM test imports a book from a fake catalog.
5. **The real catalog.** *Step 1 done 2026-11-30: the French Wikisource list without word counts (`book-lists.yml`, no book downloaded). Step 2, counting every book, waits for a go-ahead on downloading them.* (Postponed 2026-11-27: downloading the books to count them waits; on the roadmap since the merge.) The builder already counts a folder of EPUBs (`dictgen --bin catalog`). Still to do: read Wikisource's OPDS feed (and later Gutenberg's catalog), download the books politely (cached, one at a time), leave out short pieces, add LibriVox and Open Library information, and a hand-run workflow that publishes the French catalog next to the dictionaries. **Done when** the workflow publishes a French catalog and its listing.
6. **Phone check.** Needs step 5's catalog. On a phone: find, get and read a book, and compare the predicted share with the library card's after import. **Done when** the two numbers roughly agree. (The branch was merged into `main` before this step, 2026-11-27.)

### Import words from Anki (planned 2026-11-26)

**Goal.** Words you already study in Anki colour the reader (known or learning), so the share of new words and the underlines are right. Allreads never edits those Anki cards and never makes a second card for an imported word.

**Decisions (interview 2026-11-26):**
- **Sources:** AnkiDroid on the phone first, then a text/CSV export, then an `.apkg` file. All three feed the same core import.
- **Word field:** picked by hand per note type, from a list of its fields, with three sample cards showing the cleaned word. Optionally a **meaning field** too (or none); a meaning only fills an empty translation.
- **Cleanup:** remove HTML, `[sound:…]` and other media tags, cloze markers, bracketed notes such as "(m.)", everything after the first `,` `;` `/` or `|`, then a leading article ("le chat" → "chat"). The articles per language live in the language presets (`articles = "le|la|les|l'|un|une|des"`). A card whose word cleans to nothing is skipped and counted.
- **Status**, chosen per import:
  - **one level for all**, e.g. all Known or all level 3; or
  - **follow Anki's review progress:** new or still in learning → level 1, interval under 3 days → 2, under 7 → 3, under 14 → 4, under 21 → 5, 21 days or more (mature) → Known; suspended cards are skipped.
  - (More configuration later, not now.)
- **Conflicts:** the more known status wins (Known > 5 > … > 1), so an import never downgrades a word. Ignored words stay ignored.
- **Imported words are regular words** (decided after the interview): they can be edited, re-levelled and forgotten like any other, and appear everywhere as usual. They carry a **badge with where they came from**, e.g. "Anki · French vocabulary" or "CSV · words.csv", in the Words list and the word drawer.
- **No duplicates:** a word imported from Anki (AnkiDroid or `.apkg`) already has a card there, so Allreads never sends it to AnkiDroid. Words from a text/CSV export (maybe from another app) get cards as usual. (With sentence cards, a sentence card can still be added on purpose.)
- **Running it again:** adds new words and upgrades earlier ones under the same rule; never removes anything.
- **Entry point:** the Words tab's ⋮ menu → "Import from Anki…".

**Steps**, each with its check:
1. **Core: cleaning and status rules.** `import::clean_word(raw, rules)` with the article lists from the presets, and `import::status_for(review)` for the review-progress rule.
   - **Done when** tests cover HTML, media tags, cloze, brackets, separators, French/German/Spanish/English articles, and every interval boundary.
   - *Done 2026-11-26:* `crates/core/src/import.rs` (`clean_word`, `status_for`); articles in the presets and the `language` table (migration V14). Italian has no preset yet, so no articles.
2. **Core: storing.** `import_words(language, items, mode) -> ImportSummary` in one transaction, with "more known wins", meaning only into empty translations, and a new `term.imported_from` column (migration, e.g. "Anki · French vocabulary") for the badge; a word imported from Anki is kept out of the Anki queue. FFI: `import_words`, and `clean_import_word` for the previews.
   - **Done when** tests show the counts (added, upgraded, unchanged, skipped), that a downgrade never happens, and that an imported word saved again is not queued for AnkiDroid.
   - *Done 2026-11-26:* `Database::import_words` (`crates/core/src/db/import.rs`), `term.imported_from` and `term.card_elsewhere` (migration V15), `clean_meaning`; FFI `import_words` and `clean_import_word`, with `ImportGroup`/`ImportNote` records shared by all sources.
3. **Phone spike: reading AnkiDroid.** Through AnkiDroid's content provider (`FlashCardsContract.Note`), with Anki search syntax:
   - list the notes of a deck (`deck:"French"`, subdecks included) with their note type and fields;
   - get the review buckets by searching per bucket (`is:new`, `is:suspended`, `prop:ivl>=21`, `prop:ivl<3` …), since the API may not give intervals directly.
   - **Done when** on the phone, a deck's notes are read with fields and buckets, and reading 5,000 notes takes under a few seconds.
   - *Built 2026-11-26, phone check open:* `AnkiDroidBridge.searchNotes`/`searchNoteIds` (content provider with Anki searches) and `DeckImport` (buckets from `prop:ivl>=21/14/7/3`, `is:review`, `-is:suspended`), tested with a fake. (Risk: whether the search filters work through the API; a fallback is "one level for all" only.)
4. **Android: the import screen.** In Words ⋮ → "Import from Anki…":
   - choose the deck (subdecks included) and the language;
   - per note type, pick the word field and an optional meaning field, with three cleaned samples;
   - choose the status: one level, or review progress;
   - import with a progress bar, then a summary ("412 added · 37 upgraded · 9 skipped");
   - the source badge on imported words in Words (row and editor) and in the word drawer.
   - **Done when** importing a real deck on the phone colours its words in the reader, and saving one of them sends nothing to AnkiDroid.
   - *Built 2026-11-26, phone check open:* `AnkiImportScreen` and `AnkiImportViewModel` (Words ⋮ → Import from Anki…), `SourceBadge` in Words and the word drawer.
5. **Text/CSV import.** Anki's "Notes in Plain Text" (tab-separated, with its `#separator`/`#html` header lines) and plain CSV: column pickers instead of field pickers; one level for all (no review data).
   - **Done when** a core test imports an Anki text export and a CSV.
   - *Done 2026-11-26:* `import::read_text_export`; the same screen's "Or a file" button.
6. **`.apkg` import.** Read the zip's `collection.anki21` / `collection.anki2` SQLite (notes, note types, cards with intervals and queue). Newer exports (`collection.anki21b`) are zstd-compressed; either support that (a zstd dependency) or ask for Anki's "Support older Anki versions" export option.
   - **Done when** core tests import a small legacy `.apkg` with review states, and the newer format is either read or explained to the user.
   - *Done 2026-11-26:* `apkg::read_apkg` reads both, the newer one with `ruzstd` (pure Rust); tests build both kinds of file.

### Separate readings in the dictionary (planned 2026-12-01, replanned 2026-12-02)

**Problem.** The drawer can show a form's grammar wrongly combined: a form that is 1st person in one mood and 3rd in another would read as "1st/3rd" in both.

**Cause (found 2026-12-02).** A form's readings come from two places in kaikki.org's data:
- the lemma's conjugation table (`forms` of "rigoler"), one precise reading per cell: "first-person indicative present singular", "indicative present singular third-person", "first-person present singular subjunctive", …;
- the form's own page ("rigole", a sense with `form_of` "rigoler"), whose tags lump every reading into one list: "first-person indicative present singular subjunctive third-person".

`dictgen::writer::merge_tags` keeps a reading unless another contains all its tags. The lumped sense reading contains every precise one, so the precise readings are dropped and only the lumped one is stored.

**Steps**, each with its check:
1. **dictgen: prefer the table.** `FormLink` records where it came from (table or sense). When a form has table readings for a lemma, its sense readings for that lemma are dropped; sense readings are kept only when there is no table (forms with no conjugation table, e.g. some participles and plurals). `merge_tags` still drops a table reading covered by another table reading.
   - **Done when** dictgen tests show "rigole" → "rigoler" stored with its separate readings (indicative 1st, indicative 3rd, subjunctive 1st, subjunctive 3rd, imperative 2nd), and a form known only from a sense keeps its sense reading.
2. **Core: combine for display.** `describe_readings` combines readings that differ only in person (same everything else → "1st/3rd sg."), then readings that differ only in mood with the same persons ("present indicative & subjunctive, 1st/3rd sg."). It never puts persons together that belong to different moods: "1st sg. present indicative · 3rd sg. present subjunctive" stays two parts.
   - **Done when** core tests cover "rigole" (one short line as today), a form whose persons differ by mood (two parts), and the existing describe tests still pass.
3. **Publish.** Run the Dictionaries workflow; check "rigole", "est", "lisait", "perdue" in the drawer.
   - **Done when** the new dictionary is published and the drawer shows those four correctly (phone check).

### Word families (planned 2026-12-02)

**Goal.** A form ("lisait") is treated as part of its dictionary form's family ("lire"): its level is the family's, and its cards are the family's cards, so a learner has one word per family. Anki cards made from a form teach the form: the grammar shows, and the base form is revealed on a tap. On `feature/word-families`.

**Decisions (2026-12-02, design A):**
1. In the drawer, a form coloured through its dictionary form shows "Form of **lire** · to read". The level chips change the dictionary form ("Level of lire and its forms"); an "Only this form" switch, off by default, saves the form as its own word instead.
2. Cards for a form go to the dictionary form, and remember the form met (`card.form`). The sentence marks the form; the Anki note's Word is the form.
3. The form is described in the existing **Lemma** field ("imperfect indicative, 3rd sg." with the base form behind a tap, an HTML `<details>`), because AnkiDroid's API cannot add a field to an existing note type: old notes get it when they are sent again, and no second note type is needed.
4. Words lists forms saved on their own under their dictionary form when that is saved, as it does for the vocabulary check's forms.
5. "Mark the rest of this chapter as known" already leaves out forms coloured through their word.

**Steps:**
1. **Core: the form on a card.** Migration V23 adds `card.form` (empty: the word itself). The note's Word is the form when set, and the sentence marks the form. `pending_notes` takes a describer for the Lemma field, so the FFI can use the offline dictionary.
   - **Done when** core tests show a card of "lire" made from "lisait" yields Word "lisait", the sentence with "lisait" in bold, and a Lemma field with the grammar and "lire" behind a `<details>`.
2. **FFI: readings for the note.** `pending_anki_notes` looks up the form in the offline dictionary and describes it ("imperfect indicative, 3rd sg."); without a dictionary, just the base form behind the tap. `CardInput`/`SavedCard` carry `form`.
   - **Done when** an FFI test with the test dictionary yields the described Lemma field.
3. **Android: drawer.** For a form coloured through its word: the family line, the chips acting on the dictionary form, the "Only this form" switch, and the sentence card showing and adding the dictionary form's cards with the form.
   - **Done when** screenshots show it and, on the phone, saving a level on "lisait" changes "lire".
4. **Core: Words grouping.** Forms saved on their own are grouped under their saved dictionary form, like the vocabulary check's forms.
   - **Done when** core tests show a saved "lisait" with dictionary form "lire" listed under "lire".

### Listening (planned 2026-12-03)

**Goal.** Press play in the reader and the book is read aloud, sentence after sentence, from where you are to the end of the book: the sentence being read is highlighted and the page follows it, with pause, skip and speed. It works with every voice in Settings → Read aloud (the phone's, ElevenLabs, Gradium, MiniMax, Cartesia, OpenRouter, a local server). Mostly Android; the core is untouched apart from saving the position. On `feature/listening`.

**Decisions (2026-12-03):**
1. **The unit is the reader's row** (one sentence). Listening walks `state.rows`; headings are read too. At the end of a chapter it opens the next one and goes on, or stops, as set in the listening bar's menu ("Stop at the end of the chapter", off by default, remembered). Gaps between sentences are kept short by fetching the next sentence's audio while the current one plays (online voices; the audio cache already stores it, so a second listen costs nothing).
2. **Speaking reports when it ends.** `Speech` gets `speakAndWait(...)`, which returns `Finished`, `Stopped` or `Failed`, so the player knows to go on, stop, or fall back. Today only the `speaking` id going to `null` says it, which cannot tell "done" from "stopped".
3. **Controls** sit in a bar at the bottom of the reader while listening: play/pause, previous and next sentence, speed (0.75–1.5, remembered), and close. "Read from here" in a sentence's menu starts at that sentence; play starts at the first sentence on screen.
4. **Following the page:** the current row is highlighted and scrolled into view. When you scroll away yourself, following pauses and a "Back to the voice" chip brings it back. Tapping a word while listening pauses, as the drawer opens; closing it does not resume on its own.
5. **The position follows the voice:** the book's saved place is the sentence being read, so stopping and reopening continues there.
6. **Online voices cost money:** before the first chapter with an online voice, the bar shows the chapter's length in characters once ("about 24,000 characters"), since free tiers are small (ElevenLabs 10,000 a month). An optional setting "Voice for listening" (default: the same as read aloud; or the phone's voice) lets single words use the good voice and long listening the free one. A failing online voice falls back to the phone's for the rest of the session, with the usual note.
7. **First version: screen on** (agreed). While listening, the screen stays on and listening stops when the app leaves the screen. Playing with the screen off, with lock-screen and headphone controls, needs a media foreground service and a `MediaSession`; it is step 5, after the phone check.

**Steps:**
1. **Speech that reports its end.** `speakAndWait` for the phone's voice (`UtteranceProgressListener.onDone`/`onStop`/`onError`) and the online voices (`MediaPlayer` completion, stop, error), and `prefetch(text)` for online voices, which fills the audio cache without playing.
   - **Done when** JVM tests with fake engines show Finished, Stopped and Failed, and a prefetched sentence plays from the cache without a second request.
2. **The player.** A `ListeningPlayer` in the reader's view model: walks the rows from a start row, keeps the current row key in state, pauses, resumes, skips, changes speed, opens the next chapter at the end or stops there as set, saves the position, prefetches one sentence ahead, and falls back on failure.
   - **Done when** JVM tests with a fake speech walk a two-chapter book (going on, and stopping at the chapter's end when set), pause and resume on the same sentence, skip both ways, and stop at the end of the book.
3. **Reader UI.** The play button in the reader's top bar, the bottom bar, the highlight, following with "Back to the voice", "Read from here", keeping the screen on, the characters note for online voices, the bar's menu with "Stop at the end of the chapter", and the optional "Voice for listening" setting.
   - **Done when** screenshots show the bar and a highlighted sentence, and on the phone a chapter is read through into the next with the page following.
4. **Docs and phone check.** `SYSTEMS.md` (Read aloud → Listening), `PROGRESS.md`; on the phone with the phone's voice and with one online voice: gaps between sentences, pause in the middle of a sentence, a word tapped while listening, the screen rotated.
5. **Later: screen off.** A media foreground service (`FOREGROUND_SERVICE_MEDIA_PLAYBACK`) with a `MediaSession`, so listening goes on with the screen off and the lock screen and headphones can pause and skip.

**Not in this plan:** audio on Anki cards (the other half of the roadmap item) and read-along with LibriVox recordings.

### German (planned 2026-12-05)

Goal: a German book reads as well as a French one: words split and coloured right, an offline dictionary with forms, the vocabulary check, good Anki cards, listening, and a German book list. Many parts already know German: the preset `data/languages/de.toml`, capitalised nouns kept (`capitalises_nouns`), names for Explain and MiniMax, "Kapitel" for chapter announcements, gender labels in the dictionary.

**Done when:** a German Wikisource book imported on a phone splits its sentences right, shows dictionary entries for inflected forms ("Häuser" → Haus), saves "Haus" and "gehen" in their proper case, sends a card with its article, and reads aloud with a German voice; the vocabulary check works for German; the Book lists workflow publishes `de-books.sqlite.gz`.

1. **Dictionary and frequencies.** Run the Dictionaries workflow with `fr de`; check the German extract builds (it is large), its size, form → lemma links for plurals, conjugations and declined adjectives, and FrequencyWords' German list for the vocabulary check (names and capitalised nouns: the check must not drop nouns as names). Fix dictgen where German breaks it. Rust tests on a small German extract.
2. **Text rules.** German sentence splitting: ordinals and dates ("am 3. Mai", "der 2. Teil"), abbreviations ("z. B.", "u. a.", "usw.", "bzw.", "Nr.", "S.", "St."), quotes „…“ and »…« (German uses » to open, so listening's "open «" join must read the language's quote pair). Tests from self-written sentences, no copyrighted text.
3. **Case of saved words.** Today German keeps every capital, so "Gehen" at a sentence start is saved capitalised. Lower-case it when the dictionary knows the word only as a non-noun; keep nouns and names. Same for the vocabulary check and word tallies.
4. **Old spelling.** Public-domain books use pre-1996 spelling ("daß", "muß", "Thür", "seyn"). Look up a word not found under a modern spelling (ß → ss after a short vowel, "th" → "t"), and say so in the drawer ("old spelling of dass"). Check how much Wiktionary covers already first.
5. **Anki cards for German.** Nouns go to Anki with their article ("das Haus", from the dictionary's gender), and the plural if the dictionary has it; a setting in case someone does not want it. Decided 2026-12-05: on by default, for French as well. The article list in the preset already strips articles on import.
6. **Separable verbs and compounds** (decided 2026-12-05: built now, since split words change how tokens map to terms). "Er fängt morgen an": when the clause ends in a particle that forms a verb with the tapped word, suggest "anfangen" as the dictionary form. An unknown compound ("Bahnhofsuhr") shows its known parts in the drawer. Both as suggestions only, never automatic.
7. **German book list.** Make the Book lists workflow take a language, with its own counts cache and `de-books.sqlite.gz` in the manifest. German Wikisource has no export feed (2026-12-05), so the German list comes from Project Gutenberg's catalog.
8. **Small things in the app.** A German sample sentence for the voice test in Settings → Read aloud; check "Already know some German?", the screenshots and README ("French for now"); German voices for ElevenLabs, Gradium and Cartesia.
9. **Phone check** with a German book end to end, then merge.

Not in scope: the app's own interface in German (a separate localisation step), Fraktur scans (Wikisource books are transcribed).

### Audio on Anki cards (planned 2026-12-03, decided the same day)

**Goal.** With a setting on, each Anki card carries a recording of its whole sentence, made with a chosen voice, and AnkiDroid plays it with the sentence on the question side. Comes with a second version of the note type, and a way to recreate the cards Allreads made. The other half of the roadmap's "Listening" item. On `feature/card-audio`, after listening is merged.

**How AnkiDroid takes audio.** Its API (`api-v1.1.0`, already used) has `addMediaFromUri(uri, preferredName, mimeType)`: the app shares the file through a `FileProvider`, AnkiDroid copies it into its media folder and returns the field text to use, `[sound:name.mp3]`. A sound in a field is played when the side showing that field appears.

**Decisions (2026-12-03):**
1. **A new note type, "Allreads v2 (Language)",** with an **Audio** field after the existing six. The API cannot add fields to or change the templates of existing note types, so v2 is a new note type next to the old one; new cards use v2. The old "Allreads (Language)" note types stay as they are for cards not recreated.
2. **v2's design:** the sentence card's question shows the sentence and plays **{{Audio}}** (the recording) instead of AnkiDroid's own `{{tts}}`; when a card has no recording yet, the question falls back to `{{tts}}` (`{{^Audio}}…{{/Audio}}`). The answer shows the word, meaning, translation and the rest as today; the word card (when on) plays the recording on its answer, with the sentence. The styling stays as in v1.
3. **Settings → AnkiDroid → Card audio:**
   - **Sentence audio on cards** (off by default).
   - **Voice for cards:** any of the read-aloud services (ElevenLabs, Gradium, MiniMax, Cartesia, OpenRouter, a local server, or the phone's voice), with its own voice per language and model, defaulting to the read-aloud choices.
   - **When that voice cannot record** (no key, no credits, no network): either **fall back to the phone's voice**, or **wait** (the card stays queued without being sent, and is retried on later syncs). Settings shows how many cards are waiting for audio, with "Send them without audio" for when waiting is no longer wanted.
4. **Recorded once, then fixed:** once a card's recording is in Anki, it is never made again, even after the voice or model changes or the card's meaning or sentence is edited. Only recreating the card (below) records it anew.
5. **Recreate the cards (advanced):** Settings → AnkiDroid → "Recreate all cards…" deletes the notes Allreads made (never notes of imported words, and never notes Allreads did not create) and sends every card again as a v2 note with audio, keeping each word's level. It asks first, says how many notes and, for an online voice, roughly how many characters. Review history in Anki is lost for those notes; the dialog says so.

**Steps:**
1. **Core: v2 note type and the audio on cards.** `note_type` gains a version: v2 with the Audio field and the templates above. Migration V24 adds `card.audio_tag` (the `[sound:…]` text, empty until recorded) and records which note type version each `anki_note` was sent with. `build_note` fills Audio for v2. A queued card with the setting on and no tag is reported as needing audio. Preferences: `anki_audio`, `anki_audio_engine`, `anki_audio_voices`, `anki_audio_models`, `anki_audio_fallback` (`Phone` or `Wait`).
   - **Done when** core tests show the v2 note type's fields and templates, the tag in the Audio field, a card with a tag never reported as needing audio again (also after an edit), and the waiting cards counted.
2. **FFI:** `pending_anki_notes` carries the sentence to record and whether a recording is needed; `set_card_audio(card_id, tag)`; `cards_waiting_for_audio`; `send_waiting_without_audio`; `recreate_anki_notes` (lists the notes to delete and queues every card made by Allreads).
   - **Done when** an FFI test round-trips a tag into a v2 note's fields and recreating queues the made cards but not imported words'.
3. **Android: recording and sending.** In `AnkiSync`, before a v2 note is sent: record the sentence with the cards' voice (online through `speak_to_file` and the speech cache; the phone's with `TextToSpeech.synthesizeToFile`), share it through a `FileProvider` with `addMediaFromUri`, save the tag, send the note. On failure: the phone's voice, or keep the card waiting, as set. Note type v2 created per language like v1.
   - **Done when** JVM tests with a fake bridge and fake recorder show: a card sent with its sound; an edited card sent again without a new recording; a failing voice falling back to the phone's, or leaving the card queued and unsent when set to wait.
4. **Android: recreating.** Delete the listed notes through AnkiDroid's provider, then send the queue. A confirmation dialog with the counts.
   - **Done when** a JVM test with a fake bridge deletes only Allreads' notes and re-sends their cards as v2.
5. **Android: Settings.** The Card audio section (switch, voice, model, voice per language, fallback choice, cards waiting with "Send them without audio") and "Recreate all cards…".
   - **Done when** screenshots show the section and the dialog.
6. **Docs and phone check:** `SYSTEMS.md` (AnkiDroid), `PROGRESS.md`, `DECISIONS.md` (v2 note type); on the phone: a new card plays its sentence on the question in AnkiDroid, also after syncing to AnkiWeb and on the desktop; a card without audio speaks with AnkiDroid's voice; waiting and fallback both work; recreating replaces the old notes.

### Explain with AI (planned 2026-12-01)

**Goal.** Explain a word, a selected phrase or a whole sentence: a literal rendering, the natural translation, why they differ, the grammar that matters here, and whether it is an idiom, saying or set phrase (with its register and a near-equivalent). Opt-in: nothing is sent without a key and a tap. On `feature/explain`.

**Where.** The word drawer ("Explain" for the tapped word or the long-press-and-drag selection) and the sentence's translation panel (for the whole sentence). No extra button on every row.

**Answer.** JSON with the sections `literal`, `natural`, `why`, `grammar`, `expression`; empty ones are left out. If a model's reply is not valid JSON, it is shown as plain text. In the reader's native language by default; a setting can switch it to the book's language. The model is not named in the answer (it is chosen in Settings). "Save to notes" puts it in the word's notes, so it reaches the Anki card.

**Provider.** Behind a trait, so providers can be added or swapped: `AiProvider` with `complete(request) -> reply` and `models() -> Vec<Model>`. The first implementation is OpenAI-compatible chat completions, used for OpenRouter (a base URL; local models or other hosts can follow). Prompts, parsing and caching sit above the trait and know nothing about the provider. The model list keeps the free models (prices 0) and preselects one; free models come and go and have tight rate limits, so "busy, try again in a minute" is handled.

**Privacy.** Only the selection and the sentences around it are sent, never the word list. The key lives in the Android Keystore and is passed per call (never in the database, logs or backups). Settings says plainly that free models may log or train on the text.

1. **Core `assist`.** The trait, the OpenAI-compatible client (`ureq`), the prompt, parsing with the plain-text fallback, and an `explanation` cache table keyed by text, context, both languages, answer language, model and kind (migration). Asking again is free and works offline; "Ask again" skips the cache.
   - **Done when** core tests pass against a fake HTTP server: a JSON answer, a non-JSON answer, a rate limit, a rejected key, and a cache hit.
2. **FFI.** `explain(...) -> Explanation` and `ai_models(key) -> Vec<AiModel>`.
   - **Done when** Kotlin can call both from the JVM tests (with the fake server).
3. **Settings → AI.** Provider (OpenRouter for now), key, model picker (free models first), answer language (native by default), and the privacy note.
   - **Done when** the key is stored in the Keystore and the model list loads; screenshot test.
4. **Drawer.** "Explain" for a word and for a selection, with its sentence and the sentences around it; "Save to notes".
   - **Done when** the answer shows in the drawer and a repeat comes from the cache; screenshot test.
5. **Translation panel.** "Explain" for the whole sentence.
   - **Done when** the panel shows the explanation under the translation.
6. **Phone check** with real French text, including idioms ("tant que tu y es").

Good to write yourself: the OpenRouter implementation of `AiProvider` (one HTTP call behind a small trait), once the trait and its tests are in place.
