-- The form of the word a card was made from, when it is not the word itself:
-- a card of "lire" made in a sentence with "lisait". Empty for the word itself.
ALTER TABLE card ADD COLUMN form TEXT NOT NULL DEFAULT '';
ALTER TABLE forgotten_card ADD COLUMN form TEXT NOT NULL DEFAULT '';
