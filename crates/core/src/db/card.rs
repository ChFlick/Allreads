//! Sentence cards: one card per sentence a word was met in, each with its own
//! meaning. A word keeps its status; its cards keep what is about the sentence.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};

use super::term::{Status, NOW_MS};
use super::{require_one_changed, Database, DbError};

/// What a card says about its sentence. Every field may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardFields {
    /// The word's meaning in this sentence, e.g. "bed" for "lit" in *Il dort dans son lit*.
    pub meaning: String,
    pub sentence: String,
    /// The sentence's translation, if one was shown while reading.
    pub sentence_translation: String,
    pub source_book: String,
    pub source_chapter: String,
    pub notes: String,
    /// The form met in the sentence when it is not the word itself
    /// ("lisait" on a card of "lire"); empty for the word itself.
    pub form: String,
}

/// What the Words screen shows of a word's cards: how many there are and
/// their distinct, non-blank meanings, oldest card first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardSummary {
    pub count: usize,
    pub meanings: Vec<String>,
}

/// Where a card stands with `AnkiDroid`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CardAnki {
    /// Never sent, and not waiting: a known word's card, or one of a word
    /// imported with its own card in Anki.
    #[default]
    NotSent,
    /// Waiting to be sent, or to be sent again after an edit.
    Waiting,
    /// Sent, and nothing waiting: the note in `AnkiDroid` is up to date.
    Sent,
}

/// A saved card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: i64,
    pub term_id: i64,
    pub fields: CardFields,
    /// Read with the card; ignored when a card is written.
    pub anki: CardAnki,
}

const COLUMNS: &str = "id, term_id, meaning, sentence, sentence_translation, source_book, \
     source_chapter, notes, form, \
     EXISTS (SELECT 1 FROM anki_note n WHERE n.card_id = card.id), \
     EXISTS (SELECT 1 FROM anki_outbox o WHERE o.card_id = card.id)";

/// Where a meaning offered for a new card comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeaningSource {
    /// DeepL's translation in this sentence.
    Machine,
    /// The dictionary form's first meaning ("lire": to read); holds the form.
    DictionaryForm(String),
    /// A meaning the word already has: on a card, or its own.
    Saved,
}

/// A meaning offered for a new card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningChoice {
    pub text: String,
    pub source: MeaningSource,
}

/// The meanings to offer for a new card, likeliest first: DeepL's in this
/// sentence, the dictionary forms' (as `(lemma, meaning)`), the word's
/// meanings on its cards, then its own. Blank ones and repeats (in any case)
/// are left out; at most five.
#[must_use]
pub fn meaning_choices(
    machine: Option<&str>,
    dictionary_forms: &[(String, String)],
    card_meanings: &[String],
    own: &str,
) -> Vec<MeaningChoice> {
    let mut all = Vec::new();
    if let Some(text) = machine {
        all.push(MeaningChoice {
            text: text.into(),
            source: MeaningSource::Machine,
        });
    }
    for (lemma, meaning) in dictionary_forms {
        all.push(MeaningChoice {
            text: meaning.clone(),
            source: MeaningSource::DictionaryForm(lemma.clone()),
        });
    }
    for text in card_meanings.iter().map(String::as_str).chain([own]) {
        all.push(MeaningChoice {
            text: text.into(),
            source: MeaningSource::Saved,
        });
    }
    let mut seen: Vec<String> = Vec::new();
    let mut choices = Vec::new();
    for mut choice in all {
        choice.text = choice.text.trim().to_string();
        let folded = choice.text.to_lowercase();
        if choice.text.is_empty() || seen.contains(&folded) {
            continue;
        }
        seen.push(folded);
        choices.push(choice);
        if choices.len() == 5 {
            break;
        }
    }
    choices
}

/// The card a word's notes belong to in `sentence`: the card made in that
/// sentence, else the word's first card. `None` when it has no card.
#[must_use]
pub fn notes_card(cards: &[Card], sentence: &str) -> Option<i64> {
    let here = sentence.trim();
    cards
        .iter()
        .find(|card| !here.is_empty() && card.fields.sentence.trim() == here)
        .or_else(|| cards.first())
        .map(|card| card.id)
}

