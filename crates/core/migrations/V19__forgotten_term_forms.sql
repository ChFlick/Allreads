-- A forgotten word keeps whether its forms follow it, and the forms the
-- vocabulary check marked with it are kept alongside it (`forgotten_with`:
-- the word's key), so Undo brings back both.
ALTER TABLE forgotten_term ADD COLUMN forms_follow INTEGER NOT NULL DEFAULT 1;
ALTER TABLE forgotten_term ADD COLUMN forgotten_with TEXT;
