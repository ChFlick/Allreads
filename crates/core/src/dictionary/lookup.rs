//! Looking words up in an installed dictionary.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::{DictionaryError, FORMAT_VERSION};

/// An installed dictionary, opened read-only.
pub struct Dictionary {
    conn: Connection,
    /// Files built before synonyms were added have no `synonym` table.
    has_synonyms: bool,
    /// Files built before 2026-12-05 have no `noun` table (genders, plurals).
    has_nouns: bool,
    /// Whether the file has word frequencies (the `frequency` table), read
    /// once at opening: counting a book asks for every word.
    has_frequency_table: bool,
    /// Each ranked dictionary form's rank, read on first use (about 40,000
    /// entries): counting a book looks ranks up for every word, and the
    /// table has no index on the word in files built before 2026-12.
    ranks: std::cell::OnceCell<std::collections::HashMap<String, usize>>,
}

/// A headword: "lit" (noun), /li/, "bed; layer".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryEntry {
    pub word: String,
    pub pos: String,
    pub ipa: String,
    pub senses: Vec<String>,
    /// Words in the dictionary's own language with the same meaning.
    pub synonyms: Vec<String>,
    /// A noun's gender ("m", "f", "n", or several joined by spaces), empty if unknown.
    pub gender: String,
    /// A noun's plural, e.g. "Häuser"; empty if unknown.
    pub plural: String,
}

/// The word is a form of `lemma`, e.g. "lisait" of "lire" (imperfect ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormOf {
    pub lemma: String,
    pub pos: String,
    /// Readings separated by "; ", e.g. "imperfect indicative singular third-person".
    pub tags: String,
    /// The dictionary form's first meaning ("to read"), so the drawer shows
    /// what the form means without another tap.
    pub meaning: Option<String>,
}

/// A dictionary phrase found around a tapped word, e.g. "pierre précieuse".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhraseHit {
    /// Its first and last word, as indexes into the words passed in.
    pub first: usize,
    pub last: usize,
    /// The phrase as the dictionary writes it, and its term key.
    pub word: String,
    pub key: String,
    /// Its first meaning.
    pub gloss: String,
}

/// What counting a book needs to know about a word: its parts of speech and
/// the dictionary forms it is a form of. Cheaper than [`Dictionary::lookup`],
/// which also reads meanings and synonyms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WordKinds {
    /// Parts of speech of the word's own entries, e.g. `["noun"]` or `["name"]`.
    pub parts_of_speech: Vec<String>,
    /// Distinct dictionary forms it is a form of, e.g. `["lire"]`.
    pub lemmas: Vec<String>,
    /// The one it most likely belongs to, if any (see [`pick_dictionary_form`]).
    pub dictionary_form: Option<String>,
    /// Some entry or dictionary form is written with a capital ("Haus",
    /// "Essen"); for German, a word with none ("gehen") is lower-cased.
    pub capitalised: bool,
}

impl WordKinds {
    /// A common word: a form of another word, or an entry that is not a name.
    /// "pierre" (stone) is common; "Paris", known only as a name, is not.
    #[must_use]
    pub fn is_common(&self) -> bool {
        !self.lemmas.is_empty() || self.parts_of_speech.iter().any(|pos| pos != "name")
    }

    /// Known to the dictionary only as a name.
    #[must_use]
    pub fn is_name_only(&self) -> bool {
        !self.is_common() && !self.parts_of_speech.is_empty()
    }
}

/// Everything the dictionary knows about one term key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lookup {
    pub entries: Vec<DictionaryEntry>,
    pub forms: Vec<FormOf>,
    /// The dictionary form it most likely belongs to (see [`pick_dictionary_form`]).
    pub dictionary_form: Option<String>,
}

