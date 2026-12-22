# How Allreads' systems work

What each part builds, where its data comes from, what is in its files, and how the app uses them. The plan and the reasons behind choices are in `PLAN.md`, `IMPLEMENTATION_PLAN.md` and `DECISIONS.md`; this file describes how things work today.

## The big picture

```
GitHub Actions                         The phone
──────────────                         ─────────
CI ─────────────► APK (Releases) ───► Allreads app (Kotlin + Compose)
                                          │  UniFFI: a few coarse calls
Dictionaries ───► dictionaries release ─► Rust core (crates/core)
  (hand-run)       • fr-en.sqlite.xz         ├─ allreads.db (SQLite)
                   • dictionaries.json       ├─ books/
                                             ├─ dictionaries/
(book lists:       • fr.sqlite.xz            └─ catalogs/
 not built yet)    (listed in the same json)
```

- **`crates/core`**: all logic and storage: books, text, words, counting, dictionaries, book lists, the vocabulary check, DeepL, Anki note building.
- **`crates/ffi`**: thin UniFFI wrappers. Calls are coarse (a whole chapter, a whole book list, one band of check answers), never one per word. `App` is one object, but its calls are split by feature, one `impl App` per module (`books`, `chapters`, `words`, `dictionaries`, …); `src/lib.rs` lists them. What they share is in `app.rs`.
- **`crates/dictgen`**: the offline builders, run by GitHub Actions: `allreads-dictgen` (dictionaries, word frequencies) and `catalog` (book lists).
- **`android/app`**: the Compose UI, text-to-speech, the AnkiDroid bridge, downloads and settings.

