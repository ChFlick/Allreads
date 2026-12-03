-- Sentence audio on Anki cards: the `[sound:…]` text AnkiDroid gave for the
-- card's recording ("none" when it was sent without one on purpose; empty
-- until recorded), and the version of the note type a card's note was sent as
-- (1: "Allreads (Language)", 2: "Allreads v2 (Language)" with an Audio field).
ALTER TABLE card ADD COLUMN audio TEXT NOT NULL DEFAULT '';
ALTER TABLE anki_note ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
