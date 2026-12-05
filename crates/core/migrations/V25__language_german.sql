-- Language rules added for German: quote pairs (» opens in German), old
-- spellings tried when a word is not in the dictionary, and separable verb
-- particles. Filled from the presets at the next start.
ALTER TABLE language ADD COLUMN quotes TEXT NOT NULL DEFAULT '';
ALTER TABLE language ADD COLUMN old_spellings TEXT NOT NULL DEFAULT '';
ALTER TABLE language ADD COLUMN separable_particles TEXT NOT NULL DEFAULT '';
