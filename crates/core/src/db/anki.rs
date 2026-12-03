//! `AnkiDroid` notes and the queue of cards waiting to be pushed. Each card is
//! its own note; a word's cards are listed under the word.

use std::collections::HashSet;

use rusqlite::{params, OptionalExtension, Row};

use super::{require_one_changed, u32_column, Database, DbError};

/// The `AnkiDroid` note a card was pushed as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnkiLink {
    pub card_id: i64,
    pub note_id: i64,
    pub deck_id: i64,
    /// The note type version the note was sent as: 1 for "Allreads
    /// (Language)", 2 for "Allreads v2 (Language)" with its Audio field.
    pub version: u8,
}

/// A card waiting to be pushed to `AnkiDroid`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedCard {
    /// Changes each time the card is queued again, so a push of an older
    /// version cannot take a newer edit off the queue.
    pub queue_id: i64,
    pub card_id: i64,
    pub attempts: u32,
}

/// A card's `audio` when it was sent without a recording on purpose.
pub const NO_AUDIO: &str = "none";

impl Database {
    /// Records which `AnkiDroid` note a card was pushed as. Calling again for the
    /// same card replaces the link, so edits update the same note. A note that
    /// a saved card now owns is no longer waiting to be suspended.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn link_anki_note(&self, card_id: i64, note_id: i64, deck_id: i64) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM anki_suspend WHERE note_id = ?1", [note_id])?;
        self.conn().execute(
            "INSERT INTO anki_note (card_id, note_id, deck_id) VALUES (?1, ?2, ?3)
             ON CONFLICT (card_id) DO UPDATE SET
                 note_id = excluded.note_id,
                 deck_id = excluded.deck_id,
                 last_pushed_at = datetime('now')",
            params![card_id, note_id, deck_id],
        )?;
        Ok(())
    }

    /// The `AnkiDroid` note linked to a card, if it has been pushed.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn anki_link(&self, card_id: i64) -> Result<Option<AnkiLink>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT card_id, note_id, deck_id, version FROM anki_note WHERE card_id = ?1",
                [card_id],
                link_from_row,
            )
            .optional()?)
    }

    /// Whether any card of a word has been pushed to `AnkiDroid`. A word with
    /// such a card keeps it when the word is imported again.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn word_has_anki_note(&self, term_id: i64) -> Result<bool, DbError> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM anki_note n JOIN card c ON c.id = n.card_id
                            WHERE c.term_id = ?1)",
            [term_id],
            |row| row.get(0),
        )?)
    }

    /// The ids of a language's words with a card still waiting to be pushed to
    /// `AnkiDroid`, for the Words screen's "Waiting for AnkiDroid" filter.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn waiting_for_anki(&self, language_code: &str) -> Result<HashSet<i64>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT DISTINCT c.term_id FROM anki_outbox o
             JOIN card c ON c.id = o.card_id JOIN term t ON t.id = c.term_id
             WHERE t.language_code = ?1",
        )?;
        let rows = statement.query_map([language_code], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The ids of a language's words with a card in `AnkiDroid` and none
    /// waiting, for the Words screen's "In AnkiDroid" filter.
    ///
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn words_in_anki(&self, language_code: &str) -> Result<HashSet<i64>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT DISTINCT c.term_id FROM anki_note n
             JOIN card c ON c.id = n.card_id JOIN term t ON t.id = c.term_id
             WHERE t.language_code = ?1
               AND c.term_id NOT IN (SELECT c2.term_id FROM anki_outbox o JOIN card c2 ON c2.id = o.card_id)",
        )?;
        let rows = statement.query_map([language_code], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Queues a card for pushing. A card already waiting keeps one entry, but
    /// gets a new queue id and moves to the back, so a push that read the
    /// older version leaves it queued.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn queue_for_anki(&self, card_id: i64) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO anki_outbox (card_id) VALUES (?1)
             ON CONFLICT (card_id) DO UPDATE SET
                 id = (SELECT MAX(id) FROM anki_outbox) + 1,
                 queued_at = datetime('now')",
            [card_id],
        )?;
        Ok(())
    }

    /// Queues the cards of a word that already have an `AnkiDroid` note, so
    /// their note is updated: used when a change to the word shows on every
    /// card (its dictionary form, for example). Cards not yet pushed are left
    /// as they are.
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn queue_noted_cards(&self, term_id: i64) -> Result<(), DbError> {
        let mut statement = self.conn().prepare(
            "SELECT c.id FROM card c JOIN anki_note n ON n.card_id = c.id
             WHERE c.term_id = ?1 ORDER BY c.id",
        )?;
        let cards: Vec<i64> = statement
            .query_map([term_id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for card_id in cards {
            self.queue_for_anki(card_id)?;
        }
        Ok(())
    }

    /// Cards waiting to be pushed, oldest first.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn anki_queue(&self) -> Result<Vec<QueuedCard>, DbError> {
        let mut statement = self
            .conn()
            .prepare("SELECT id, card_id, attempts FROM anki_outbox ORDER BY id")?;
        let rows = statement.query_map([], queued_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Counts a failed push attempt for a queued card.
    /// # Errors
    /// Returns `NotFound` if no row matches, and a database error if the statement fails.
    pub fn record_anki_attempt(&self, card_id: i64) -> Result<(), DbError> {
        let changed = self.conn().execute(
            "UPDATE anki_outbox SET attempts = attempts + 1 WHERE card_id = ?1",
            [card_id],
        )?;
        require_one_changed(changed, || format!("queued card {card_id}"))
    }

    /// Records a successful push: links the card to its note and takes it off
    /// the queue, in one transaction. If the card was queued again since
    /// `queue_id` was read (edited during the push), it stays queued, so the
    /// edit is pushed next time as an update of the same note.
    ///
    /// # Errors
    /// Returns a database error if the card does not exist or a statement fails.
    pub fn record_anki_push(
        &self,
        card_id: i64,
        queue_id: i64,
        note_id: i64,
        deck_id: i64,
        version: u8,
    ) -> Result<(), DbError> {
        let transaction = self.conn().unchecked_transaction()?;
        self.link_anki_note(card_id, note_id, deck_id)?;
        transaction.execute(
            "UPDATE anki_note SET version = ?2 WHERE card_id = ?1",
            params![card_id, version],
        )?;
        transaction.execute(
            "DELETE FROM anki_outbox WHERE card_id = ?1 AND id = ?2",
            [card_id, queue_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The `[sound:…]` text of a card's recording in `AnkiDroid`: empty until
    /// recorded, [`NO_AUDIO`] when it was sent without one on purpose.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn card_audio(&self, card_id: i64) -> Result<String, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT audio FROM card WHERE id = ?1", [card_id], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or_default())
    }

    /// Saves a card's recording once `AnkiDroid` has it. It is never made again
    /// for this card, whatever changes, unless its notes are recreated.
    /// # Errors
    /// Returns `NotFound` if the card does not exist, and a database error if the statement fails.
    pub fn set_card_audio(&self, card_id: i64, audio: &str) -> Result<(), DbError> {
        let changed = self.conn().execute(
            "UPDATE card SET audio = ?2 WHERE id = ?1",
            params![card_id, audio],
        )?;
        require_one_changed(changed, || format!("card {card_id}"))
    }

    /// Queued cards still without a recording, which wait while the cards'
    /// voice cannot record (when set to wait instead of using the phone's voice).
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn cards_waiting_for_audio(&self) -> Result<u32, DbError> {
        Ok(self.conn().query_row(
            "SELECT COUNT(*) FROM anki_outbox o JOIN card c ON c.id = o.card_id
             WHERE c.audio = '' AND trim(c.sentence) != ''",
            [],
            |row| row.get(0),
        )?)
    }

    /// Lets the queued cards without a recording go without one: they are sent
    /// with an empty Audio field, and never recorded later.
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn send_waiting_without_audio(&self) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE card SET audio = ?1
             WHERE audio = '' AND id IN (SELECT card_id FROM anki_outbox)",
            [NO_AUDIO],
        )?;
        Ok(())
    }

    /// How many notes Allreads has in `AnkiDroid`, for "Recreate all cards".
    /// # Errors
    /// Returns a database error if the statement fails.
    pub fn anki_note_count(&self) -> Result<u32, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT COUNT(*) FROM anki_note", [], |row| row.get(0))?)
    }

    /// Forgets every note Allreads sent to `AnkiDroid` and queues their cards
    /// again, without recordings, so they go as new v2 notes with audio.
    /// Returns the note ids, which the caller deletes in `AnkiDroid`. Only
    /// notes Allreads made are linked, so imported words' notes are never among them.
    /// # Errors
    /// Returns a database error if a statement fails.
    pub fn recreate_anki_notes(&self) -> Result<Vec<i64>, DbError> {
        let transaction = self.conn().unchecked_transaction()?;
        let links: Vec<(i64, i64)> = {
            let mut statement =
                transaction.prepare("SELECT card_id, note_id FROM anki_note ORDER BY card_id")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (card_id, _) in &links {
            self.queue_for_anki(*card_id)?;
        }
        transaction.execute(
            "UPDATE card SET audio = '' WHERE id IN (SELECT card_id FROM anki_note)",
            [],
        )?;
        transaction.execute("DELETE FROM anki_note", [])?;
        transaction.commit()?;
        Ok(links.into_iter().map(|(_, note)| note).collect())
    }

    /// Removes a card from the queue after it has been pushed.
    /// # Errors
    /// Returns `NotFound` if no row matches, and a database error if the statement fails.
    pub fn complete_anki_push(&self, card_id: i64) -> Result<(), DbError> {
        let changed = self
            .conn()
            .execute("DELETE FROM anki_outbox WHERE card_id = ?1", [card_id])?;
        require_one_changed(changed, || format!("queued card {card_id}"))
    }
}

fn link_from_row(row: &Row) -> rusqlite::Result<AnkiLink> {
    Ok(AnkiLink {
        card_id: row.get(0)?,
        note_id: row.get(1)?,
        deck_id: row.get(2)?,
        version: row.get(3)?,
    })
}

fn queued_from_row(row: &Row) -> rusqlite::Result<QueuedCard> {
    Ok(QueuedCard {
        queue_id: row.get(0)?,
        card_id: row.get(1)?,
        attempts: u32_column(row, 2)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::card::CardFields;
    use crate::db::term::{NewTerm, Status};
    use crate::db::tests_support::french_db;

    /// A word with one card, saved at level 1 with no card made automatically.
    /// Returns the word's id and the card's id.
    fn word_with_card(db: &Database, text: &str) -> (i64, i64) {
        let term = db
            .save_term(&NewTerm {
                language_code: "fr".into(),
                text: text.into(),
                lemma: None,
                status: Status::Learning(1),
                translation: "cat".into(),
                parent_id: None,
                first_card: None,
            })
            .unwrap();
        let card = db
            .add_card(
                term,
                &CardFields {
                    meaning: "cat".into(),
                    sentence: "Le chat dort.".into(),
                    ..CardFields::default()
                },
            )
            .unwrap();
        (term, card)
    }

    /// Empties the queue as a push would, so a test starts from nothing waiting.
    fn clear_queue(db: &Database) {
        for queued in db.anki_queue().unwrap() {
            db.complete_anki_push(queued.card_id).unwrap();
        }
    }

    #[test]
    fn a_word_is_in_anki_once_sent_and_not_while_waiting() {
        let db = french_db();
        let (word, card) = word_with_card(&db, "chat");
        assert!(db.words_in_anki("fr").unwrap().is_empty());
        let queue_id = db.anki_queue().unwrap()[0].queue_id;
        db.record_anki_push(card, queue_id, 501, 7, 1).unwrap();
        assert!(db.words_in_anki("fr").unwrap().contains(&word));
        // Edited: waiting again, so not counted as in AnkiDroid until sent.
        db.queue_for_anki(card).unwrap();
        assert!(db.words_in_anki("fr").unwrap().is_empty());
    }

    #[test]
    fn linking_a_card_records_its_note() {
        let db = french_db();
        let (_, card) = word_with_card(&db, "chat");
        db.link_anki_note(card, 1001, 77).unwrap();
        assert_eq!(
            db.anki_link(card).unwrap(),
            Some(AnkiLink {
                card_id: card,
                note_id: 1001,
                deck_id: 77,
                version: 1,
            })
        );
    }

    #[test]
    fn relinking_replaces_the_note_instead_of_adding_one() {
        let db = french_db();
        let (_, card) = word_with_card(&db, "chat");
        db.link_anki_note(card, 1001, 77).unwrap();
        db.link_anki_note(card, 2002, 77).unwrap();
        assert_eq!(db.anki_link(card).unwrap().unwrap().note_id, 2002);
    }

    #[test]
    fn queuing_twice_keeps_one_entry() {
        let db = french_db();
        let (_, card) = word_with_card(&db, "chat");
        clear_queue(&db);
        db.queue_for_anki(card).unwrap();
        db.queue_for_anki(card).unwrap();
        assert_eq!(db.anki_queue().unwrap().len(), 1);
    }

    #[test]
    fn an_edit_during_a_push_stays_queued() {
        let db = french_db();
        let (_, card) = word_with_card(&db, "chat");
        let read = db.anki_queue().unwrap()[0].queue_id;
        // The user edits the card while the push is under way.
        db.queue_for_anki(card).unwrap();
        db.record_anki_push(card, read, 1001, 7, 1).unwrap();
        assert_eq!(db.anki_queue().unwrap().len(), 1);
        assert_eq!(db.anki_link(card).unwrap().unwrap().note_id, 1001);
        let current = db.anki_queue().unwrap()[0].queue_id;
        db.record_anki_push(card, current, 1001, 7, 1).unwrap();
        assert!(db.anki_queue().unwrap().is_empty());
    }

    #[test]
    fn requeuing_moves_a_card_to_the_back() {
        let db = french_db();
        let (_, first) = word_with_card(&db, "chat");
        let (_, second) = word_with_card(&db, "chien");
        db.queue_for_anki(first).unwrap();
        let order: Vec<i64> = db.anki_queue().unwrap().iter().map(|q| q.card_id).collect();
        // Both were queued when made; the requeued one goes to the back.
        assert_eq!(order, [second, first]);
    }

    #[test]
    fn failed_attempts_are_counted_then_the_card_is_completed() {
        let db = french_db();
        let (_, card) = word_with_card(&db, "chat");
        db.record_anki_attempt(card).unwrap();
        db.record_anki_attempt(card).unwrap();
        assert_eq!(db.anki_queue().unwrap()[0].attempts, 2);
        db.complete_anki_push(card).unwrap();
        assert!(db.anki_queue().unwrap().is_empty());
    }

    #[test]
    fn two_cards_of_one_word_are_two_queue_entries() {
        let db = french_db();
        let (term, first) = word_with_card(&db, "lit");
        let second = db
            .add_card(
                term,
                &CardFields {
                    meaning: "reads".into(),
                    sentence: "Il lit un livre.".into(),
                    ..CardFields::default()
                },
            )
            .unwrap();
        let queued: Vec<i64> = db.anki_queue().unwrap().iter().map(|q| q.card_id).collect();
        assert_eq!(queued, [first, second]);
        // Pushing one leaves the other waiting.
        let queue_id = db.anki_queue().unwrap()[0].queue_id;
        db.record_anki_push(first, queue_id, 1001, 7, 1).unwrap();
        let left: Vec<i64> = db.anki_queue().unwrap().iter().map(|q| q.card_id).collect();
        assert_eq!(left, [second]);
    }

    #[test]
    fn linking_a_note_cancels_its_pending_suspension() {
        let db = french_db();
        let (term, card) = word_with_card(&db, "chat");
        db.link_anki_note(card, 1001, 77).unwrap();
        db.delete_term(term).unwrap();
        assert_eq!(db.pending_anki_suspends(0).unwrap(), [1001]);
        // The word comes back without `save_term` (e.g. an import) and its
        // push relinks the same note: the card must not be suspended.
        let (_, other) = word_with_card(&db, "chien");
        db.link_anki_note(other, 1001, 77).unwrap();
        assert!(db.pending_anki_suspends(0).unwrap().is_empty());
    }

    #[test]
    fn deleting_a_term_removes_its_links_and_queue_entries() {
        let db = french_db();
        let (term, card) = word_with_card(&db, "chat");
        db.link_anki_note(card, 1001, 77).unwrap();
        db.queue_for_anki(card).unwrap();
        db.delete_term(term).unwrap();
        assert_eq!(db.anki_link(card).unwrap(), None);
        assert!(db.anki_queue().unwrap().is_empty());
    }

    #[test]
    fn queuing_noted_cards_skips_the_cards_never_pushed() {
        let db = french_db();
        let (term, pushed) = word_with_card(&db, "lit");
        let waiting = db
            .add_card(
                term,
                &CardFields {
                    meaning: "reads".into(),
                    ..CardFields::default()
                },
            )
            .unwrap();
        db.link_anki_note(pushed, 1001, 7).unwrap();
        clear_queue(&db);
        db.queue_noted_cards(term).unwrap();
        let queued: Vec<i64> = db.anki_queue().unwrap().iter().map(|q| q.card_id).collect();
        assert_eq!(queued, [pushed]);
        assert!(!queued.contains(&waiting));
    }

    #[test]
    fn waiting_words_are_listed_per_language_until_pushed() {
        let db = french_db();
        let (term, card) = word_with_card(&db, "chat");
        assert_eq!(db.waiting_for_anki("fr").unwrap(), HashSet::from([term]));
        assert!(db.waiting_for_anki("de").unwrap().is_empty());
        let queued = db.anki_queue().unwrap().remove(0);
        db.record_anki_push(card, queued.queue_id, 1001, 77, 1)
            .unwrap();
        assert!(db.waiting_for_anki("fr").unwrap().is_empty());
    }
}
