//! Sentence cards: one card per sentence a word was met in, each with its own
//! meaning. A word keeps its status; its cards keep what is about the sentence.

use rusqlite::{params, Connection, OptionalExtension, Row};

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
}

/// A saved card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: i64,
    pub term_id: i64,
    pub fields: CardFields,
}

const COLUMNS: &str = "id, term_id, meaning, sentence, sentence_translation, source_book, \
     source_chapter, notes";

impl Database {
    /// Adds a card to a word and returns the card's id. A word can have any
    /// number of cards; they are listed in the order they were added.
    ///
    /// # Errors
    /// Returns `NotFound` if the word does not exist, and a database error if the
    /// statement fails.
    pub fn add_card(&self, term_id: i64, fields: &CardFields) -> Result<i64, DbError> {
        if self.term(term_id)?.is_none() {
            return Err(DbError::NotFound {
                what: format!("term {term_id}"),
            });
        }
        Ok(insert_card(self.conn(), term_id, fields)?)
    }

    /// Replaces the fields of a card. The word and its other cards are untouched.
    ///
    /// # Errors
    /// Returns `NotFound` if no card has this id, and a database error if the statement fails.
    pub fn update_card(&self, card_id: i64, fields: &CardFields) -> Result<(), DbError> {
        let changed = self.conn().execute(
            "UPDATE card SET meaning = ?2, sentence = ?3, sentence_translation = ?4,
                 source_book = ?5, source_chapter = ?6, notes = ?7
             WHERE id = ?1",
            params![
                card_id,
                fields.meaning.trim(),
                fields.sentence.trim(),
                fields.sentence_translation.trim(),
                fields.source_book.trim(),
                fields.source_chapter.trim(),
                fields.notes.trim(),
            ],
        )?;
        require_one_changed(changed, || format!("card {card_id}"))
    }

    /// Deletes a card. Its word stays, with its other cards.
    ///
    /// # Errors
    /// Returns `NotFound` if no card has this id, and a database error if the statement fails.
    pub fn delete_card(&self, card_id: i64) -> Result<(), DbError> {
        let changed = self
            .conn()
            .execute("DELETE FROM card WHERE id = ?1", [card_id])?;
        require_one_changed(changed, || format!("card {card_id}"))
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
             source_chapter, notes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         RETURNING id",
        params![
            term_id,
            fields.meaning.trim(),
            fields.sentence.trim(),
            fields.sentence_translation.trim(),
            fields.source_book.trim(),
            fields.source_chapter.trim(),
            fields.notes.trim(),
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
    fn the_first_card_is_made_only_when_the_word_has_none_and_is_being_learned() {
        let db = french_db();
        let mut known = new_term("chat", Status::WellKnown);
        known.first_card = Some(fields("cat", "Le chat dort."));
        let id = db.save_term(&known).unwrap();
        assert!(db.cards_for_term(id).unwrap().is_empty());
        let mut learning = new_term("chat", Status::Learning(1));
        learning.first_card = Some(fields("cat", "Le chat dort."));
        db.save_term(&learning).unwrap();
        assert_eq!(db.cards_for_term(id).unwrap().len(), 1);
    }

    #[test]
    fn deleting_a_word_takes_its_cards_with_it() {
        let db = french_db();
        let id = db.save_term(&new_term("lit", Status::Learning(2))).unwrap();
        let card = db.add_card(id, &fields("bed", "Il dort.")).unwrap();
        db.delete_term(id).unwrap();
        assert!(db.card(card).unwrap().is_none());
    }
}