Everything the app knows about the reader (saved words, levels, reading positions, check results) stays in `allreads.db` on the phone. Nothing is sent anywhere except DeepL translations (with the reader's own key), AnkiDroid cards (on the same phone), and the downloads below.

### Where the app keeps its data

In the app's private data folder:

| Path | What |
|---|---|
| `allreads.db` | The database: books, chapters, saved words, Anki links and queue, settings, progress, counts (migrations `crates/core/migrations`) |
| `books/` | Imported book files (EPUB, TXT) and covers |
| `dictionaries/<pair>.sqlite` | Installed offline dictionaries, e.g. `fr-en.sqlite` |
| `catalogs/<language>.sqlite` | Installed book lists for "Find a book", e.g. `fr.sqlite` |

API keys are not in there: they live in the Android Keystore and are passed into Rust per call.

### Explain with AI

Optional, and off until a key is saved in Settings → Explain with AI. The core's `assist` module holds an `AiProvider` trait (`complete`, `check_key`, `models`); the only implementation is `OpenAiCompatible`, used for OpenRouter (`https://openrouter.ai/api/v1`) and Google Gemini (its OpenAI-compatible endpoint, `https://generativelanguage.googleapis.com/v1beta/openai`). Google lists models without prices, so its Gemini chat models all count as free (its free tier, with rate limits), and it answers a wrong key with HTTP 400 "API key not valid". Each provider has its own key and its own chosen model. Prompts, parsing and the cache sit above the trait.

- **Asking:** the word drawer explains the tapped word or the long-press selection; a sentence's translation panel explains the whole sentence. The request carries the text, its sentence and the sentences around it, the book's language and the answer language (the native language, or the book's with the setting on).
- **Answer:** the model is asked for JSON with `literal`, `natural`, `why`, `grammar` and `expression`; a reply that is not JSON is shown as plain text. "Save to notes" adds it to the word's notes (and so its Anki card).
- **Cache:** table `explanation` (migration V20), keyed by text, context, both languages, kind and provider/model. "Ask again" skips it. The FFI holds the database only for the cache, not during the request.
- **Key check:** a new key is saved only once the provider accepts it: OpenRouter's `GET /key`, Google's and other hosts' `GET /models`. OpenRouter lists its models for any key, so the list is no check. A key without credits (402) counts as valid, as free models work with it.
- **Thinking:** kept low, since an explanation needs little reasoning and thinking models (Gemini 2.5 Flash and later) otherwise spend seconds on it before answering: Google gets `reasoning_effort: "low"`, OpenRouter `reasoning: {"effort": "low"}` (ignored by models that do not think), other hosts nothing. A model that refuses the setting (HTTP 400 about reasoning or thinking) is asked again without it.
- **Streaming (the default; Settings "Show answers as they are written", off waits for the whole answer):** the request asks for `stream: true` and the answer comes as server-sent events. As half a JSON object cannot be read, the streamed prompt asks for headed sections (`## literal`, `## natural`, `## why`, `## grammar`, `## expression`, points as `- `); `parse_sections` reads them after every piece, so the drawer fills in as the answer is written. A reply without headings shows as plain text; one in JSON anyway is read as before. The FFI passes the answer to a Kotlin listener at most every 150 ms; the listener returning false (its coroutine cancelled) stops the request. A fallback model is asked only if one fails before writing anything. Only finished answers are cached, under the same key as unstreamed ones; a stream that ends without `[DONE]` or a `finish_reason` counts as broken off and is an error, not a short answer. Debug builds log the time to the first section and in total (tag `Explain`).
- **Fallbacks:** up to two fallback models per provider, asked in order when the chosen one fails in a way another model may not: HTTP 5xx (e.g. Google's 503 at load spikes), 408, 404 (model removed), 429 or a network error (`AiError::worth_another_model`). A rejected key or missing credits stop at once. The answer is cached under the model that gave it, and a cached answer from any of the listed models is used.
- **Models:** Settings loads the provider's list, shows free ones (prices 0) and preselects the first; paid ones behind a switch.
- **Key:** encrypted with the Android Keystore next to the DeepL key, passed per call, never in the database, logs or backups.

### Backup and restore

Settings → Backup saves one zip (core `backup`) wherever the reader picks (the Storage Access Framework):

- `backup.json`: format, app version, date, schema version, numbers of books and words, whether books are in it.
- `allreads.db`: a `VACUUM INTO` snapshot (made in `backup-snapshot/` while holding the database, which is then let go, so the slow zip of books and covers does not block the app) without the parsed-chapter cache. Book and cover paths are stored as `@data/books/…`, since the data folder differs between phones and builds (the preview build has its own).
- `books/` and `covers/`: the files the books use. With "Include books" off the snapshot drops the books entirely, keeping words, settings and the rest.

Not included: offline dictionaries and book lists (downloaded again), and the DeepL key (never in the database). Restore copies the file to the cache, reads `backup.json` and asks to confirm; then the core unpacks it into `backup-work/`, checks the database (integrity check, migration to the current schema), makes the paths absolute for this folder, closes the open database, swaps `allreads.db`, `books/` and `covers/` (putting the old ones back if a move fails; `backup-old/` is kept if even that fails), and opens it again. If it cannot be opened again, every later call returns `RestartNeeded` and the app restarts, rather than going on with an empty stand-in database. The app then restarts so every screen loads the restored data. A backup from a newer format or schema is refused.

## Builds and releases

| Trigger | Workflow | What it publishes |
|---|---|---|
| Push to `main` | `ci.yml` | All checks (Rust fmt, clippy, docs, tests on stable, a build check on 1.91; Kotlin tests; lint), then the APK as a pre-release `v<version>-build.<n>` on GitHub Releases |
| Push to `feature/…` | `ci.yml` | The same checks; the APK ("Allreads Preview") only as a workflow artifact (Actions → the run → Artifacts, 90 days) |
| Tag `preview-*` | `ci.yml` | That build as a pre-release "Preview: …" |
| By hand | `dictionaries.yml` | Offline dictionaries with word frequencies, and the manifest, to the `dictionaries` release |

- APKs are debug builds signed with the fixed key in `android/app`, so each one installs over the last.
- "Allreads Preview" (`io.github.chflick.allreads.preview`) installs next to the normal app with its own data, so a branch's database changes never touch the real library.

## Offline dictionaries

**Source.** Wiktionary, via kaikki.org's machine-readable extracts (CC BY-SA 4.0).

**Build** (`dictionaries.yml`, run by hand from the Actions tab with a list of language codes):
1. Download `kaikki.org-dictionary-<Language>.jsonl.gz`.
2. `allreads-dictgen --input … --language fr --output fr-en.sqlite` keeps the language's entries, turns each headword into the app's term key (the same key the reader gives a tapped word), and stores meanings, synonyms and "form of" links.
3. Add word frequencies to the same file (see below).
4. Pack with xz (`-9e`, a 32 MiB window so the phone allocates no more than needed), compute the SHA-256, and write the manifest. The build stamp is the UTC date and time, so a second build on one day shows as an update.
5. Upload each `<pair>.sqlite.xz`, then `dictionaries.json`, to the `dictionaries` release, and delete the old `.gz` files. The book lists and the other languages' dictionaries the published manifest already lists are kept, so one language can be rebuilt on its own. The app unpacks xz, and gzip from releases before 2026-12-07, telling them apart by the first bytes (`unpack.rs`).

**File** (SQLite, schema in `crates/core/src/dictionary/schema.sql`):

| Table | What |
|---|---|
| `meta` | `format`, `pair` (`fr-en`), `source`, `built` (date), `entries`; `frequency_source` when frequencies were added |
| `entry` | A headword and part of speech: "lit" (noun), with IPA |
| `sense` | The entry's English meanings, in order |
| `synonym` | Words in the same language with the same meaning |
| `form` | Inflected forms and their dictionary form: "lisait" → "lire", with grammar tags. Each reading is one row's tag set, joined by "; ". A lemma's table gives one precise reading per cell, and it wins over the form's own page, whose one reading lumps every cell together ("rigole" keeps its five readings, not "first-person … third-person"). The page's reading is used only when the table has none (participles, some plurals). The drawer (core `describe_readings`) joins readings that differ only in person ("1st/3rd sg."), then those that differ only in mood with the same persons ("present indicative & subjunctive, 1st/3rd sg."), and never joins persons across moods |
| `reading`, `form_link` | How `form` is stored since 2026-12-05: each distinct tag text once in `reading`, and one row per form in `form_link` pointing to it. `form` is a view over the two with the old columns (an `INSTEAD OF INSERT` trigger fills both), so the app's queries did not change and files with the older `form` table still read. German repeats the same long readings across hundreds of thousands of forms; this took its file from 96 MB to 33 MB (French 45 → 30 MB) |
| `noun` | Optional: a noun's gender and plural (see German) |
| `frequency`, `frequency_form` | Optional: dictionary forms by frequency rank, and the forms counted under each |

**Manifest** (`dictionaries.json`): `format`, then per dictionary (and per definitions file, `fr-fr`) `pair`, `language`, `url`, `built`, `download_bytes`, `installed_bytes`, `sha256`, and `frequencies` (the frequency source, if any). Book lists are listed in the same file under `catalogs`.

**The list in the app** (`Dictionaries`; all downloads go through `HttpFetcher`, which uses OkHttp so that IPv4 and IPv6 are tried at once): fetched as the app starts, when Settings opens, when a tapped word has no dictionary, and for the library's cards. One fetch runs at a time and callers waiting for it share its result; a failed fetch is tried again after 1 and 3 seconds, and only then shows an error (with Try again in Settings). The last fetched list is saved (`dictionaries.json` in the app's cache) and shown at once on the next start while the fresh one loads, as the first request on a phone can take a long time. A download offered from the saved list fetches the fresh list first, so a rebuilt dictionary's new checksum is used.

**Updates:** when the published build of an installed dictionary is newer, Settings → Dictionaries shows "Update available" with an Update button (and the overview says so). The new file replaces the old one only once it is downloaded and checked.

**Install** (core `dictionary::install`): check the download's SHA-256 against the manifest, unpack it, open it and check its pair, then move it into place with an atomic rename. A file that fails any step is deleted, so a broken dictionary is never opened.

**Used for:**
- the word drawer (meanings, synonyms, IPA, dictionary forms, phrases);
- book counting: names, and forms counted with their dictionary form;
- the common form a word is saved in ("Perle" → "perle");
- the vocabulary check.

With readings stored once, the French dictionary is about 11 MB to download and 30 MB on the phone, the German one about 12 MB and 33 MB (measured from local builds; they apply once the dictionaries are published again).

**Definitions in the book's language** (`fr-fr`, `de-de`, `es-es`, since 2026-12-07): a second, optional download per language with real definitions in the language itself ("lit: Meuble sur lequel on se couche pour dormir…"), from that language's own Wiktionary edition (kaikki.org's `frwiktionary` raw extract). Same file format as a dictionary, but only `entry` and `sense`: no forms, synonyms, nouns or frequencies, as the `-en` dictionary has those.
- **Built** by the Dictionaries workflow for the codes in its `definitions` input: `dictgen --definitions --known-from fr-en.sqlite`. Senses that only say "form of X" are left out (and entries with nothing else), names too, and every word the `-en` dictionary doesn't know as a headword or dictionary form, since the app reaches definitions through it. Each sense keeps its labels in front: "(Figuré) Deviner.". French: 98,000 entries, 22 MB on the phone, 6.3 MB to download (without the known-words filter it was 98 MB).
- **Lookup:** `lookup_word` looks the word up in `fr-en` as before, then reads `fr-fr` for the word's own key and its dictionary forms' (at most three), so "lisait" shows the definitions of "lire". Without `fr-fr` installed, `definitions` is empty.
- **Drawer:** with translations hidden (Settings → "meanings in the book's language"), the definitions come first and open; otherwise a "Definitions in the book's language" link under the English meanings opens them. Two senses each, then "more".
- **In the app's lists** the definitions are a pair of their own ("French definitions (in French)") in Settings → Dictionaries. Everything that means "the dictionary for French" (the drawer's download offer, the library card, the vocabulary check) matches `fr-en` exactly, not any `fr-` file.
- Cards keep the meaning chosen; definitions are not put on cards.

### German

- **Sentences:** the preset lists German abbreviations (z. B., Prof., ca. …); short numbers before a dot are ordinals ("am 3. Mai"). Quote pairs are per language (`quotes`): German opens with „ and », so » after a sentence end starts the next sentence instead of closing the last one (French « … » as before). Listening's "open quote" join uses the language's pair.
- **Case of saved words:** German keeps a capital when the dictionary writes the word (or its dictionary form) with one ("Haus", "Essen"); a word written small everywhere is saved small ("Gehen" at a sentence start → "gehen").
- **Old spellings:** a word the dictionary does not find is tried with the preset's `old_spellings` (ß → ss, th → t, ey → ei …) and shown as a form of the modern word ("daß" → dass). Wiktionary already lists many old spellings as forms.
- **Separable verbs:** in a clause (split at punctuation and at und/oder/aber/denn/sondern) whose last word is a particle from the preset's `separable_particles`, an earlier word whose dictionary form makes a verb with the particle forms one word: "fängt … an" → anfangen. The reader colours both parts as one saved word and a tap on either opens it; the drawer suggests the verb from the offline dictionary; Anki cards bold both parts. The book's difficulty still counts the two parts separately.
- **Compounds:** a word neither the dictionary nor its old spelling knows is split into known parts (at least 3 letters, at most 3 parts, linking -s-, -en-, -er- … dropped), and the drawer shows "Bahnhof + Uhr" with their meanings. Only for languages that capitalise nouns.
- **Nouns:** dictionaries built from 2026-12-05 have a `noun` table (gender from the headword line, plural from the forms). The drawer shows "das Haus · die Häuser", and so do cards (see AnkiDroid).
- **Book list:** from Project Gutenberg's catalog (German Wikisource has no export feed); see Find a book.

### Spanish

- **Sentences:** ¿ and ¡ open a sentence and are not ends; the preset lists Spanish abbreviations (Sr., Sra., Dña., Ud., Vd., pág., núm. …). Dialogue with the dash (—Hola —dijo él—.) stays one sentence. Quotes `«»`, `“”`, `‘’`.
- **Forms:** the English Wiktionary lists verbs with pronouns attached as forms ("dámelo" → dar, "hablándole" → hablar, "vámonos" → ir), so no rule is needed; dictgen keeps only the verb from links like "decir combined with indirect object le/les and direct object lo".
- **Old spellings:** 19th-century accents on one-letter and short words (fué, dió, vió, á, é, ó). These rules match whole words only (`^á$=a` in `old_spellings`), so "está" keeps its accent. Wiktionary already lists many of them.
- **Case:** as French: a capitalised common word at a sentence start is saved small.
- **Nouns:** article and plural on cards ("la casa · las casas"), from the same `noun` table.
- **Book list:** from Project Gutenberg's catalog, like German (Spanish Wikisource has no export feed either).
- Dictionary measured 2026-12-07: 124,487 entries, 1.19 million forms (most are verbs with pronouns), 17,369 ranked words; 57 MB installed, 10.5 MB to download.

## Word frequencies and the vocabulary check

### Frequency data

`dictgen` reads a frequency list through a **`FrequencySource`** (`crates/dictgen/src/frequency.rs`). Each source turns its own file into records: a word form, how common it is (per million words), and its dictionary form if the source knows it.

| Source | Languages | What it gives | Licence |
|---|---|---|---|
| `Lexique` (Lexique 3, New, Pallier et al.) | French | Forms with their dictionary forms; frequencies from books and film subtitles, averaged | CC BY-SA 4.0 |
| `FrequencyWords` (Hermit Dave, OpenSubtitles 2018) | 60+ | Forms only, from film subtitles; dictionary forms come from the dictionary's own "form of" links | CC BY-SA 4.0 |
| `Books` (`gutenberg`: a folder of EPUBs, Project Gutenberg's in CI) | any | Forms only, counted with the app's own rules; each book weighs the same (its shares averaged), a word must be in 2 books, names are left out, and so are Gutenberg's English header and licence (only the text between the "*** START OF" and "*** END OF" lines counts) and readers with English notes (1 % or more "the", "and", "of") | public domain books |

`add_frequencies`:
- keeps only words the dictionary knows (which also drops names and typos);
- ranks dictionary forms by the summed frequency of their forms;
- writes `frequency` (up to 50,000 ranked dictionary forms) and `frequency_form` into the dictionary file, plus `frequency_source` in `meta`.

Whatever the source, the tables are the same, so the app never depends on the provider. A new provider is one more `FrequencySource`. Several sources can be given (`--frequencies` and `--frequency-source` repeated); their frequencies are averaged and the stored source name joins theirs with " + ". In CI, French uses Lexique (downloaded from lexique.org); every other language averages FrequencyWords' 50,000-word list with 300 Gutenberg books spread over the catalog in the language (`gutenberg_sample.py`, downloaded from the pglaf mirror with a pause, about 15 minutes a language).

**Why books too:** subtitles alone push spoken words up and literary ones down, so the vocabulary check's cut-off was off for a reader of novels. Measured on Spanish (2026-12-07, ranks from subtitles → mixed): *semblante* 14,314 → 2,496, *hidalgo* 16,407 → 3,400, *murmurar* 7,998 → 1,466, *rostro* 1,626 → 684; *corten* (cut!) 4,000 → 6,958, *okay* 2,038 → 3,970, *definitivamente* 1,202 → 2,003; *casa* 99 → 98. Ranked words went from 17,369 to 34,495, so every band of the check is filled. On the real data, French has 37,860 ranked dictionary forms with 125,374 word forms.

To add frequencies to an existing dictionary by hand:

```bash
cargo run --release -p allreads-dictgen -- --language fr --output fr-en.sqlite \
  --frequencies Lexique383.tsv --frequency-source lexique
```

### The check

Core `vocab_check::VocabCheck`. The app drives it as a `VocabCheckSession` one band at a time.

1. **Questions:**
   - About 6 dictionary forms from each of 11 frequency bands (top 250, 250–500, 500–1,000 … 16,000–24,000).
   - 10 made-up words mixed in. They are spliced from real words, use only letter sequences common in real words, are never one letter from a common word, and are checked against the dictionary.
   - Single letters and elided bits ("l", "l'un") are not asked.
2. **Stop:** after two bands in a row with fewer than half "yes", then 12 more words around where the reader's knowledge fades.
3. **Meaning questions:** then 6 words answered "yes" again, "What does *huella* mean?", with four choices and "I don't know" (`vocab_check/meanings.rs`).
   - **Which words:** from the band where the fitted chance of knowing a word falls below 95 %, then outwards, rarer bands first; never the 250 most common. There a "yes" to a word only recognised does the most harm; asking the band before it first wasted the questions on words the reader knows fully.
   - **Choices:** the word's first meaning, shortened (no brackets, up to the first ";", at most three comma parts). Wrong choices are first meanings of other ranked words with the same part of speech from the same or a neighbouring band, sharing no word with any of the word's meanings or with each other. Words that are two kinds of word ("placer": to please, and pleasure) and meanings that only point elsewhere ("misspelling of …") are not used. With fewer than 3 askable words the step is skipped.
   - The right choice shows for a moment after each pick.
4. **Scoring:**
   - Each band's "yes" share is corrected for the "yes" given to made-up words.
   - **Meanings only lower it:** a word answered wrong (or "I don't know") counts as "no". From the share of right picks (with 2 right picks added, so one slip weighs less), corrected for the 1-in-4 lucky pick, comes the chance that a "yes" is real; from the band of the first meaning question on, each band's share is at most what that says (words picked right count in full).
   - It is made to fall with rarity (pool-adjacent-violators).
   - Ranks between bands are read off a log-scale line.
5. **Choices:** "safe" marks up to where the chance of knowing stays at least 95 %; "more" goes down to 85 %. Each shows its expected accuracy.
6. **Rules that keep marks right:**
   - Words answered "no", or with a wrong meaning, are never marked; words with the right meaning always are.
   - A "yes" beyond the cut-off counts only when it is at least 90 % likely to be real.
   - With more than 30 % "yes" on made-up words, or no made-up words, nothing is offered.
7. **Applying:** the chosen dictionary forms and all their forms are saved as known, with the source "Vocabulary check"; each form keeps its dictionary form as lemma. Words already saved are left as they are. Known words get no Anki cards. The word list shows only the dictionary forms ("lire · and 12 forms"), and counts the words as imported (the Mine / Imported chips).
8. **After:**
   - **Undo** deletes the marked words nobody has touched since.
   - A marked word that leaves "known" counts as a correction and becomes the reader's own; its untouched marked forms go back to new with it. Undo of forgetting such a word brings it back with its forms and takes the correction back.
   - Undo of the whole check deletes the untouched marks; the ones kept (a meaning, a note or a card added) become the reader's own. Settings shows how many were set back.

On simulated readers with real French ranks, the safe choice is 98–99 % right in 40–90 questions; with 25 % guessing it is 97–98 % right. Simulated readers who say "yes" to 60 % of the words they have only seen were 92–96 % right before the meaning questions; with them they get about a third fewer wrong marks, while careful readers keep 92–97 % of their marks (a slip on a meaning costs a few).

**In the app:**
- A card in the library for new readers (next to the "Getting started" card with the DeepL key, the dictionary and the AnkiDroid deck), while the language's dictionary (installed or published) has frequencies.
- Settings → Dictionaries, with the counts and Undo.
- If the dictionary is not installed yet, the check downloads it first.

## Word forms following their word

With "lire" saved, "lisait", "lu" and its other forms take its level in the reader without being saved themselves.

- **Where the link comes from:** counting a book stores each word's dictionary form from the offline dictionary (`book_word.lemma_key`). Without a dictionary, or before the book is counted, forms do not follow.
- **Which dictionary form:** Wiktionary links many words to several ("suis": être, suivre, Old French estre; "elles": the suffix -eau). Core `pick_dictionary_form` leaves out affixes and phrases and, with word frequencies, takes the most common candidate, unless the word itself is more common ("il" is no form of "ils") or has meanings of its own and the candidate is not at least 10 times more common ("est" → "être", but "lit", bed, stays). Without frequencies only an unambiguous form gets one. A past participle used as an adjective is still its verb's form ("perdu" → "perdre", no ×10 needed), and chains are followed to their end, up to three steps ("perdue" → "perdu" → "perdre", "faite" → "fait" → "faire"). The word drawer's suggested dictionary form uses the same rule.
- **Which level:** a form's own level, if it is saved; else its dictionary form's; else the best-known saved form that names that dictionary form ("lis" with dictionary form "lire", as typed or in any case). Only learning and known levels pass on: an ignored word keeps its forms as they are. A form coloured this way is not raised by a double tap (it opens the drawer) and is not counted on the chapter-end card. Core `Database::followed_statuses`, used by `open_chapter`; the token carries `follows` ("lire"), and the drawer says "Level 4 through "lire"".
- **Book difficulty** uses the same levels: the library's "% new" matches what the reader colours.
- **Fixing saved forms:** Words → "Check forms" lists saved words whose stored dictionary form the dictionary disagrees with, with one tap to take the dictionary's; the drawer offers the dictionary's candidates as chips.
- **The vocabulary check still saves every form:** its forms come from the frequency source (Lexique), which links more forms than the dictionary's cautious pick, and they work with the switch off and before a book is counted.
- **Switches:** Settings → Learning, "Word forms follow their word" (on by default; stored with the other settings in the core's database). Each import has its own checkbox, stored per word (`term.forms_follow`): words imported with it off pass nothing on.
- **Families:** in the drawer, a form coloured through its saved word shows "Form of lire · to read"; the level chips change that word ("Level of lire and its forms"), and "Only this form" saves the form as its own word instead. A card made there belongs to the dictionary form and remembers the form (`card.form`): the note's Word is the form, the sentence marks the form, and the Lemma field shows the form's grammar ("imperfect indicative, 3rd sg.", from the offline dictionary) with the base form behind a tap (`<details>`), so old notes get it too when sent again, with no new note type. Words lists any form whose dictionary form is saved under that word ("and 2 forms").
- **Limit:** a form the dictionary files under one word can belong to another too ("été": "summer", or a form of "être").

## Book difficulty ("% new")

Core `word_tally`.

- **What is counted:** each book's words, once, into `book_word`: how often each term key occurs, whether it is a name, and its dictionary form.
- **Names:** a word the dictionary knows only as a name, or that the book always capitalises inside sentences, is left out. The capitals rule is skipped for languages that capitalise nouns (German).
- **The share:** running words that are not saved (directly, or through a saved dictionary form) out of all running words. The library card, the reader's top bar and "Find a book" all use it.
- **Dots:** green up to 5 %, amber up to 12 %, red beyond.
- **The count stamp:** each book stores the parser and counting version and the dictionary it was counted with (`count_stamp`). A book is counted again when that changes, for example after a dictionary is installed.

## Find a book (book lists)

**Status:** the French list is published (8,225 books from French Wikisource). Word counts are added run by run: each run of the Book lists workflow downloads and counts books not counted yet; the others show as "words not counted yet".

**File** (`catalogs/<language>.sqlite`, core `catalog`):

| Table | What |
|---|---|
| `info` | `format`, `language`, `count_stamp`, `built` |
| `word` | The 20,000 most common dictionary forms across the list, numbered by how common they are (0 = most common). Lists built before 2026-12 hold every word form, with its dictionary form's number |
| `book` | Title, author, subjects, EPUB link, popularity, year, running words, and `counts`: the book's (dictionary form number, count) pairs, packed as varints. Running words of dictionary forms beyond the 20,000 count as new |

Counts are kept per dictionary form ("lisait" under "lire"), for the 20,000 most common. On a sample of 200 Wikisource books this is a third of the size of keeping every word form, with the same share of new words for readers knowing up to 15,000 dictionary forms. About 8 KB a book: around 20–25 MB for all 8,225 French books (download on Wi-Fi).

**Build** (`book-lists.yml`, run by hand; input: hours to spend downloading, 5 by default):
1. Restore the counts cache (each book's counts from earlier runs, per count stamp, in the Actions cache: no book is downloaded twice).
2. Download the published French dictionary and French Wikisource's OPDS feed; `dictgen --bin wikisource` turns the feed into the book list (title, author, year, EPUB link, an id made from the page name; parts of larger works left out).
3. `catalog --missing` lists the books without counts, newest first. They are downloaded one at a time with a pause, until the time is up, and counted into the cache every 100 books; the EPUBs are then deleted (only counts are kept).
4. `catalog --counts-cache` builds the list: counted books with their counts, the rest without. Counted texts under 2,000 running words are left out.
5. Save the cache, upload `fr-books.sqlite.xz` and update `catalogs` in `dictionaries.json`.

Downloads: about 1 s per book from Wikisource's export service (200 of 200 worked in the sample), so all French books take two or three runs.

**In the app:**
- **Updates:** opening Find a book reads the published list; an installed book list with a newer build is downloaded in the background (on mobile data only up to 5 MB) and the books reload.
- Books without counts say "Words not counted yet", match no fit or length filter, and come after the counted ones (newest first). Get imports one, and the library counts it.
- Listed in `dictionaries.json` under `catalogs` and installed like a dictionary: checksum, unpack, check the language, atomic rename.
- **Search:** title, author and subjects, ignoring case and accents.
- **Fit:** each book against the saved words, using the same numbers as the library card, plus "N to learn" (new words met five or more times).
- **Best fit order:** books at most 5 % new first, those with the most words to learn ahead; then the rest, easiest first.
- **Get:** downloads the EPUB and imports it.

## AnkiDroid

- **Connection:** AnkiDroid's API through its content provider, with its permission. It works only with AnkiDroid installed on the same phone.
- **Note types and deck:** one note type per language, "Allreads (Language)", found by name or created. Cards go into the chosen deck.
- **Cards:** a word has any number of sentence cards (`card`): the sentence, its meaning in it, the sentence's translation, book, chapter and notes. Each card is its own AnkiDroid note (`anki_note`), with Word, Lemma, Translation (the card's meaning), Sentence, Sentence translation and Source. The first card is made when a word is saved in a sentence and has none yet, at any level, so the sentence is kept; "+ Card" adds more. AnkiDroid matches an unlinked card to an existing note only by Word and Sentence together, and never for a card without a sentence.
- **Article and plural:** with "Article and plural on cards" (on by default), a noun's Word field reads "das Haus · die Häuser" (German: der/die/das, plural always), "la maison", "l'arbre (m.)" or "le cheval · les chevaux" (French: plural only when irregular; no article for words starting with h, where l' and le/la cannot be told apart), from the offline dictionary. Also Spanish, Italian, Portuguese and Dutch articles. Cards made from a form keep the form.
- **Note versions:** each sent note keeps its version (`anki_note.version`), because AnkiDroid cannot change a note type once made. Version 1, "Allreads (Language)", has the six fields above; new notes go as version 2, "Allreads v2 (Language)", with a seventh field, Audio. Old notes stay on version 1 until the reader recreates them.
- **Sentence audio (Settings → AnkiDroid → Audio on cards):** when on, a card with a sentence is recorded before it is sent: with the voice for cards (or the read-aloud voice), saved as a file through a `FileProvider` and handed to AnkiDroid with `addMediaFromUri`; the tag `[sound:…]` is kept in `card.audio` and never changes afterwards. If the voice fails, the fallback is the phone's voice or waiting (the card stays queued; "Send them without audio" marks them `none`). The v2 sentence card plays Audio on the front, or Anki's `{{tts}}` when it is empty; the word card plays it on the back. "Recreate all cards…" deletes Allreads' notes in AnkiDroid (not imported ones) and sends every card again as version 2.
- **Outbox:** the queue (`anki_outbox`) holds cards. A card is queued when it is made (a hand-added card always, at any level; a first card at levels 1 to 4), when it is edited (if it was sent or waiting, or its word is at levels 1 to 4 and not imported from Anki), and when the word's dictionary form changes. A word raised or lowered to levels 1 to 4 has its never-sent cards queued; otherwise changing a level does not touch its cards. The queue is sent after saves, when the app resumes, and when a deck is chosen. A failed push stays queued.
- **Deleting a card:** a card already sent has its note suspended, as a forgotten word's cards are; one never sent just leaves the queue.
- **Forget:** forgetting a word suspends the notes of all its cards after a minute (the Undo window), via the `anki_suspend` queue, and tags them `allreads-forgotten`. Undo brings the cards back with their notes. AnkiDroid cannot un-suspend, so a word saved again gets a fresh card and the suspended one is deleted.
- **Import:** words come in from an AnkiDroid deck, an `.apkg` file, or a text/CSV export.
  - **Fields:** the core guesses the word field (not an index or a sentence field; "Word", "Front" and the like first) and the meaning field (by name: "Definition", "Back" …); the reader can change both, and sees the first notes as they will be saved.
  - **Levels:** one chosen level, or Anki's review progress. A word saved before keeps the better known level, unless "Replace levels and meanings" is ticked (for redoing an import).
  - **Forms:** whether the words' forms follow them in the reader is chosen per import.
  - **Taking it back:** right after, "Remove the N words it added"; later, Words → ⋮ → "Remove imported words…", by source. Words saved before the import, and words with a card Allreads made, stay.
  - Imported words show a badge. Allreads makes no card for them automatically, but a card added by hand is sent.

## Translation

DeepL, with the reader's own API key (free plan: 500,000 characters a month). Translations are cached in the database per text, context and language pair, so the same sentence is never sent twice.

## Read aloud

Settings → Read aloud → "Voices from" chooses who reads:

- **Phone voices:** Android's text-to-speech, with a choice of the phone's installed engines (its default, Google's, or apps such as Maise or Sherpa-onnx TTS that run natural voices on the phone). Allreads uses the chosen engine without changing the phone's default. A voice per language, as before.
- **For every service:** Settings explains how to set up its key (ElevenLabs' permissions, MiniMax's balance, a local server's optional key) and lists its models in a dropdown where it has a list (ElevenLabs `/v1/models`, MiniMax's fixed list, Gradium's one model, a local server's `/models`), else a text field.
- **ElevenLabs:** `POST /v1/text-to-speech/{voice}` with the `xi-api-key` header, MP3 back; model `eleven_multilingual_v2` unless another is picked from its list (`GET /v1/models`, text models only). Its voices speak every language with every model; voices made in the book's language are listed first. A single word is sent with its sentence around it (`previous_text`, `next_text`), and the v2.5 models (the only ones that accept it) get the book's `language_code`, so a lone word is not read as English. Single words and short phrases use their own model (Settings "Model for single words", Flash v2.5 by default), so sentences can stay on Multilingual v2, which cannot be told the language. Keys are scoped: Text to Speech (Access) to read, Voices (Read) and Models (Read) for the lists; a missing one is reported by name, and Settings says which to allow.
- **Gradium:** `POST /api/post/speech/tts` with the `x-api-key` header (`voice_id`, `text`, `output_format: wav`, `only_audio`), WAV back; voices from `/api/voices/`, one language each; the key is checked with `/api/usages/credits`. The routes follow Gradium's Python SDK.
- **MiniMax:** `POST /v1/t2a_v2` on `api.minimax.io` with a Bearer key; the audio comes back hex-encoded in JSON (MP3), and errors as `base_resp.status_code` (1004 key, 1008 balance, 1002 rate). The book's language goes along as `language_boost` ("French"), which helps single words. Voices from `POST /v1/get_voice` (system voice ids start with their language, so the book's come first); models from a fixed list (2.8, 2.6, 02, 01, each HD and Turbo; MiniMax has no list endpoint). Pay-as-you-go balance needed.
- **Cartesia:** `POST /tts/bytes` on `api.cartesia.ai` with a Bearer key and `cartesia-version: 2026-08-14` (`model_id`, `transcript`, `voice: {mode: id, id}`, MP3 `output_format`, `language`), MP3 back. Voices from `GET /voices` (100 a page, up to 5 pages), each in one language, so only the book's are listed; models from a fixed list (Sonic 3.5, 3, latest). The routes follow Cartesia's Python SDK.
- **OpenRouter:** its speech models (Fish Audio S2/S2.1 Pro, HeyGen…) through the same OpenAI `/audio/speech` as a local server, at `openrouter.ai/api/v1`, with the key saved for Explain unless another is saved for voices. The free Fish Audio S2.1 Pro is the usual model; Fish Audio speaks 80+ languages and takes the language from the text. The voice is optional (the model's own when empty, or a Fish Audio voice id). Models come from OpenRouter's list, kept to those whose output is audio, free ones first.
- **Local speech server:** any server speaking OpenAI's `/audio/speech` (Kokoro-FastAPI, LocalAI, openedai-speech…), at the address given (with its `/v1`); a key is optional, voices are listed if the server has `/audio/voices`, else typed. The core's HTTP client is not bound by Android's cleartext rules, so `http://` on the home network works.

How it works: core `speech` (`VoiceProvider` trait with `synthesize`, `voices`, `check_key`; `ElevenLabs`, `Gradium`, `OpenAiSpeech`). Audio is cached in `speech-cache/` under the data folder by provider (a local server also by its address), model, voice, language and text (SHA-256), at most 200 MB, oldest first out, so a sentence is fetched and paid for once and replays offline; the cache is not in backups. FFI `speak_to_file`, `voice_list`, `check_voice_key`. Kotlin: `SpeechRouter` picks the engine; `CloudSpeech` plays the file with `MediaPlayer` at the chosen speed; an online voice that fails (no network, key, credits) falls back to the phone's voice and the reader says why once. Keys per service in the Keystore (`voice_<service>`), checked before they are saved; never in the database, logs or backups. Settings say that the sentence is sent to the service.

### Listening to the book

The headphones button in the reader's top bar reads the book aloud from the first sentence on screen (`ListeningPlayer` in `ui/reader`). It walks the reader's rows one sentence at a time with the read-aloud voice, waiting for each to end through `Speech.speaking`; a sentence that never shows as started within 10 seconds counts as said. For online voices the next sentence's audio is fetched into the core's audio cache while the current one plays (`Speech.prefetch`), so there is little gap, and a second listen costs nothing.

- **What is said in one go:** a sentence is joined to the one before when it starts with a small letter (« — Elle est trop mignonne ! » with « craque Louisette. »), when the one before ends on a comma, colon, semicolon or dash or leaves a « open, and when the one before is very short (« Oui. »); never headings, and up to 400 characters. Dashes are not read out: an opening dash is dropped and one inside a sentence becomes a comma (`spokenText`, also used for a single sentence's play button). Online audio is fetched two sentences ahead.
- **Pauses and repeats:** a pause between sentences (Settings → Read aloud, none to 1 s, preference `listen_pause`, default 0.3 s), and 2 s when going on into the next chapter, then the chapter's title or "Chapitre 4" (in the book's language) unless its text starts with a heading. ↺ in the bar says the current sentence again; "Say each sentence twice" (preference `listen_twice`) is for shadowing. The speed set in the bar is kept per book (`listen_rates`); a book without one uses the read-aloud speed.
- **Controls:** a bar at the bottom with speed (0.75×–1.5×, the same speed as read-aloud), previous and next sentence, play/pause, a menu with "Stop at the end of the chapter" (also in the reader's ⋮ menu → Listening, a sheet like Text and page with this book's speed, the pause, the switches and the phone's voice for listening) (preference `listen_stop_at_chapter_end`, off: it goes on into the next chapter), and close. While listening, a sentence's play button reads on from that sentence, or pauses and resumes the current one.
- **Bar:** a thin line on top shows how far the voice is through the chapter; the speed pill opens a slider (0.5–1.5); ↺ sits next to it, away from previous/play/next.
- **Audio focus:** listening asks for audio focus while it plays: a call or another app pauses it, a short interruption resumes it afterwards, a notification sound only ducks it. Unplugging headphones or a Bluetooth disconnect ("becoming noisy") pauses it.
- **Following:** the sentence being read gets an amber bar in the margin and a faint wash behind its text (not its buttons), fading from one to the next, and kept in the upper part of the page. Dragging the page stops following; "Back to the voice", with an arrow towards the voice, turns it on again.
- **Pauses:** tapping a word (the drawer opens), and the app going to the background. Leaving the reader stops listening. The screen stays on while the reader is open; listening with the screen off is not built yet.
- **Place:** each sentence reached is saved as the book's position.
- **Cost:** starting with an online voice shows the characters left in the chapter. "Listen to books with the phone's voice" (preference `listen_with_phone`) keeps online voices for single words and sentences and listens with the phone's.

Model and voice lists from online services are kept in the app's cache directory (`SpeechLists`): Settings shows the last list at once while a fresh one loads (voices are fetched again after a day), and "Loading the models…" instead of a text field the first time. The phone's engine gets its voice and speed set only when they change, since setting them again makes some engines reload and sound choppy on short words.