impl Database {
    /// Sets a word's notes as met in `sentence`: on its card for that
    /// sentence, else its first card; a word with no card gets one made from
    /// `new_card` when there are notes to keep. A card whose notes are
    /// already these is left alone (and not sent again).
    ///
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn set_sentence_notes(
        &self,
        term_id: i64,
        sentence: &str,
        notes: &str,
        new_card: &CardFields,
    ) -> Result<(), DbError> {
        let wanted = notes.trim();
        let cards = self.cards_for_term(term_id)?;
        match notes_card(&cards, sentence).and_then(|id| cards.iter().find(|c| c.id == id)) {
            Some(card) if card.fields.notes.trim() != wanted => {
                let fields = CardFields {
                    notes: wanted.to_string(),
                    ..card.fields.clone()
                };
                self.update_card(card.id, &fields)
            }
            Some(_) => Ok(()),
            None if wanted.is_empty() => Ok(()),
            None => {
                let fields = CardFields {
                    notes: wanted.to_string(),
                    ..new_card.clone()
                };
                self.add_card(term_id, &fields).map(|_| ())
            }
        }
    }

    /// Adds a card to a word and returns the card's id. A word can have any
    /// number of cards; they are listed in the order they were added.
    ///
    /// # Errors
    /// Returns `NotFound` if the word does not exist, and a database error if the
    /// statement fails.
    ///
    /// A card added by hand is queued for AnkiDroid whatever the word's level,
    /// and even for a word imported with a card in Anki.
    pub fn add_card(&self, term_id: i64, fields: &CardFields) -> Result<i64, DbError> {
        if self.term(term_id)?.is_none() {
            return Err(DbError::NotFound {
                what: format!("term {term_id}"),
            });
        }
        // The card and its queue entry are saved together or not at all.
        let transaction = self.conn().unchecked_transaction()?;
        let card_id = insert_card(self.conn(), term_id, fields)?;
        self.queue_for_anki(card_id)?;
        transaction.commit()?;
        Ok(card_id)
    }

    /// Makes a word's first card from the sentence it was met in, when the word
    /// has no card yet, at any level, so the sentence is kept. It is queued for
    /// AnkiDroid only while the word is being learned (levels 1 to 4) and has
    /// no card in Anki already. Returns the new card's id, or `None` when the
    /// word already had a card.
    pub(crate) fn make_first_card(
        &self,
        term_id: i64,
        status: Status,
        fields: &CardFields,
    ) -> Result<Option<i64>, DbError> {
        if count_cards(self.conn(), term_id)? > 0 {
            return Ok(None);
        }
        let card_id = insert_card(self.conn(), term_id, fields)?;
        if status.makes_anki_card() && !self.word_card_elsewhere(term_id)? {
            self.queue_for_anki(card_id)?;
        }
        Ok(Some(card_id))
    }

