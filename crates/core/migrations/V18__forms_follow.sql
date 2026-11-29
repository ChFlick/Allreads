-- Whether a saved word's forms take its level in the reader ("lisait" known
-- through "lire"). On for words saved in the app; an import chooses.
ALTER TABLE term ADD COLUMN forms_follow INTEGER NOT NULL DEFAULT 1;
