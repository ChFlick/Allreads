-- An offline dictionary file, built by `dictgen` and read by the app.
-- Bump FORMAT_VERSION in mod.rs when this changes.

-- About the file: format, language pair, source, build date.
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- One headword and part of speech, e.g. "lit" (noun). `key` is the app's
-- term key for the word, so a tapped token looks it up directly. Entries that
-- only say "form of X" are not stored here; they are rows of `form`.
CREATE TABLE entry (
    id   INTEGER PRIMARY KEY,
    key  TEXT NOT NULL,
    word TEXT NOT NULL,
    pos  TEXT NOT NULL,
    ipa  TEXT NOT NULL
);

-- The entry's English meanings, in order.
CREATE TABLE sense (
    entry_id INTEGER NOT NULL REFERENCES entry (id),
    position INTEGER NOT NULL,
    gloss    TEXT NOT NULL,
    PRIMARY KEY (entry_id, position)
) WITHOUT ROWID;

-- Words in the dictionary's language with the same meaning, e.g. "lit" ->
-- "couche". Added after format 1 was published, without a format bump: the
-- table is optional, older files simply have none, and older apps ignore it.
CREATE TABLE synonym (
    entry_id INTEGER NOT NULL REFERENCES entry (id),
    position INTEGER NOT NULL,
    word     TEXT NOT NULL,
    PRIMARY KEY (entry_id, position)
) WITHOUT ROWID;

-- An inflected or alternative form and its dictionary form, e.g.
-- "lisait" -> "lire" (verb; "imperfect indicative singular third-person").
-- One row per form, lemma and part of speech; a form with several readings
-- has them in `tags`, separated by "; ".
--
-- Stored compactly: the same readings repeat across thousands of forms (a
-- German adjective form has a dozen, about 140 characters), so each distinct
-- `tags` text is kept once in `reading`, and `form_link` points to it.
-- `form` is a view with the original columns, so readers query it as
-- before, and inserting into it fills both tables. This took the German
-- dictionary from 96 MB to 33 MB. Files built before 2026-12-05 have a
-- `form` table instead, with the same columns.
CREATE TABLE reading (
    id   INTEGER PRIMARY KEY,
    tags TEXT NOT NULL UNIQUE
);

-- The primary key doubles as the lookup index by `key`.
CREATE TABLE form_link (
    key     TEXT NOT NULL,
    lemma   TEXT NOT NULL,
    pos     TEXT NOT NULL,
    reading INTEGER NOT NULL REFERENCES reading (id),
    PRIMARY KEY (key, lemma, pos)
) WITHOUT ROWID;

CREATE VIEW form AS
    SELECT form_link.key AS key, form_link.lemma AS lemma, form_link.pos AS pos,
           reading.tags AS tags
    FROM form_link JOIN reading ON reading.id = form_link.reading;

CREATE TRIGGER form_insert INSTEAD OF INSERT ON form
BEGIN
    INSERT OR IGNORE INTO reading (tags) VALUES (NEW.tags);
    INSERT INTO form_link (key, lemma, pos, reading)
        VALUES (NEW.key, NEW.lemma, NEW.pos, (SELECT id FROM reading WHERE tags = NEW.tags));
END;

-- A noun's gender ("m", "f", "n", or several joined by spaces) and plural,
-- for showing "das Haus, die Häuser" on cards. Optional like `synonym`:
-- files built before 2026-12-05 have none.
CREATE TABLE noun (
    entry_id INTEGER PRIMARY KEY REFERENCES entry (id),
    gender   TEXT NOT NULL,
    plural   TEXT NOT NULL
);
