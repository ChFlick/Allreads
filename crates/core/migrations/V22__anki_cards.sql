-- AnkiDroid links and the push queue move from words to cards: each sentence
-- card is its own AnkiDroid note. The migration before this one gave every
-- word with a link or a queue entry a first card, so each one moves to that
-- card. The old word-level columns stay; no code reads them any more.
CREATE TABLE anki_note (
    card_id        INTEGER PRIMARY KEY REFERENCES card (id) ON DELETE CASCADE,
    note_id        INTEGER NOT NULL,
    deck_id        INTEGER NOT NULL,
    last_pushed_at TEXT NOT NULL DEFAULT (datetime('now'))
);
INSERT INTO anki_note (card_id, note_id, deck_id, last_pushed_at)
SELECT (SELECT MIN(c.id) FROM card c WHERE c.term_id = l.term_id),
       l.note_id, l.deck_id, l.last_pushed_at
FROM anki_link l;
DROP TABLE anki_link;

-- The queue keeps its order: each entry keeps its id.
ALTER TABLE anki_outbox RENAME TO anki_outbox_word;
CREATE TABLE anki_outbox (
    id        INTEGER PRIMARY KEY,
    card_id   INTEGER NOT NULL UNIQUE REFERENCES card (id) ON DELETE CASCADE,
    attempts  INTEGER NOT NULL DEFAULT 0,
    queued_at TEXT NOT NULL DEFAULT (datetime('now'))
);
INSERT INTO anki_outbox (id, card_id, attempts, queued_at)
SELECT o.id, (SELECT MIN(c.id) FROM card c WHERE c.term_id = o.term_id),
       o.attempts, o.queued_at
FROM anki_outbox_word o;
DROP TABLE anki_outbox_word;

-- Forgotten words keep their links and queue state per card, for Undo. A
-- forgotten word that had a link or queue entry but no card gets an empty one.
ALTER TABLE forgotten_card ADD COLUMN note_id INTEGER;
ALTER TABLE forgotten_card ADD COLUMN deck_id INTEGER;
ALTER TABLE forgotten_card ADD COLUMN was_queued INTEGER NOT NULL DEFAULT 0;
INSERT INTO forgotten_card (language_code, text, note_id, deck_id, was_queued)
SELECT f.language_code, f.text, f.note_id, f.deck_id, f.was_queued
FROM forgotten_term f
WHERE (f.note_id IS NOT NULL OR f.was_queued = 1)
  AND NOT EXISTS (
      SELECT 1 FROM forgotten_card c
      WHERE c.language_code = f.language_code AND c.text = f.text);
UPDATE forgotten_card SET
    note_id = (SELECT f.note_id FROM forgotten_term f
               WHERE f.language_code = forgotten_card.language_code AND f.text = forgotten_card.text),
    deck_id = (SELECT f.deck_id FROM forgotten_term f
               WHERE f.language_code = forgotten_card.language_code AND f.text = forgotten_card.text),
    was_queued = (SELECT f.was_queued FROM forgotten_term f
                  WHERE f.language_code = forgotten_card.language_code AND f.text = forgotten_card.text)
WHERE id IN (SELECT MIN(id) FROM forgotten_card GROUP BY language_code, text);
