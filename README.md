# Allreads

[![CI](https://github.com/ChFlick/Allreads/actions/workflows/ci.yml/badge.svg)](https://github.com/ChFlick/Allreads/actions/workflows/ci.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)

Allreads is an open-source Android reader for learning a language from real books. You import an EPUB, read it with every word coloured by how well you know it, tap a word to look it up, and save it. Saved words become flashcards in [AnkiDroid](https://github.com/ankidroid/Anki-Android), with the sentence you found them in.

It works like LingQ or Smart Book, but it's free, open source, and keeps your data on your phone.

| Reading | Looking up a word | Your words | Library |
|---|---|---|---|
| ![The reader](docs/screenshots/reader-light.png) | ![The word drawer](docs/screenshots/wordDrawer-light.png) | ![The word list](docs/screenshots/words-light.png) | ![The library](docs/screenshots/library-light.png) |

<details>
<summary>Dark mode</summary>

| Reading | Looking up a word | Your words | Library |
|---|---|---|---|
| ![The reader, dark](docs/screenshots/reader-dark.png) | ![The word drawer, dark](docs/screenshots/wordDrawer-dark.png) | ![The word list, dark](docs/screenshots/words-dark.png) | ![The library, dark](docs/screenshots/library-dark.png) |

</details>

## Features

- **Your own books.** Import EPUB and plain-text files, web articles, or pasted text. Books open one sentence per line with a translate button for each sentence, and the app remembers where you stopped.
- **Find a book.** Search about 7,000 French books from Wikisource. Each one shows how much of it is new to you, so you can pick one at your level, and Get downloads it into your library.
- **See what you know.** Every word is coloured by its level: new, learning 1 to 5, known, or ignored. Forms follow their word, so once you know *lire*, *lisait* and *lu* show as known too (you can turn this off in Settings → Learning). Mark the rest of a chapter as known in one tap.
- **Vocabulary check.** A short yes/no test marks the common words you already know, so your first book isn't half underlined.
- **Look words up in context.** Tap a word for a translation that takes its sentence into account ([DeepL](https://www.deepl.com/pro-api), with your own free key), and for an offline dictionary entry with meanings, part of speech, pronunciation and the dictionary form (*lisait* → *lire*).
- **Phrases.** Save expressions like *pierre précieuse*; they're highlighted wherever they appear. The dictionary suggests phrases around the word you tap, or you can long-press and drag to select one.
- **Flashcards in AnkiDroid.** Saved words become sentence cards in a deck you choose, with the word in bold, its translation and the sentence's translation, and Anki reads the sentence aloud. Editing a word updates its card. Words saved while AnkiDroid is closed are sent later.
- **Bring your words.** Import the words you already know from an AnkiDroid deck, an `.apkg` file or a text/CSV export, with levels from your Anki reviews or one level for all.
- **Read aloud.** Hear any sentence or word with your phone's voices, at the speed you like.
- **Backup.** Save your words, books and settings to one file and restore it on a new phone (Settings → Backup).
- **Offline dictionary.** Download the French, German or Spanish → English dictionary in Settings (about 10–15 MB each). It's built from Wiktionary, and more languages can follow. A second, smaller download adds definitions in the book's language itself, from that language's own Wiktionary.
- **Languages.** French, German and Spanish, with dictionaries and the vocabulary check (Find a book has a French list so far); an English preset for reading. German knows its own ways: separable verbs ("fängt … an" is *anfangen*), compounds split into their parts, old spellings ("daß"), and nouns on cards with their article and plural ("das Haus · die Häuser").

## Privacy

- No accounts, no analytics, no tracking. Your books and words stay on your phone.
- Your DeepL key is stored encrypted with the Android Keystore and only sent to DeepL. Translations go to DeepL only when you ask for them, and they're cached so the same text is never sent twice.
- Otherwise the app only goes online to download what you ask for: the list of dictionaries and book lists (from this repository's releases), the ones you install, and books you get from Wikisource.

## Install

Download the APK from the [latest release](https://github.com/ChFlick/Allreads/releases/latest) and open it on your phone (Android 8.0 or newer). You may need to allow installing apps from your browser or file manager.

Releases from 1.0 on are signed with the project's release key. The test builds published before 1.0 (and the pre-releases built from `main`) use a different key, so Android won't update one into the other. To keep your data, save a backup in the test build (Settings → Backup), uninstall it, install the release and restore the backup.

Then, optionally:

1. **Translations:** get a free [DeepL API key](https://www.deepl.com/pro-api) and add it in Settings.
2. **Flashcards:** install [AnkiDroid](https://play.google.com/store/apps/details?id=com.ichi2.anki), then in Settings → AnkiDroid allow access and pick a deck.
3. **Offline dictionary:** Settings → Dictionaries → Download.

## How it works

Allreads is a thin Android app around a Rust core:

- **Rust core** (`crates/core`): EPUB and text parsing, sentence splitting and word keys per language, the SQLite database, the DeepL client, Anki notes, phrase matching, the offline dictionary, the vocabulary check and the book lists.
- **UniFFI** (`crates/ffi`) generates Kotlin bindings, so the app calls Rust like a Kotlin library through a few coarse calls (for example, a whole chapter of tokens at once).
- **Kotlin and Jetpack Compose** (`android/`): the screens, text-to-speech, and the AnkiDroid connection.
- **dictgen** (`crates/dictgen`): builds the offline dictionaries from [kaikki.org](https://kaikki.org)'s Wiktionary extracts, adds word frequencies, and builds the book lists. GitHub workflows publish them.

[`docs/SYSTEMS.md`](docs/SYSTEMS.md) explains how each part works. The plan, requirements and decisions are in [`docs/`](docs/).

## Building

See [CONTRIBUTING.md](CONTRIBUTING.md). You need Rust 1.91 or newer and the Android SDK, plus the NDK and `cargo-ndk` for the APK.

```bash
cargo test --workspace
cd android && ./gradlew assembleDebug
```

## Credits

- Language rules adapted from [Lukaisu](https://github.com/HugoFara/lukaisu) (MIT/Unlicense); see [NOTICE](NOTICE).
- Dictionary data from [Wiktionary](https://www.wiktionary.org), extracted by [kaikki.org](https://kaikki.org), under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- Word frequencies from [Lexique 3](http://www.lexique.org) (New, Pallier et al.) for French and [FrequencyWords](https://github.com/hermitdave/FrequencyWords) (Hermit Dave, from OpenSubtitles 2018) for other languages, both under CC BY-SA 4.0.
- Books in Find a book from [French Wikisource](https://fr.wikisource.org), under CC BY-SA. The book lists hold only titles, links and word counts, never the texts.
- The reading font is [Literata](https://github.com/googlefonts/literata), under the [SIL Open Font License](android/app/src/main/assets/licences/Literata-OFL.txt).
- Translations by [DeepL](https://www.deepl.com), with your own key.
- Flashcards through [AnkiDroid](https://github.com/ankidroid/Anki-Android)'s API.
- Downloads through [OkHttp](https://square.github.io/okhttp/) (Apache 2.0).
- Sample text in the screenshots: Jean de La Fontaine, *Le Coq et la Perle* (public domain).

## Licence

MIT. See [LICENSE](LICENSE).