impl Lookup {
    /// Nothing found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.forms.is_empty()
    }

    /// The parts of speech and dictionary forms in this lookup, as [`Dictionary::word_kinds`] gives them.
    #[must_use]
    pub fn kinds(&self) -> WordKinds {
        let mut lemmas: Vec<String> = self.forms.iter().map(|f| f.lemma.clone()).collect();
        lemmas.sort();
        lemmas.dedup();
        let capitalised = self
            .entries
            .iter()
            .map(|e| e.word.as_str())
            .chain(lemmas.iter().map(String::as_str))
            .any(starts_upper);
        WordKinds {
            parts_of_speech: self.entries.iter().map(|e| e.pos.clone()).collect(),
            lemmas,
            dictionary_form: self.dictionary_form.clone(),
            capitalised,
        }
    }

    /// The dictionary form to suggest for the Lemma field, if any.
    #[must_use]
    pub fn suggested_lemma(&self) -> Option<&str> {
        self.dictionary_form.as_deref()
    }
}

/// What the dictionary says about a word's dictionary form, for checking a
/// saved one (see [`Dictionary::form_verdict`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormVerdict {
    /// The likeliest dictionary form ([`pick_dictionary_form`]), if any.
    pub pick: Option<String>,
    /// Dictionary forms that make sense for the word: no affixes or phrases,
    /// and with word frequencies only ones more common than the word itself
    /// ("lire" for "lit", "suivre" for "suis"; not "ils" for "il", nor the
    /// unranked Old French "estre").
    pub plausible: Vec<String>,
    /// The word has meanings of its own ("lit", bed; "il", he).
    pub has_entries: bool,
}

/// How much more common a dictionary form must be than a word with meanings
/// of its own before the word counts as its form: "est" (east, rank 1,057)
/// and "fait" (fact, 217) are forms of "être" (1) and "faire" (20); "lit"
/// (bed, 337) beside "lire" (289) and "nous" (38) beside "je" (5) stay
/// themselves.
const OWN_WORD_MARGIN: usize = 10;

/// The dictionary form a word most likely belongs to, among the `lemmas`
/// the dictionary links it to. Affixes ("-eau") and phrases are left out.
/// With word frequencies (`rank`, 0 = most common) the most common one wins
/// ("suis": "être", not "suivre"; "est": "être", not Old French "estre"),
/// unless the word itself is more common ("il" is no form of "ils"), or it
/// has meanings of its own and the dictionary form is not far more common.
/// Without frequencies, only a word without meanings of its own that is a
/// form of exactly one word gets one. A past participle used as an
/// adjective ("perdu", lost) is still its verb's form: for a dictionary form
/// in `participle_of` the verb only has to be more common than the word.
#[must_use]
pub fn pick_dictionary_form(
    key: &str,
    has_own_entries: bool,
    lemmas: &[String],
    participle_of: &[String],
    rank: &dyn Fn(&str) -> Option<usize>,
) -> Option<String> {
    let candidates: Vec<&String> = lemmas
        .iter()
        .filter(|l| {
            !l.is_empty()
                && l.as_str() != key
                && !l.starts_with('-')
                && !l.ends_with('-')
                && !l.contains(' ')
        })
        .collect();
    let ranked = candidates
        .iter()
        .filter_map(|l| rank(l).map(|r| (r, *l)))
        .min();
    match ranked {
        Some((best, lemma)) => {
            let own = rank(key);
            let participle = participle_of.contains(lemma);
            let beats_own = match own {
                Some(own) if has_own_entries && !participle => {
                    best.saturating_mul(OWN_WORD_MARGIN) < own
                }
                Some(own) => best < own,
                None => true,
            };
            beats_own.then(|| lemma.clone())
        }
        // No frequencies for any candidate: only the unambiguous case.
        None => match candidates.as_slice() {
            [lemma] if !has_own_entries || participle_of.contains(lemma) => Some((*lemma).clone()),
            _ => None,
        },
    }
}

