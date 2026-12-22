//! `App`'s calls for reading: a chapter as coloured tokens, and marking the
//! rest of one as known.

use std::collections::HashMap;

use allreads_core::db::book::Book as BookRow;
use allreads_core::reader::{parse_blocks, ParsedChapter};
use allreads_core::text::phrases::{find_phrases, WordSlot};
use allreads_core::text::separable::{find_split_verbs, Slot};
use allreads_core::text::PARSER_VERSION;

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{
    saturate_u32, Chapter, ChapterBlock, MarkedKnown, PhraseMark, Token, WordStatus,
};

impl App {
    /// A chapter's tokens from the cache, or parsed and cached on a miss.
    fn parsed_chapter(&self, row: &BookRow, index: u32) -> Result<ParsedChapter, AllreadsError> {
        let cached = self.db()?.cached_chapter(row.id, index, PARSER_VERSION)?;
        if let Some(chapter) = cached.as_deref().and_then(ParsedChapter::from_bytes) {
            return Ok(chapter);
        }
        // Parse without holding the database lock.
        let rules = self.rules(&row.language_code)?;
        let blocks = self.opened_book(row.id)?.chapter_blocks(index as usize)?;
        let chapter = parse_blocks(&blocks, &rules);
        // The cache only saves time: if writing it fails, the chapter still opens.
        let _ = self
            .db()?
            .store_chapter_cache(row.id, index, PARSER_VERSION, &chapter.to_bytes());
        Ok(chapter)
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// One chapter as blocks of tokens, each word with its term key and status.
    /// The parse is cached; statuses are always read fresh, so call this again
    /// after saving a word to recolour the chapter.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book or language, `NotFound` if the book
    /// file is gone, and `ChapterOutOfRange` for a bad index.
    pub fn open_chapter(&self, book_id: i64, index: u32) -> Result<Chapter, AllreadsError> {
        let row = self.book_row(book_id)?;
        let parsed = self.parsed_chapter(&row, index)?;
        let statuses = self.db()?.term_statuses(&row.language_code)?;
        // From the book's counted words (empty until its difficulty was asked for).
        // Only from a count that is still current: after a dictionary change,
        // names and forms wait for the new count (the reader asks for one).
        let stamp = self.count_stamp(&row.language_code)?;
        let (names, lemmas) = {
            let db = self.db()?;
            if db.book_count_stamp(book_id)?.as_deref() == Some(stamp.as_str()) {
                (db.book_names(book_id)?, db.book_lemmas(book_id)?)
            } else {
                Default::default()
            }
        };
        // Levels that forms take from their word ("lisait" from "lire"), if switched on.
        // Without counted forms there is nothing to pass them on to, and reading
        // every saved word once more takes as long as reading their levels.
        let followed = if !lemmas.is_empty() && self.db()?.forms_follow_word()? {
            self.db()?.followed_statuses(&row.language_code)?
        } else {
            HashMap::new()
        };
        let status_of = |key: &str| {
            statuses
                .get(key)
                .map_or(WordStatus::New, |status| (*status).into())
        };
        // A word with no level of its own takes its dictionary form's: the
        // dictionary form, and the level.
        let follows = |key: &str| -> Option<(String, WordStatus)> {
            if statuses.contains_key(key) {
                return None;
            }
            let lemma = lemmas.get(key)?;
            let status = followed.get(lemma)?;
            Some((lemma.clone(), (*status).into()))
        };
        let mut next_phrase_id = 0;
        let rules = self.rules(&row.language_code)?;
        // A saved separable verb ("anfangen") marks both its parts in "fängt … an".
        let lemmas_of = |key: &str| -> Vec<String> {
            let mut found: Vec<String> = lemmas.get(key).cloned().into_iter().collect();
            found.push(key.to_string());
            found
        };
        let saved = |key: &str| statuses.contains_key(key);
        let blocks: Vec<ChapterBlock> = parsed
            .blocks
            .into_iter()
            .map(|block| {
                // Saved phrases in this block, by token range.
                let slots: Vec<WordSlot> = block
                    .tokens
                    .iter()
                    .map(|t| WordSlot {
                        key: t.key.as_deref(),
                        sentence: t.sentence,
                    })
                    .collect();
                let spans = find_phrases(&slots, &|key| statuses.contains_key(key));
                let mut marks: Vec<Option<PhraseMark>> = vec![None; block.tokens.len()];
                for span in spans {
                    let mark = PhraseMark {
                        id: next_phrase_id,
                        status: status_of(&span.key),
                        term_key: span.key,
                    };
                    next_phrase_id += 1;
                    for slot in &mut marks[span.first..=span.last] {
                        *slot = Some(mark.clone());
                    }
                }
                let mut start = 0;
                while start < block.tokens.len() {
                    let sentence = block.tokens[start].sentence;
                    let end = block.tokens[start..]
                        .iter()
                        .position(|t| t.sentence != sentence)
                        .map_or(block.tokens.len(), |n| start + n);
                    let sentence_slots: Vec<Slot> = block.tokens[start..end]
                        .iter()
                        .map(|t| Slot {
                            key: t.key.as_deref(),
                            text: &t.text,
                        })
                        .collect();
                    for split in find_split_verbs(&sentence_slots, &rules, &lemmas_of, &saved) {
                        let (verb, particle) = (start + split.verb, start + split.particle);
                        if marks[verb].is_some() || marks[particle].is_some() {
                            continue;
                        }
                        let mark = PhraseMark {
                            id: next_phrase_id,
                            status: status_of(&split.key),
                            term_key: split.key,
                        };
                        next_phrase_id += 1;
                        marks[verb] = Some(mark.clone());
                        marks[particle] = Some(mark);
                    }
                    start = end;
                }
                ChapterBlock {
                    heading_level: block.heading_level,
                    tokens: block
                        .tokens
                        .into_iter()
                        .zip(marks)
                        .map(|(token, phrase)| {
                            let followed = token.key.as_deref().and_then(follows);
                            Token {
                                status: token.key.as_deref().map(|key| {
                                    followed
                                        .as_ref()
                                        .map_or_else(|| status_of(key), |(_, status)| *status)
                                }),
                                follows: followed.map(|(lemma, _)| lemma),
                                name: token.key.as_ref().is_some_and(|k| names.contains(k)),
                                form_of_saved: token
                                    .key
                                    .as_ref()
                                    .and_then(|k| lemmas.get(k))
                                    .is_some_and(|lemma| statuses.contains_key(lemma)),
                                text: token.text,
                                term_key: token.key,
                                sentence: token.sentence,
                                italic: token.italic,
                                bold: token.bold,
                                phrase,
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        // The chapter's numbers, as the reader shows them.
        let mut words = 0_u64;
        let mut new_words = 0_u64;
        let mut word_statuses = HashMap::new();
        for token in blocks.iter().flat_map(|b| &b.tokens) {
            let (Some(key), Some(status)) = (&token.term_key, token.status) else {
                continue;
            };
            // A name counts only once saved on purpose.
            if token.name && status == WordStatus::New {
                continue;
            }
            words += 1;
            if status == WordStatus::New && token.phrase.is_none() && !token.form_of_saved {
                new_words += 1;
            }
            if !token.name && token.follows.is_none() {
                word_statuses.insert(key.clone(), status);
            }
        }
        let difficulty = allreads_core::db::progress::Difficulty {
            words,
            new_words,
            ..Default::default()
        };
        Ok(Chapter {
            book_id,
            index,
            blocks,
            difficulty: difficulty.into(),
            word_statuses,
        })
    }

    /// Marks every new word in a chapter, from block `from_block` to the end,
    /// as well known (PRD F8). Saved words keep their status. Returns how many
    /// words were added and their term ids, for [`App::undo_mark_known`].
    ///
    /// # Errors
    /// Returns `Missing` for an unknown book, and `ChapterOutOfRange` for a bad index.
    pub fn mark_rest_known(
        &self,
        book_id: i64,
        chapter_index: u32,
        from_block: u32,
    ) -> Result<MarkedKnown, AllreadsError> {
        let row = self.book_row(book_id)?;
        let parsed = self.parsed_chapter(&row, chapter_index)?;
        let words: Vec<(String, String)> = parsed
            .blocks
            .iter()
            .skip(from_block as usize)
            .flat_map(|block| &block.tokens)
            .filter_map(|token| Some((token.key.clone()?, token.text.clone())))
            .collect();
        let term_ids = self.db()?.mark_known(&row.language_code, &words)?;
        // Meanings from the offline dictionary, so the words are not bare in
        // Words (DeepL would cost quota for every word). Read the keys first,
        // so the database and the dictionary are never locked together.
        let keys: Vec<(i64, String)> = {
            let db = self.db()?;
            term_ids
                .iter()
                .filter_map(|id| db.term(*id).ok().flatten().map(|t| (*id, t.text)))
                .collect()
        };
        let meanings = self
            .with_dictionary(&row.language_code, |dictionary| {
                let mut meanings = Vec::new();
                for (id, key) in &keys {
                    let lookup = dictionary.lookup(key)?;
                    // The word's own first meaning, else its dictionary form's ("lisait": "lire").
                    let own = lookup
                        .entries
                        .iter()
                        .find_map(|e| e.senses.first().cloned());
                    let meaning = match (own, &lookup.dictionary_form) {
                        (Some(meaning), _) => Some(meaning),
                        (None, Some(form)) => dictionary
                            .lookup(form)?
                            .entries
                            .iter()
                            .find_map(|e| e.senses.first().cloned()),
                        (None, None) => None,
                    };
                    if let Some(meaning) = meaning {
                        meanings.push((*id, meaning));
                    }
                }
                Ok(meanings)
            })?
            .unwrap_or_default();
        self.db()?.fill_empty_translations(&meanings)?;
        Ok(MarkedKnown { term_ids })
    }

    /// Undoes [`App::mark_rest_known`], keeping any word whose status was
    /// changed since. Returns how many words went back to new.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn undo_mark_known(&self, term_ids: Vec<i64>) -> Result<u32, AllreadsError> {
        Ok(saturate_u32(self.db()?.undo_mark_known(&term_ids)?))
    }
}

#[cfg(test)]
mod tests {
    use allreads_core::db::term::Status;

    use super::*;
    use crate::records::{ImportOptions, ImportRow, ImportStatus};
    use crate::test_support::*;

    #[test]
    fn chapters_are_read_by_book_id_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let id = new_app(&dir)
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let app = new_app(&dir);
        let chapter = app.open_chapter(id, 1).unwrap();
        let texts: Vec<String> = chapter
            .blocks
            .iter()
            .map(|b| b.tokens.iter().map(|t| t.text.as_str()).collect())
            .collect();
        assert_eq!(texts, ["Chapitre deux", "La suite commence ici."]);
        assert_eq!(
            app.chapter_titles(id).unwrap(),
            [
                Some("Chapitre un".to_string()),
                Some("Chapitre deux".to_string())
            ]
        );
        assert!(matches!(
            app.open_chapter(id, 9),
            Err(AllreadsError::ChapterOutOfRange { index: 9, count: 2 })
        ));
    }

    fn word_statuses(chapter: &Chapter) -> Vec<(String, WordStatus)> {
        chapter
            .blocks
            .iter()
            .flat_map(|block| &block.tokens)
            .filter_map(|t| Some((t.text.clone(), t.status?)))
            .collect()
    }

    #[test]
    fn open_chapter_returns_blocks_of_tokens_with_statuses() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        save_word(&app, "Homme", Status::Learning(2));
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(chapter.blocks[0].heading_level, Some(1));
        assert_eq!(chapter.blocks[1].heading_level, None);
        let statuses = word_statuses(&chapter);
        assert!(statuses.contains(&("homme".into(), WordStatus::Learning { level: 2 })));
        assert!(statuses.contains(&("lisait".into(), WordStatus::New)));
        let italic: Vec<&str> = chapter.blocks[2]
            .tokens
            .iter()
            .filter(|t| t.italic)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(italic, ["livre"]);
    }

    #[test]
    fn non_words_have_no_key_or_status() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let chapter = app.open_chapter(id, 0).unwrap();
        for token in chapter.blocks.iter().flat_map(|b| &b.tokens) {
            assert_eq!(
                token.term_key.is_some(),
                token.status.is_some(),
                "{token:?}"
            );
            if token.term_key.is_none() {
                assert!(!token.text.chars().any(char::is_alphabetic), "{token:?}");
            }
        }
    }

    #[test]
    fn reopening_uses_the_cache_but_reads_statuses_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let first = app.open_chapter(id, 0).unwrap();
        assert!(app
            .db()
            .unwrap()
            .cached_chapter(id, 0, PARSER_VERSION)
            .unwrap()
            .is_some());
        save_word(&app, "livre", Status::WellKnown);
        let second = app.open_chapter(id, 0).unwrap();
        assert!(word_statuses(&first).contains(&("livre".into(), WordStatus::New)));
        assert!(word_statuses(&second).contains(&("livre".into(), WordStatus::WellKnown)));
    }

    #[test]
    fn a_corrupt_cache_entry_is_parsed_again() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let good = app.open_chapter(id, 0).unwrap();
        app.db()
            .unwrap()
            .store_chapter_cache(id, 0, PARSER_VERSION, b"garbage")
            .unwrap();
        assert_eq!(app.open_chapter(id, 0).unwrap(), good);
    }

    #[test]
    fn text_books_open_as_one_chapter_of_paragraphs() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "sample.txt"), "fr".into())
            .unwrap()
            .id;
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(chapter.blocks.len(), 2);
        assert!(chapter.blocks.iter().all(|b| b.heading_level.is_none()));
        assert!(matches!(
            app.open_chapter(id, 1),
            Err(AllreadsError::ChapterOutOfRange { index: 1, count: 1 })
        ));
    }

    /// Step 24's check on the Rust side: a saved phrase is marked where it appears.
    #[test]
    fn a_saved_phrase_is_marked_wherever_it_appears() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let book = app
            .import_book(copy_in(&dir, "sample.txt"), "fr".into())
            .unwrap();
        let saved = app
            .save_term(input(
                "Premier  paragraphe",
                WordStatus::Learning { level: 2 },
            ))
            .unwrap();
        assert_eq!(saved.term_key, "premier paragraphe");
        let chapter = app.open_chapter(book.id, 0).unwrap();
        let marked: Vec<(&str, u32)> = chapter
            .blocks
            .iter()
            .flat_map(|b| &b.tokens)
            .filter_map(|t| t.phrase.as_ref().map(|p| (t.text.as_str(), p.id)))
            .collect();
        // "premier", the space, "paragraphe": one occurrence, one id.
        assert_eq!(marked, [("premier", 0), (" ", 0), ("paragraphe", 0)]);
        let mark = chapter.blocks[0]
            .tokens
            .iter()
            .find_map(|t| t.phrase.clone())
            .unwrap();
        assert_eq!(mark.term_key, "premier paragraphe");
        assert_eq!(mark.status, WordStatus::Learning { level: 2 });
        // The words keep their own status too.
        assert_eq!(statuses_of(&chapter, "premier"), [WordStatus::New]);
    }

    #[test]
    fn a_form_takes_its_words_level_unless_switched_off() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        // Counting the book records each word's dictionary form ("lisait" → "lire").
        app.book_difficulty(id).unwrap();
        app.save_term(input("lire", WordStatus::Learning { level: 2 }))
            .unwrap();

        let lisait = |app: &App| {
            let chapter = app.open_chapter(id, 0).unwrap();
            let token = chapter
                .blocks
                .iter()
                .flat_map(|b| &b.tokens)
                .find(|t| t.term_key.as_deref() == Some("lisait"))
                .cloned()
                .unwrap();
            (token.status, token.follows)
        };
        assert_eq!(
            lisait(&app),
            (Some(WordStatus::Learning { level: 2 }), Some("lire".into()))
        );
        // Its own level wins.
        app.save_term(input("lisait", WordStatus::WellKnown))
            .unwrap();
        assert_eq!(lisait(&app), (Some(WordStatus::WellKnown), None));
        app.forget_term("fr".into(), "lisait".into()).unwrap();

        {
            let mut p = app.preferences().unwrap();
            p.forms_follow_word = false;
            app.set_preferences(p).unwrap();
        }
        assert_eq!(lisait(&app), (Some(WordStatus::New), None));
        {
            let mut p = app.preferences().unwrap();
            p.forms_follow_word = true;
            app.set_preferences(p).unwrap();
        }

        // A word imported with its forms kept apart passes nothing on.
        app.forget_term("fr".into(), "lire".into()).unwrap();
        let row = ImportRow {
            word: "lire".into(),
            meaning: None,
            progress: None,
        };
        app.import_words(
            "fr".into(),
            "List".into(),
            vec![row],
            ImportStatus::Fixed {
                status: WordStatus::WellKnown,
            },
            ImportOptions {
                from_anki: false,
                forms_follow: false,
                replace: false,
            },
        )
        .unwrap();
        assert_eq!(lisait(&app), (Some(WordStatus::New), None));
    }

    /// Step 13's check on the Rust side: saving a word recolours every occurrence.
    #[test]
    fn saving_a_word_recolours_every_occurrence_in_the_chapter() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let before = app.open_chapter(id, 0).unwrap();
        assert_eq!(
            statuses_of(&before, "homme"),
            [WordStatus::New, WordStatus::New]
        );

        let saved = app
            .save_term(input("homme", WordStatus::Learning { level: 2 }))
            .unwrap();
        assert_eq!(saved.term_key, "homme");

        let after = app.open_chapter(id, 0).unwrap();
        let learning = WordStatus::Learning { level: 2 };
        assert_eq!(statuses_of(&after, "homme"), [learning, learning]);
    }

    #[test]
    fn marked_known_words_get_the_dictionarys_meaning() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        app.mark_rest_known(id, 0, 1).unwrap();
        // "lisait" has no entry of its own: the meaning of its dictionary form "lire".
        let lisait = app
            .find_term("fr".into(), "lisait".into())
            .unwrap()
            .unwrap();
        assert!(!lisait.translation.is_empty());
    }

    #[test]
    fn mark_rest_known_skips_earlier_blocks_and_saved_words() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let id = app
            .import_book(copy_in(&dir, "tiny.epub"), "fr".into())
            .unwrap()
            .id;
        app.save_term(input("homme", WordStatus::Learning { level: 3 }))
            .unwrap();
        // Block 0 is the heading "Chapitre un"; start at block 1.
        let marked = app.mark_rest_known(id, 0, 1).unwrap();
        assert!(!marked.term_ids.is_empty());
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(statuses_of(&chapter, "chapitre"), [WordStatus::New]);
        assert_eq!(statuses_of(&chapter, "lisait"), [WordStatus::WellKnown]);
        assert_eq!(
            statuses_of(&chapter, "homme"),
            [
                WordStatus::Learning { level: 3 },
                WordStatus::Learning { level: 3 }
            ]
        );
        assert!(app.mark_rest_known(id, 0, 1).unwrap().term_ids.is_empty());
        // Undo puts the words back to new.
        let count = marked.term_ids.len() as u32;
        assert_eq!(app.undo_mark_known(marked.term_ids).unwrap(), count);
        let chapter = app.open_chapter(id, 0).unwrap();
        assert_eq!(statuses_of(&chapter, "lisait"), [WordStatus::New]);
    }
}
