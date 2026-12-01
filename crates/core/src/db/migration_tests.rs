//! Migration tests: a database built at an older schema, with the rows an
//! app from that version would have saved, is migrated and checked.

use refinery::Target;
use rusqlite::Connection;

use super::card::CardFields;
use super::{migrations, Database};

/// Rows as the schema at version 19 holds them: words with and without
/// context, notes, an Anki link, a queued word, and a forgotten word.
const SEED_AT_V19: &str = "
INSERT INTO language (code, name, word_characters, sentence_end_chars, tts_locale)
VALUES ('fr', 'French', 'a-z', '.!?', 'fr-FR');
INSERT INTO term (id, language_code, text, display_text, status, translation, notes,
                  context_sentence, context_translation, source_book, source_chapter)
VALUES
  (1, 'fr', 'homme', 'Homme', 2, 'man', '',
   'L’Homme s’arrêta.', 'The man stopped.', 'Monte', 'I'),
  (2, 'fr', 'lit', 'lit', 1, 'bed', 'a bed', '', '', '', ''),
  (3, 'fr', 'chat', 'chat', 1, 'cat', '', '', '', '', ''),
  (4, 'fr', 'chien', 'chien', 1, 'dog', '', 'Le chien court.', 'The dog runs.', 'Monte', 'II'),
  (5, 'fr', 'oiseau', 'oiseau', 3, 'bird', '', '', '', '', '');
INSERT INTO anki_link (term_id, note_id, deck_id) VALUES (3, 555, 7);
INSERT INTO anki_outbox (term_id) VALUES (4);
INSERT INTO forgotten_term
    (language_code, text, term_id, display_text, lemma, status, translation, notes, parent_id,
     context_sentence, context_translation, source_book, source_chapter, imported_from,
     card_elsewhere, note_id, deck_id, was_queued, forgotten_at)
VALUES ('fr', 'perle', 6, 'perle', NULL, 3, 'pearl', '', NULL,
        'Une perle rare.', 'A rare pearl.', 'Un', 'I', '', 0, 900, 7, 1, 1000);
";

/// A database migrated only up to version 19, with the seed rows added.
fn database_at_v19() -> Connection {
    let mut conn = Connection::open_in_memory().expect("in-memory connection opens");
    conn.pragma_update(None, "foreign_keys", true)
        .expect("foreign keys turn on");
    migrations::migrations::runner()
        .set_target(Target::Version(19))
        .run(&mut conn)
        .expect("the old schema migrates");
    conn.execute_batch(SEED_AT_V19)
        .expect("the old rows are inserted");
    conn
}

fn fields(meaning: &str, sentence: &str) -> CardFields {
    CardFields {
        meaning: meaning.into(),
        sentence: sentence.into(),
        ..CardFields::default()
    }
}

#[test]
fn every_word_with_context_or_notes_gets_its_first_card() {
    let db = Database::from_connection(database_at_v19()).expect("the migration runs");
    assert_eq!(db.schema_version().unwrap(), super::SCHEMA_VERSION);

    let term_id = |text: &str| db.find_term("fr", text).unwrap().unwrap().id;

    // The sentence, its translation and source move to the card; the meaning
    // is the word's translation at the time.
    let homme = db.cards_for_term(term_id("homme")).unwrap();
    assert_eq!(homme.len(), 1);
    assert_eq!(
        homme[0].fields,
        CardFields {
            meaning: "man".into(),
            sentence: "L’Homme s’arrêta.".into(),
            sentence_translation: "The man stopped.".into(),
            source_book: "Monte".into(),
            source_chapter: "I".into(),
            notes: String::new(),
        }
    );

    // Notes without a sentence still make a card, so they are not lost.
    let lit = db.cards_for_term(term_id("lit")).unwrap();
    assert_eq!(lit.len(), 1);
    assert_eq!(lit[0].fields.notes, "a bed");
    assert_eq!(lit[0].fields.sentence, "");

    // A word with no sentence and no notes has no card, but a word with an
    // Anki note does: its link has to live somewhere.
    assert!(db.cards_for_term(term_id("oiseau")).unwrap().is_empty());
    let chat = db.cards_for_term(term_id("chat")).unwrap();
    assert_eq!(chat.len(), 1);
    assert_eq!(chat[0].fields, fields("cat", ""));

    assert_eq!(db.terms("fr").unwrap().len(), 5, "no word was lost");
}

#[test]
fn links_and_queue_entries_are_kept_until_they_move_to_cards() {
    let db = Database::from_connection(database_at_v19()).expect("the migration runs");
    let chat = db.find_term("fr", "chat").unwrap().unwrap().id;
    assert_eq!(db.anki_link(chat).unwrap().unwrap().note_id, 555);
    let queued: Vec<i64> = db
        .anki_queue()
        .unwrap()
        .into_iter()
        .map(|q| q.term_id)
        .collect();
    let chien = db.find_term("fr", "chien").unwrap().unwrap().id;
    assert_eq!(queued, [chien]);
}

#[test]
fn a_forgotten_word_keeps_its_cards_for_undo() {
    let db = Database::from_connection(database_at_v19()).expect("the migration runs");
    let id = db.restore_forgotten_term("fr", "perle").unwrap().unwrap();
    let cards = db.cards_for_term(id).unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].fields.sentence, "Une perle rare.");
    assert_eq!(cards[0].fields.sentence_translation, "A rare pearl.");
    assert_eq!(db.anki_link(id).unwrap().unwrap().note_id, 900);
}

#[test]
fn the_context_columns_are_gone_from_the_word_table() {
    let db = Database::from_connection(database_at_v19()).expect("the migration runs");
    for column in ["context_sentence", "notes", "source_book"] {
        let count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('term') WHERE name = ?1",
                [column],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "term.{column} should be gone");
    }
}