    /// Queues a word's cards that were never sent and are not waiting, once
    /// the word is at a level that makes cards (1 to 4): a word saved as known
    /// and later lowered to a learning level gets its notes then. Words with a
    /// card in Anki already are left alone.
    pub(crate) fn queue_unsent_cards(&self, term_id: i64, status: Status) -> Result<(), DbError> {
        if !status.makes_anki_card() || self.word_card_elsewhere(term_id)? {
            return Ok(());
        }
        let mut statement = self.conn().prepare(
            "SELECT c.id FROM card c
             WHERE c.term_id = ?1
               AND c.id NOT IN (SELECT card_id FROM anki_note)
               AND c.id NOT IN (SELECT card_id FROM anki_outbox)
             ORDER BY c.id",
        )?;
        let cards: Vec<i64> = statement
            .query_map([term_id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for card_id in cards {
            self.queue_for_anki(card_id)?;
        }
        Ok(())
    }

    /// Replaces the fields of a card. The word and its other cards are untouched.
    ///
    /// # Errors
    /// Returns `NotFound` if no card has this id, and a database error if the statement fails.
    pub fn update_card(&self, card_id: i64, fields: &CardFields) -> Result<(), DbError> {
        let changed = self.conn().execute(
            "UPDATE card SET meaning = ?2, sentence = ?3, sentence_translation = ?4,
                 source_book = ?5, source_chapter = ?6, notes = ?7, form = ?8
             WHERE id = ?1",
            params![
                card_id,
                fields.meaning.trim(),
                fields.sentence.trim(),
                fields.sentence_translation.trim(),
                fields.source_book.trim(),
                fields.source_chapter.trim(),
                fields.notes.trim(),
                fields.form.trim(),
            ],
        )?;
        require_one_changed(changed, || format!("card {card_id}"))?;
        // An edited card is pushed again if it was sent or waiting, so its note
        // is updated. Otherwise only while its word is being learned: a known
        // word's card, or one of a word with a card in Anki, stays unsent.
        let linked = self.anki_link(card_id)?.is_some();
        let (term_id, waiting): (i64, bool) = self.conn().query_row(
            "SELECT term_id, EXISTS (SELECT 1 FROM anki_outbox WHERE card_id = ?1)
             FROM card WHERE id = ?1",
            [card_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let learning = match self.term(term_id)? {
            Some(term) => term.status.makes_anki_card() && !self.word_card_elsewhere(term_id)?,
            None => false,
        };
        if linked || waiting || learning {
            self.queue_for_anki(card_id)?;
        }
        Ok(())
    }

    /// Deletes a card and its place in the queue. A card already pushed to
    /// `AnkiDroid` has its note queued for suspension, as a forgotten word's
    /// cards are. The note's term key is empty, so saving the word again does
    /// not cancel it: only forgetting a word can be undone that way.
    ///
    /// # Errors
    /// Returns `NotFound` if no card has this id, and a database error if the statement fails.
    pub fn delete_card(&self, card_id: i64) -> Result<(), DbError> {
        let card = self.card(card_id)?.ok_or_else(|| DbError::NotFound {
            what: format!("card {card_id}"),
        })?;
        let language_code: String = self.conn().query_row(
            "SELECT language_code FROM term WHERE id = ?1",
            [card.term_id],
            |row| row.get(0),
        )?;
        let transaction = self.conn().unchecked_transaction()?;
        if let Some(link) = self.anki_link(card_id)? {
            transaction.execute(
                &format!(
                    "INSERT INTO anki_suspend (note_id, language_code, term_key, queued_at)
                     VALUES (?1, ?2, '', {NOW_MS})
                     ON CONFLICT (note_id) DO UPDATE SET queued_at = excluded.queued_at"
                ),
                params![link.note_id, language_code],
            )?;
        }
        let changed = transaction.execute("DELETE FROM card WHERE id = ?1", [card_id])?;
        require_one_changed(changed, || format!("card {card_id}"))?;
        transaction.commit()?;
        Ok(())
    }

    /// The card with this id, if it exists.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn card(&self, card_id: i64) -> Result<Option<Card>, DbError> {
        let sql = format!("SELECT {COLUMNS} FROM card WHERE id = ?1");
        Ok(self
            .conn()
            .query_row(&sql, [card_id], card_from_row)
            .optional()?)
    }

    /// The card summary of every word in a language that has cards, by word
    /// id, in one query for the whole Words list.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn card_summaries(
        &self,
        language_code: &str,
    ) -> Result<HashMap<i64, CardSummary>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT c.term_id, c.meaning FROM card c JOIN term t ON t.id = c.term_id
             WHERE t.language_code = ?1 ORDER BY c.id",
        )?;
        let rows = statement.query_map([language_code], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut summaries: HashMap<i64, CardSummary> = HashMap::new();
        for row in rows {
            let (term_id, meaning) = row?;
            let summary = summaries.entry(term_id).or_default();
            summary.count += 1;
            let meaning = meaning.trim();
            if !meaning.is_empty() && !summary.meanings.iter().any(|m| m == meaning) {
                summary.meanings.push(meaning.to_string());
            }
        }
        Ok(summaries)
    }

    /// The cards of a word, oldest first.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn cards_for_term(&self, term_id: i64) -> Result<Vec<Card>, DbError> {
        let sql = format!("SELECT {COLUMNS} FROM card WHERE term_id = ?1 ORDER BY id");
        let mut statement = self.conn().prepare(&sql)?;
        let rows = statement.query_map([term_id], card_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// Inserts a card row and returns its id. Shared with `save_term`, which makes
/// a word's first card inside its own transaction.
pub(crate) fn insert_card(
    conn: &Connection,
    term_id: i64,
    fields: &CardFields,
) -> rusqlite::Result<i64> {
    conn.query_row(
        "INSERT INTO card (term_id, meaning, sentence, sentence_translation, source_book,
             source_chapter, notes, form)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         RETURNING id",
        params![
            term_id,
            fields.meaning.trim(),
            fields.sentence.trim(),
            fields.sentence_translation.trim(),
            fields.source_book.trim(),
            fields.source_chapter.trim(),
            fields.notes.trim(),
            fields.form.trim(),
        ],
        |row| row.get(0),
    )
}

/// How many cards a word has.
pub(crate) fn count_cards(conn: &Connection, term_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM card WHERE term_id = ?1",
        [term_id],
        |row| row.get(0),
    )
}

fn card_from_row(row: &Row) -> rusqlite::Result<Card> {
    Ok(Card {
        id: row.get(0)?,
        term_id: row.get(1)?,
        fields: CardFields {
            meaning: row.get(2)?,
            sentence: row.get(3)?,
            sentence_translation: row.get(4)?,
            source_book: row.get(5)?,
            source_chapter: row.get(6)?,
            notes: row.get(7)?,
            form: row.get(8)?,
        },
        anki: match (row.get::<_, bool>(9)?, row.get::<_, bool>(10)?) {
            (_, true) => CardAnki::Waiting,
            (true, false) => CardAnki::Sent,
            (false, false) => CardAnki::NotSent,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::term::Status;
    use crate::db::tests_support::{french_db, new_term};

    fn fields(meaning: &str, sentence: &str) -> CardFields {
        CardFields {
            meaning: meaning.into(),
            sentence: sentence.into(),
            ..CardFields::default()
        }
    }

    #[test]
    fn cards_are_listed_in_the_order_they_were_added() {
        let db = french_db();
        let lit = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        let first = db
            .add_card(lit, &fields("bed", "Il dort dans son lit."))
            .unwrap();
        let second = db
            .add_card(lit, &fields("reads", "Il lit un livre."))
            .unwrap();
        let cards = db.cards_for_term(lit).unwrap();
        assert_eq!(
            cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            [first, second]
        );
        assert_eq!(cards[1].fields.meaning, "reads");
    }

    #[test]
    fn a_card_can_be_changed_and_deleted_without_touching_its_word() {
        let db = french_db();
        let mut word = new_term("lit", Status::Learning(2));
        word.translation = "bed".into();
        let lit = db.save_term(&word).unwrap();
        let card = db.add_card(lit, &fields("bed", "Il dort.")).unwrap();
        let other = db.add_card(lit, &fields("reads", "Il lit.")).unwrap();
        db.update_card(card, &fields("bunk", "Il dort dans son lit."))
            .unwrap();
        assert_eq!(
            db.card(card).unwrap().unwrap().fields.sentence,
            "Il dort dans son lit."
        );
        db.delete_card(card).unwrap();
        assert!(db.card(card).unwrap().is_none());
        assert_eq!(db.cards_for_term(lit).unwrap()[0].id, other);
        assert_eq!(
            db.find_term("fr", "lit").unwrap().unwrap().translation,
            "bed"
        );
    }

    #[test]
    fn cards_need_a_word_and_must_exist_to_change() {
        let db = french_db();
        assert!(matches!(
            db.add_card(99, &fields("x", "y")),
            Err(DbError::NotFound { .. })
        ));
        assert!(matches!(
            db.update_card(99, &fields("x", "y")),
            Err(DbError::NotFound { .. })
        ));
        assert!(matches!(db.delete_card(99), Err(DbError::NotFound { .. })));
    }

    #[test]
    fn a_word_saved_at_another_level_keeps_its_cards() {
        let db = french_db();
        let mut first = new_term("homme", Status::Learning(1));
        first.first_card = Some(fields("man", "L'homme lit."));
        let id = db.save_term(&first).unwrap();
        db.save_term(&new_term("homme", Status::Learning(3)))
            .unwrap();
        // A new sentence is not made into a card by saving the word again:
        // that is what add_card is for.
        let mut again = new_term("homme", Status::Learning(2));
        again.first_card = Some(fields("man", "Un homme dort."));
        db.save_term(&again).unwrap();
        let cards = db.cards_for_term(id).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].fields.sentence, "L'homme lit.");
    }

    #[test]
    fn a_known_word_keeps_its_sentence_and_is_sent_once_it_is_learned() {
        let db = french_db();
        let mut known = new_term("chat", Status::WellKnown);
        known.first_card = Some(fields("cat", "Le chat dort."));
        let id = db.save_term(&known).unwrap();
        // The sentence is kept at any level, but a known word goes to no deck.
        let cards = db.cards_for_term(id).unwrap();
        assert_eq!(cards.len(), 1);
        assert!(db.anki_queue().unwrap().is_empty());
        // Editing that card does not send it either.
        db.update_card(cards[0].id, &fields("cat", "Le chat dort bien."))
            .unwrap();
        assert!(db.anki_queue().unwrap().is_empty());
        // Lowered to a learning level, its card is sent.
        db.set_term_status("fr", "chat", Status::Learning(2))
            .unwrap();
        assert_eq!(queued(&db), [cards[0].id]);
    }

    #[test]
    fn a_card_says_whether_it_is_waiting_or_in_anki() {
        let db = french_db();
        let id = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        let card = db.add_card(id, &fields("bed", "Il dort.")).unwrap();
        assert_eq!(db.card(card).unwrap().unwrap().anki, CardAnki::Waiting);
        let queue_id = db.anki_queue().unwrap()[0].queue_id;
        db.record_anki_push(card, queue_id, 501, 7, 1).unwrap();
        assert_eq!(db.card(card).unwrap().unwrap().anki, CardAnki::Sent);
        // Edited: waiting again, to update the note.
        db.update_card(card, &fields("a bed", "Il dort.")).unwrap();
        assert_eq!(db.cards_for_term(id).unwrap()[0].anki, CardAnki::Waiting);
    }

    #[test]
    fn notes_go_to_the_sentence_s_card_else_the_first() {
        let db = french_db();
        let id = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        // No card yet: notes make one; empty notes make none.
        db.set_sentence_notes(id, "Il lit.", "", &fields("reads", "Il lit."))
            .unwrap();
        assert!(db.cards_for_term(id).unwrap().is_empty());
        db.set_sentence_notes(id, "Il dort.", "a bed", &fields("bed", "Il dort."))
            .unwrap();
        let bed = db.cards_for_term(id).unwrap()[0].id;
        let reads = db.add_card(id, &fields("reads", "Il lit.")).unwrap();
        db.set_sentence_notes(id, "Il lit.", "a verb", &CardFields::default())
            .unwrap();
        let cards = db.cards_for_term(id).unwrap();
        assert_eq!(
            cards.iter().find(|c| c.id == reads).unwrap().fields.notes,
            "a verb"
        );
        // Another sentence: the first card's notes.
        assert_eq!(notes_card(&cards, "Ailleurs."), Some(bed));
        assert_eq!(notes_card(&[], "Il lit."), None);
    }

    #[test]
    fn meaning_choices_put_deepl_first_and_drop_repeats() {
        let choices = meaning_choices(
            Some("reads"),
            &[("lire".into(), "to read".into())],
            &["bed".into(), "Reads".into()],
            " bed ",
        );
        let texts: Vec<&str> = choices.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["reads", "to read", "bed"]);
        assert_eq!(
            choices[1].source,
            MeaningSource::DictionaryForm("lire".into())
        );
    }

    #[test]
    fn deleting_a_word_takes_its_cards_with_it() {
        let db = french_db();
        let id = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        let card = db.add_card(id, &fields("bed", "Il dort.")).unwrap();
        db.delete_term(id).unwrap();
        assert!(db.card(card).unwrap().is_none());
    }

    /// The cards waiting to be pushed, by card id.
    fn queued(db: &Database) -> Vec<i64> {
        db.anki_queue()
            .unwrap()
            .into_iter()
            .map(|q| q.card_id)
            .collect()
    }

    /// Saves a word as imported from Anki, with a card there already.
    fn import_from_anki(db: &Database, text: &str, status: Status) {
        db.import_words(
            "fr",
            "Anki · Vocabulaire",
            crate::db::import::ImportOptions {
                card_elsewhere: true,
                forms_follow: true,
                replace: false,
            },
            &[crate::db::import::ImportedWord {
                text: text.into(),
                meaning: Some("meaning".into()),
                status,
            }],
        )
        .unwrap();
    }

    #[test]
    fn a_card_added_by_hand_is_queued_at_any_level_and_for_an_imported_word() {
        let db = french_db();
        let known = db.save_term(&new_term("connu", Status::WellKnown)).unwrap();
        let card = db
            .add_card(known, &fields("known", "Un mot connu."))
            .unwrap();
        import_from_anki(&db, "chat", Status::Learning(2));
        let chat = db.find_term("fr", "chat").unwrap().unwrap().id;
        let imported = db.add_card(chat, &fields("cat", "Le chat.")).unwrap();
        assert_eq!(queued(&db), [card, imported]);
    }

    #[test]
    fn a_first_card_is_queued_only_at_levels_one_to_four_and_never_for_an_imported_word() {
        let db = french_db();
        let mut learning = new_term("lit", Status::Learning(2));
        learning.first_card = Some(fields("bed", "Il dort dans son lit."));
        let lit = db.save_term(&learning).unwrap();
        assert_eq!(queued(&db).len(), 1);
        assert_eq!(db.cards_for_term(lit).unwrap().len(), 1);

        // An imported word gets its card, but Anki already has one: not sent.
        import_from_anki(&db, "chat", Status::Learning(2));
        let mut imported = new_term("chat", Status::Learning(2));
        imported.first_card = Some(fields("cat", "Le chat dort."));
        let chat = db.save_term(&imported).unwrap();
        assert_eq!(db.cards_for_term(chat).unwrap().len(), 1);
        assert_eq!(queued(&db).len(), 1);
    }

    #[test]
    fn editing_a_pushed_card_queues_it_but_not_an_imported_words_unsent_card() {
        let db = french_db();
        let card = db
            .add_card(
                db.save_term(&new_term("lit", Status::Learning(2))).unwrap(),
                &fields("bed", "Il dort."),
            )
            .unwrap();
        db.link_anki_note(card, 1001, 1).unwrap();
        db.complete_anki_push(card).unwrap();
        db.update_card(card, &fields("bunk", "Il dort dans son lit."))
            .unwrap();
        assert_eq!(queued(&db), [card]);
        db.complete_anki_push(card).unwrap();

        import_from_anki(&db, "chien", Status::Learning(2));
        let mut dog = new_term("chien", Status::Learning(2));
        dog.first_card = Some(fields("dog", "Le chien court."));
        let dog = db.save_term(&dog).unwrap();
        let dog_card = db.cards_for_term(dog).unwrap()[0].id;
        db.update_card(dog_card, &fields("hound", "Le chien court."))
            .unwrap();
        assert!(queued(&db).is_empty());
    }

    #[test]
    fn deleting_a_pushed_card_queues_its_note_for_suspension_and_keeps_the_others() {
        let db = french_db();
        let mut word = new_term("lit", Status::Learning(2));
        word.first_card = Some(fields("bed", "Il dort dans son lit."));
        let lit = db.save_term(&word).unwrap();
        let first = db.cards_for_term(lit).unwrap()[0].id;
        let second = db
            .add_card(lit, &fields("reads", "Il lit un livre."))
            .unwrap();
        db.link_anki_note(first, 1001, 1).unwrap();
        db.delete_card(first).unwrap();
        assert_eq!(db.pending_anki_suspends(0).unwrap(), [1001]);
        assert_eq!(db.cards_for_term(lit).unwrap()[0].id, second);
        // Saving the word again does not cancel that suspension.
        db.save_term(&new_term("lit", Status::Learning(3))).unwrap();
        assert_eq!(db.pending_anki_suspends(0).unwrap(), [1001]);
    }

    #[test]
    fn deleting_an_unpushed_card_takes_its_place_in_the_queue() {
        let db = french_db();
        let lit = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        let card = db.add_card(lit, &fields("bed", "Il dort.")).unwrap();
        db.delete_card(card).unwrap();
        assert!(queued(&db).is_empty());
        assert!(db.pending_anki_suspends(0).unwrap().is_empty());
    }
}
