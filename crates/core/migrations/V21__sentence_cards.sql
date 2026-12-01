-- Sentence cards. A word can have several cards, one per sentence it was met
-- in, each with its own meaning. The sentence, its translation, the source and
-- the notes move from the word to its first card. The word keeps its status
-- and its own meaning (`term.translation`).
CREATE TABLE card (
    id                   INTEGER PRIMARY KEY,
    term_id              INTEGER NOT NULL REFERENCES term (id) ON DELETE CASCADE,
    meaning              TEXT NOT NULL DEFAULT '',
    sentence             TEXT NOT NULL DEFAULT '',
    sentence_translation TEXT NOT NULL DEFAULT '',
    source_book          TEXT NOT NULL DEFAULT '',
    source_chapter       TEXT NOT NULL DEFAULT '',
    notes                TEXT NOT NULL DEFAULT ''
);
CREATE INDEX card_term ON card (term_id);

-- The first card of every word that has a sentence or notes. A word with an
-- AnkiDroid note or a queue entry gets one too, even without a sentence, so
-- that the next migration can move its link and queue entry to that card.
INSERT INTO card (term_id, meaning, sentence, sentence_translation, source_book, source_chapter, notes)
SELECT id, translation, context_sentence, context_translation, source_book, source_chapter, notes
FROM term
WHERE context_sentence <> '' OR notes <> ''
   OR id IN (SELECT term_id FROM anki_link)
   OR id IN (SELECT term_id FROM anki_outbox)
ORDER BY id;

-- The cards of forgotten words, so Undo brings them back. The words' links
-- are moved to these cards by the next migration.
CREATE TABLE forgotten_card (
    id                   INTEGER PRIMARY KEY,
    language_code        TEXT NOT NULL,
    text                 TEXT NOT NULL,
    meaning              TEXT NOT NULL DEFAULT '',
    sentence             TEXT NOT NULL DEFAULT '',
    sentence_translation TEXT NOT NULL DEFAULT '',
    source_book          TEXT NOT NULL DEFAULT '',
    source_chapter       TEXT NOT NULL DEFAULT '',
    notes                TEXT NOT NULL DEFAULT ''
);
CREATE INDEX forgotten_card_word ON forgotten_card (language_code, text);

INSERT INTO forgotten_card (language_code, text, meaning, sentence, sentence_translation, source_book, source_chapter, notes)
SELECT language_code, text, translation, context_sentence, context_translation, source_book, source_chapter, notes
FROM forgotten_term
WHERE context_sentence <> '' OR notes <> ''
ORDER BY forgotten_at, term_id;

-- The context now lives on the cards.
ALTER TABLE term DROP COLUMN context_sentence;
ALTER TABLE term DROP COLUMN context_translation;
ALTER TABLE term DROP COLUMN source_book;
ALTER TABLE term DROP COLUMN source_chapter;
ALTER TABLE term DROP COLUMN notes;
ALTER TABLE forgotten_term DROP COLUMN context_sentence;
ALTER TABLE forgotten_term DROP COLUMN context_translation;
ALTER TABLE forgotten_term DROP COLUMN source_book;
ALTER TABLE forgotten_term DROP COLUMN source_chapter;
ALTER TABLE forgotten_term DROP COLUMN notes;