impl Dictionary {
    /// Opens an installed file read-only and checks its format.
    ///
    /// # Errors
    /// Returns `Invalid` for a file of another format, and `Sqlite` if it
    /// cannot be opened.
    pub fn open(path: &Path) -> Result<Self, DictionaryError> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let has_synonyms = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'synonym'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count > 0)?;
        let has_frequency_table = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'frequency'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count > 0)?;
        let has_nouns = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'noun'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count > 0)?;
        let dictionary = Dictionary {
            conn,
            has_synonyms,
            has_nouns,
            has_frequency_table,
            ranks: std::cell::OnceCell::new(),
        };
        let format = dictionary.meta("format")?;
        if format.as_deref() != Some(FORMAT_VERSION.to_string().as_str()) {
            return Err(DictionaryError::Invalid(format!(
                "format {} (expected {FORMAT_VERSION})",
                format.unwrap_or_else(|| "missing".into())
            )));
        }
        Ok(dictionary)
    }

    /// A value from the file's `meta` table, e.g. `pair` or `built`.
    ///
    /// # Errors
    /// Returns `Invalid` if the file has no `meta` table.
    pub fn meta(&self, key: &str) -> Result<Option<String>, DictionaryError> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| DictionaryError::Invalid(e.to_string()))
    }

    /// Reads every page of the file (SQLite's `quick_check`), to catch a
    /// damaged or truncated file before it is used.
    ///
    /// # Errors
    /// Returns `Invalid` if the check finds a problem.
    pub fn check(&self) -> Result<(), DictionaryError> {
        let result: String = self
            .conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(|e| DictionaryError::Invalid(e.to_string()))?;
        if result == "ok" {
            Ok(())
        } else {
            Err(DictionaryError::Invalid(result))
        }
    }

    /// The dictionary's phrases among the words around word `index` (term
    /// keys of a sentence's words, in order), longest first.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn phrases_around(
        &self,
        keys: &[&str],
        index: usize,
    ) -> Result<Vec<PhraseHit>, DictionaryError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT e.word, (SELECT gloss FROM sense WHERE entry_id = e.id ORDER BY position LIMIT 1)
             FROM entry e WHERE e.key = ?1 ORDER BY e.id LIMIT 1",
        )?;
        let mut hits = Vec::new();
        for (first, last, key) in crate::text::phrases::runs_around(keys, index) {
            let found: Option<(String, Option<String>)> = statement
                .query_row([&key], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()?;
            if let Some((word, gloss)) = found {
                hits.push(PhraseHit {
                    first,
                    last,
                    word,
                    key,
                    gloss: gloss.unwrap_or_default(),
                });
            }
        }
        Ok(hits)
    }

    /// The parts of speech and dictionary forms of a term key, in two small queries.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn word_kinds(&self, key: &str) -> Result<WordKinds, DictionaryError> {
        let mut entries = self
            .conn
            .prepare_cached("SELECT pos, word FROM entry WHERE key = ?1 ORDER BY id")?;
        let rows: Vec<(String, String)> = entries
            .query_map([key], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut capitalised = rows.iter().any(|(_, word)| starts_upper(word));
        let parts_of_speech: Vec<String> = rows.into_iter().map(|(pos, _)| pos).collect();
        let mut forms = self
            .conn
            .prepare_cached("SELECT DISTINCT lemma FROM form WHERE key = ?1 ORDER BY lemma")?;
        let lemmas = forms
            .query_map([key], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let lemmas: Vec<String> = lemmas;
        capitalised |= lemmas.iter().any(|l| starts_upper(l));
        let dictionary_form = self.dictionary_form(key, !parts_of_speech.is_empty(), &lemmas)?;
        Ok(WordKinds {
            parts_of_speech,
            lemmas,
            dictionary_form,
            capitalised,
        })
    }

    /// The dictionary form `key` most likely belongs to, by
    /// [`pick_dictionary_form`] with this file's word frequencies. A chain
    /// is followed to its end, up to three steps: "faite" is a form of
    /// "fait", itself a form of "faire", so "faite" belongs to "faire".
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn dictionary_form(
        &self,
        key: &str,
        has_own_entries: bool,
        lemmas: &[String],
    ) -> Result<Option<String>, DictionaryError> {
        let Some(mut form) = self.pick_once(key, has_own_entries, lemmas)? else {
            return Ok(None);
        };
        let mut seen = vec![key.to_string(), form.clone()];
        for _ in 0..3 {
            let (has_entries, next_lemmas) = self.entries_and_lemmas(&form)?;
            match self.pick_once(&form, has_entries, &next_lemmas)? {
                Some(next) if !seen.contains(&next) => {
                    seen.push(next.clone());
                    form = next;
                }
                _ => break,
            }
        }
        Ok(Some(form))
    }

    /// One step of [`Dictionary::dictionary_form`].
    fn pick_once(
        &self,
        key: &str,
        has_own_entries: bool,
        lemmas: &[String],
    ) -> Result<Option<String>, DictionaryError> {
        if lemmas.is_empty() {
            return Ok(None);
        }
        let mut ranks = std::collections::HashMap::new();
        for word in lemmas.iter().map(String::as_str).chain([key]) {
            if let Some(rank) = self.rank_of(word)? {
                ranks.insert(word.to_string(), rank);
            }
        }
        let participle_of: Vec<String> = self
            .conn
            .prepare_cached(
                "SELECT DISTINCT lemma FROM form WHERE key = ?1 AND tags LIKE '%participle%'",
            )?
            .query_map([key], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(pick_dictionary_form(
            key,
            has_own_entries,
            lemmas,
            &participle_of,
            &|word| ranks.get(word).copied(),
        ))
    }

    /// Whether `key` has entries of its own, and the dictionary forms it is a form of.
    fn entries_and_lemmas(&self, key: &str) -> Result<(bool, Vec<String>), DictionaryError> {
        let entries: i64 = self
            .conn
            .prepare_cached("SELECT COUNT(*) FROM entry WHERE key = ?1")?
            .query_row([key], |row| row.get(0))?;
        let lemmas = self
            .conn
            .prepare_cached("SELECT DISTINCT lemma FROM form WHERE key = ?1 ORDER BY lemma")?
            .query_map([key], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok((entries > 0, lemmas))
    }

    /// What the dictionary says about `key`'s dictionary form, or `None` when
    /// it does not know the word at all.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn form_verdict(&self, key: &str) -> Result<Option<FormVerdict>, DictionaryError> {
        let kinds = self.word_kinds(key)?;
        if kinds.parts_of_speech.is_empty() && kinds.lemmas.is_empty() {
            return Ok(None);
        }
        let frequencies = self.has_frequencies()?;
        let rank = |word: &str| self.rank_of(word);
        let own = rank(key)?;
        let mut plausible = Vec::new();
        for lemma in &kinds.lemmas {
            if lemma.is_empty()
                || lemma == key
                || lemma.starts_with('-')
                || lemma.ends_with('-')
                || lemma.contains(' ')
            {
                continue;
            }
            let fits = if frequencies {
                match (rank(lemma)?, own) {
                    (Some(r), Some(own)) => r < own,
                    (Some(_), None) => true,
                    (None, _) => false,
                }
            } else {
                true
            };
            if fits {
                plausible.push(lemma.clone());
            }
        }
        Ok(Some(FormVerdict {
            pick: kinds.dictionary_form,
            plausible,
            has_entries: !kinds.parts_of_speech.is_empty(),
        }))
    }

    /// A dictionary form's frequency rank (0 = most common), if it has one.
    ///
    /// # Errors
    /// Returns `Sqlite` if the ranks cannot be read.
    pub fn rank_of(&self, word: &str) -> Result<Option<usize>, DictionaryError> {
        if self.ranks.get().is_none() {
            let ranks = self
                .ranked_words()?
                .into_iter()
                .enumerate()
                .map(|(rank, key)| (key, rank))
                .collect();
            // Only this thread uses the dictionary: set it unless already set.
            let _ = self.ranks.set(ranks);
        }
        Ok(self.ranks.get().and_then(|ranks| ranks.get(word).copied()))
    }

    /// The frequency source's name, if the file has word frequencies.
    ///
    /// # Errors
    /// Returns `Sqlite` if the query fails.
    pub fn frequency_source(&self) -> Result<Option<String>, DictionaryError> {
        if !self.has_frequencies()? {
            return Ok(None);
        }
        self.meta("frequency_source")
    }

    /// Dictionary forms by how common they are, most common first; empty for
    /// a file without word frequencies.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn ranked_words(&self) -> Result<Vec<String>, DictionaryError> {
        if !self.has_frequencies()? {
            return Ok(Vec::new());
        }
        let mut statement = self
            .conn
            .prepare("SELECT key FROM frequency ORDER BY rank")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The word forms counted under each ranked dictionary form, by rank
    /// (as in [`Dictionary::ranked_words`]), the dictionary form included.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn ranked_forms(&self) -> Result<Vec<Vec<String>>, DictionaryError> {
        if !self.has_frequencies()? {
            return Ok(Vec::new());
        }
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM frequency", [], |row| row.get(0))?;
        let mut forms = vec![Vec::new(); usize::try_from(count).unwrap_or(0)];
        let mut statement = self
            .conn
            .prepare("SELECT rank, key FROM frequency_form ORDER BY rank, key")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let rank: i64 = row.get(0)?;
            if let Some(slot) = usize::try_from(rank)
                .ok()
                .and_then(|rank| forms.get_mut(rank))
            {
                slot.push(row.get(1)?);
            }
        }
        Ok(forms)
    }

    fn has_frequencies(&self) -> Result<bool, DictionaryError> {
        Ok(self.has_frequency_table)
    }

    /// The first meaning of `lemma`, from its entry with the part of speech
    /// `pos` if it has one, without the notes in brackets ("to read").
    fn first_meaning(&self, lemma: &str, pos: &str) -> Result<Option<String>, DictionaryError> {
        let gloss: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT s.gloss FROM entry e JOIN sense s ON s.entry_id = e.id
                 WHERE e.key = ?1 ORDER BY e.pos = ?2 DESC, e.id, s.position LIMIT 1",
            )?
            .query_row(rusqlite::params![lemma.to_lowercase(), pos], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(gloss
            .map(|gloss| without_brackets(&gloss))
            .filter(|g| !g.is_empty()))
    }

    /// [`Dictionary::lookup`], and when it finds nothing, the first of
    /// `modern` (see `LanguageRules::modern_spellings`) that it knows, as a
    /// form tagged "old spelling": "daß" reads as an old spelling of "dass".
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn lookup_or_modern(
        &self,
        key: &str,
        modern: &[String],
    ) -> Result<Lookup, DictionaryError> {
        let lookup = self.lookup(key)?;
        if !lookup.is_empty() {
            return Ok(lookup);
        }
        for candidate in modern {
            let found = self.lookup(candidate)?;
            // A common word before a name with the same spelling ("Tal", not "Thal").
            let entry = found
                .entries
                .iter()
                .find(|e| e.pos != "name")
                .or_else(|| found.entries.first());
            let Some(word) = entry
                .map(|e| e.word.clone())
                .or_else(|| found.dictionary_form.clone())
            else {
                continue;
            };
            let pos = entry.map(|e| e.pos.clone()).unwrap_or_default();
            let meaning = entry
                .and_then(|e| e.senses.first())
                .map(|g| without_brackets(g));
            return Ok(Lookup {
                entries: Vec::new(),
                forms: vec![FormOf {
                    lemma: word.clone(),
                    pos,
                    tags: "old spelling".into(),
                    meaning,
                }],
                dictionary_form: Some(word),
            });
        }
        Ok(lookup)
    }

    /// A noun's gender and plural, by the word as written ("Haus", not
    /// "haus"), or `None` when the dictionary has no noun entry for it or no
    /// gender data.
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn noun(&self, word: &str, key: &str) -> Result<Option<(String, String)>, DictionaryError> {
        if !self.has_nouns {
            return Ok(None);
        }
        let mut statement = self.conn.prepare_cached(
            "SELECT noun.gender, noun.plural, entry.word FROM entry JOIN noun ON noun.entry_id = entry.id
             WHERE entry.key = ?1 AND entry.pos = 'noun' ORDER BY entry.id",
        )?;
        let rows: Vec<(String, String, String)> = statement
            .query_map([key], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        // The entry spelt like the word first ("Essen" before "essen"), else any.
        let best = rows
            .iter()
            .find(|(_, _, w)| w == word)
            .or_else(|| rows.first())
            .map(|(gender, plural, _)| (gender.clone(), plural.clone()));
        Ok(best)
    }

    /// Entries and form links for a term key (as the reader's tokens carry).
    ///
    /// # Errors
    /// Returns `Sqlite` if a query fails.
    pub fn lookup(&self, key: &str) -> Result<Lookup, DictionaryError> {
        let mut entries: Vec<(i64, DictionaryEntry)> = Vec::new();
        {
            let mut statement = self.conn.prepare_cached(
                "SELECT id, word, pos, ipa FROM entry WHERE key = ?1 ORDER BY id",
            )?;
            let rows = statement.query_map([key], |row| {
                Ok((
                    row.get(0)?,
                    DictionaryEntry {
                        word: row.get(1)?,
                        pos: row.get(2)?,
                        ipa: row.get(3)?,
                        senses: Vec::new(),
                        synonyms: Vec::new(),
                        gender: String::new(),
                        plural: String::new(),
                    },
                ))
            })?;
            for row in rows {
                entries.push(row?);
            }
        }
        let mut senses = self
            .conn
            .prepare_cached("SELECT gloss FROM sense WHERE entry_id = ?1 ORDER BY position")?;
        for (id, entry) in &mut entries {
            entry.senses = senses
                .query_map([*id], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
        }
        if self.has_synonyms {
            let mut synonyms = self
                .conn
                .prepare_cached("SELECT word FROM synonym WHERE entry_id = ?1 ORDER BY position")?;
            for (id, entry) in &mut entries {
                entry.synonyms = synonyms
                    .query_map([*id], |row| row.get(0))?
                    .collect::<Result<_, _>>()?;
            }
        }
        if self.has_nouns {
            let mut nouns = self
                .conn
                .prepare_cached("SELECT gender, plural FROM noun WHERE entry_id = ?1")?;
            for (id, entry) in &mut entries {
                if let Some((gender, plural)) = nouns
                    .query_row([*id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .optional()?
                {
                    entry.gender = gender;
                    entry.plural = plural;
                }
            }
        }
        let mut forms = self.conn.prepare_cached(
            "SELECT lemma, pos, tags FROM form WHERE key = ?1 ORDER BY lemma, pos",
        )?;
        let forms = forms
            .query_map([key], |row| {
                Ok(FormOf {
                    lemma: row.get(0)?,
                    pos: row.get(1)?,
                    tags: row.get(2)?,
                    meaning: None,
                })
            })?
            .collect::<Result<Vec<FormOf>, _>>()?;
        let entries: Vec<DictionaryEntry> = entries.into_iter().map(|(_, entry)| entry).collect();
        // Affixes ("-eau" for "elles") say nothing useful about a word in a book.
        let mut forms: Vec<FormOf> = forms
            .into_iter()
            .filter(|f| !f.lemma.starts_with('-') && !f.lemma.ends_with('-'))
            .collect();
        for form in &mut forms {
            form.meaning = self.first_meaning(&form.lemma, &form.pos)?;
        }
        let mut lemmas: Vec<String> = forms.iter().map(|f| f.lemma.clone()).collect();
        lemmas.dedup();
        let dictionary_form = self.dictionary_form(key, !entries.is_empty(), &lemmas)?;
        // The likely dictionary form first ("est": être before estre).
        forms.sort_by_key(|f| Some(&f.lemma) != dictionary_form.as_ref());
        Ok(Lookup {
            entries,
            forms,
            dictionary_form,
        })
    }
}

/// True if `word` starts with a capital letter.
fn starts_upper(word: &str) -> bool {
    word.chars().next().is_some_and(char::is_uppercase)
}

/// `text` without its bracketed notes: "furrow (small trench)" → "furrow".
fn without_brackets(text: &str) -> String {
    let mut kept = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn bracketed_notes_are_left_out_of_a_meaning() {
        assert_eq!(
            super::without_brackets("furrow, channel (small trench (for seeds))"),
            "furrow, channel"
        );
    }

    use super::*;
    use crate::dictionary::test_support::write_tiny;

    fn tiny() -> (tempfile::TempDir, Dictionary) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fr-en.sqlite");
        write_tiny(&path, "fr-en", FORMAT_VERSION);
        let dictionary = Dictionary::open(&path).unwrap();
        (dir, dictionary)
    }

    #[test]
    fn a_word_that_is_also_a_form_gives_both() {
        let (_dir, dictionary) = tiny();
        let lit = dictionary.lookup("lit").unwrap();
        assert_eq!(lit.entries.len(), 1);
        assert_eq!(lit.entries[0].senses, ["bed", "layer"]);
        assert_eq!(lit.entries[0].ipa, "/li/");
        assert_eq!(lit.entries[0].synonyms, ["couche", "couchette"]);
        // A word with meanings of its own ("bed") is not prefilled as a form
        // of "lire" without word frequencies to say which is likelier.
        assert_eq!(lit.forms[0].lemma, "lire");
        assert_eq!(lit.suggested_lemma(), None);
        assert_eq!(
            dictionary.lookup("lisait").unwrap().suggested_lemma(),
            Some("lire")
        );
    }

    #[test]
    fn each_reading_is_stored_once() {
        let (dir, _) = tiny();
        let path = dir.path().join("fr-en.sqlite");
        let conn = rusqlite::Connection::open(&path).unwrap();
        // "lis" has the same reading as "lit", so it adds a link but no reading.
        conn.execute_batch(
            "INSERT INTO form (key, lemma, pos, tags) VALUES
                 ('lis', 'lire', 'verb', 'indicative present singular third-person');",
        )
        .unwrap();
        let readings: i64 = conn
            .query_row("SELECT count(*) FROM reading", [], |row| row.get(0))
            .unwrap();
        let links: i64 = conn
            .query_row("SELECT count(*) FROM form_link", [], |row| row.get(0))
            .unwrap();
        assert_eq!((readings, links), (2, 3));
        drop(conn);
        let dictionary = Dictionary::open(&path).unwrap();
        assert_eq!(
            dictionary.lookup("lis").unwrap().forms[0].tags,
            "indicative present singular third-person"
        );
    }

    #[test]
    fn a_file_with_a_plain_form_table_still_reads() {
        // Files built before 2026-12-05 have `form` as a table, not a view.
        let (dir, _) = tiny();
        let path = dir.path().join("fr-en.sqlite");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE old_form (key TEXT NOT NULL, lemma TEXT NOT NULL, pos TEXT NOT NULL,
                 tags TEXT NOT NULL, PRIMARY KEY (key, lemma, pos)) WITHOUT ROWID;
             INSERT INTO old_form SELECT key, lemma, pos, tags FROM form;
             DROP VIEW form; DROP TABLE form_link; DROP TABLE reading;
             ALTER TABLE old_form RENAME TO form;",
        )
        .unwrap();
        drop(conn);
        let dictionary = Dictionary::open(&path).unwrap();
        let lisait = dictionary.lookup("lisait").unwrap();
        assert_eq!(lisait.forms[0].lemma, "lire");
        assert_eq!(lisait.suggested_lemma(), Some("lire"));
    }

    #[test]
    fn a_chain_of_forms_ends_at_the_verb() {
        let (dir, _) = tiny();
        let path = dir.path().join("fr-en.sqlite");
        // "perdue" is a form of "perdu", the past participle of "perdre".
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (90, 'perdu', 'perdu', 'adj', '');
             INSERT INTO form (key, lemma, pos, tags) VALUES
                 ('perdue', 'perdu', 'adj', 'feminine singular'),
                 ('perdu', 'perdre', 'verb', 'participle past');",
        )
        .unwrap();
        drop(conn);
        let dictionary = Dictionary::open(&path).unwrap();
        assert_eq!(
            dictionary
                .word_kinds("perdue")
                .unwrap()
                .dictionary_form
                .as_deref(),
            Some("perdre")
        );
        assert_eq!(
            dictionary.lookup("perdue").unwrap().suggested_lemma(),
            Some("perdre")
        );
    }

    #[test]
    fn the_likeliest_dictionary_form_is_picked() {
        let lemmas =
            |words: &[&str]| -> Vec<String> { words.iter().map(|w| (*w).to_string()).collect() };
        // Ranks as in the French data.
        let rank = |word: &str| match word {
            "être" => Some(1),
            "la" => Some(3),
            "le" => Some(4),
            "il" => Some(9),
            "elles" => Some(12),
            "elle" => Some(28),
            "ils" => Some(52),
            "suivre" => Some(80),
            "lire" => Some(289),
            "lit" => Some(337),
            "est" => Some(1057),
            "je" => Some(5),
            "nous" => Some(38),
            "faire" => Some(20),
            "fait" => Some(217),
            _ => None,
        };
        let pick = |key: &str, own: bool, words: &[&str]| {
            pick_dictionary_form(key, own, &lemmas(words), &[], &rank)
        };
        assert_eq!(
            pick("est", true, &["estre", "être"]).as_deref(),
            Some("être")
        );
        assert_eq!(
            pick("suis", false, &["estre", "suivre", "être"]).as_deref(),
            Some("être")
        );
        assert_eq!(
            pick("les", false, &["elles", "ils", "la", "le", "lea"]).as_deref(),
            Some("la")
        );
        assert_eq!(pick("elles", false, &["-eau", "-el", "elle"]), None);
        assert_eq!(pick("il", false, &["ils"]), None);
        assert_eq!(pick("lit", true, &["lire"]), None);
        // A participle used as an adjective is still the verb's: "perdu" (lost,
        // rank 1,465) goes to "perdre" (205), though not 10 times more common.
        let ranks = |word: &str| match word {
            "perdre" => Some(205),
            "perdu" => Some(1465),
            _ => None,
        };
        let participle = vec!["perdre".to_string()];
        assert_eq!(
            pick_dictionary_form("perdu", true, &lemmas(&["perdre"]), &participle, &ranks)
                .as_deref(),
            Some("perdre")
        );
        assert_eq!(
            pick_dictionary_form("perdu", true, &lemmas(&["perdre"]), &[], &ranks),
            None
        );
        assert_eq!(pick("nous", true, &["je"]), None);
        assert_eq!(
            pick("fait", true, &["faire", "s'en faire"]).as_deref(),
            Some("faire")
        );
        assert_eq!(pick("lisait", false, &["lire"]).as_deref(), Some("lire"));
        // Unranked: only the one plain case.
        assert_eq!(pick("xyz", false, &["-x", "abc"]).as_deref(), Some("abc"));
        assert_eq!(pick("xyz", false, &["abc", "abd"]), None);
    }

    #[test]
    fn word_kinds_give_parts_of_speech_and_lemmas() {
        let (_dir, dictionary) = tiny();
        let lit = dictionary.word_kinds("lit").unwrap();
        assert_eq!(lit.parts_of_speech, ["noun"]);
        assert_eq!(lit.lemmas, ["lire"]);
        assert_eq!(dictionary.word_kinds("xyz").unwrap(), WordKinds::default());
    }

    #[test]
    fn a_pure_form_points_to_its_lemma() {
        let (_dir, dictionary) = tiny();
        let lisait = dictionary.lookup("lisait").unwrap();
        assert!(lisait.entries.is_empty());
        assert_eq!(
            lisait.forms,
            [FormOf {
                lemma: "lire".into(),
                pos: "verb".into(),
                tags: "imperfect indicative singular third-person".into(),
                meaning: Some("to read".into()),
            }]
        );
    }

    #[test]
    fn phrases_around_a_word_are_found() {
        let (_dir, dictionary) = tiny();
        let hits = dictionary
            .phrases_around(&["une", "pierre", "précieuse", "brille"], 1)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].first, hits[0].last), (1, 2));
        assert_eq!(hits[0].word, "pierre précieuse");
        assert_eq!(hits[0].gloss, "gemstone");
        assert!(dictionary.phrases_around(&["lit"], 0).unwrap().is_empty());
    }

    #[test]
    fn an_unknown_word_is_empty() {
        let (_dir, dictionary) = tiny();
        let nothing = dictionary.lookup("xyz").unwrap();
        assert!(nothing.is_empty());
        assert_eq!(nothing.suggested_lemma(), None);
    }

    #[test]
    fn a_file_without_synonyms_still_works() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fr-en.sqlite");
        write_tiny(&path, "fr-en", FORMAT_VERSION);
        Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE synonym")
            .unwrap();
        let lit = Dictionary::open(&path).unwrap().lookup("lit").unwrap();
        assert_eq!(lit.entries[0].senses, ["bed", "layer"]);
        assert!(lit.entries[0].synonyms.is_empty());
    }

    #[test]
    fn a_file_of_another_format_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.sqlite");
        write_tiny(&path, "fr-en", FORMAT_VERSION + 1);
        assert!(matches!(
            Dictionary::open(&path),
            Err(DictionaryError::Invalid(_))
        ));
    }
}
