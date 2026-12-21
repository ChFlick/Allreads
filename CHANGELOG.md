# Changelog

## Unreleased

- Tapping a word opens it at once (only words a double tap can raise still wait for a second tap), with a short flash on the word. The word drawer opens lower and no longer blocks the page: you can keep scrolling and tap another word.
- Sentence buttons take less room: read aloud on the left, translate on the right. Settings can move either button to the other side or turn it off.
- What you typed for a word is kept when you tap another word, turn to another chapter, open another book or leave the app.
- Fixed: changing a word's level in Words erased the notes on its first card.
- Fixed: a late translation or explanation could land on the word opened after it; moving to another chapter while listening kept the voice in the old one; a recording cut off half-way could go on an Anki card.
- Listening skips rows without words, such as "* * *".
- Opening a saved word does less work, and saving waits less for the phone's storage.
- Screen readers can look up a word from the actions of its sentence.
- An article that takes too long to load can be cancelled, importing a book shows that it is working, and Find a book says so when it can't load its lists.

## 1.1.0

- German and Spanish: text rules, offline dictionaries from Wiktionary and book lists. German separable verbs, compounds and old spellings are understood, and cards show noun articles.
- Dictionaries can show definitions in the book's language, and download smaller (xz).
- Explain words, phrases and sentences with AI (OpenRouter or Google Gemini, with your own key), with fallback models and answers shown as they are written.
- Sentence cards: each saved sentence becomes its own AnkiDroid note, with optional sentence audio. Words lists a word's forms and cards, and shows whether each card is in AnkiDroid.
- Forms belong to their word's family: setting a form's level sets the family's.
- Listen to the whole book sentence after sentence, with your phone's voices, ElevenLabs, Gradium, MiniMax, Cartesia, OpenRouter or a local speech server.
- The vocabulary check asks a few meaning questions, so a word you only recognise isn't marked as known. German and Spanish word frequencies now mix subtitles with public-domain books from Project Gutenberg.

## 1.0.0

The first release. Allreads is an Android reader for learning a language from real books, with your words kept on your phone and flashcards in AnkiDroid.

- Read EPUB and text files, web articles and pasted text, one sentence per line, with every word coloured by how well you know it.
- Tap a word for a translation in context (DeepL, with your own key) and an offline dictionary entry. The French → English dictionary is built from Wiktionary.
- Save words and phrases at levels 1 to 5, known or ignored. Forms follow their word: knowing *lire* covers *lisait* and *lu*.
- Saved words become sentence cards in AnkiDroid. You can also import the words you know from an AnkiDroid deck, an `.apkg` file or a text/CSV export.
- A vocabulary check marks the common words you already know.
- Find a book: about 7,000 French books from Wikisource, each with its share of words new to you.
- Read aloud with your phone's voices, in light and dark themes.
- Back up your words, books and settings to one file, and restore it on another phone.

This release is signed with a new key, so a test build can't be updated to it. To keep your data: in the test build, Settings → Backup → Save a backup; uninstall it; install this release and restore the backup.
