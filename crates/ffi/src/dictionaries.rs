//! `App`'s calls for the offline dictionaries: installing them, looking words
//! up, and the phrases and dictionary forms they suggest.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use allreads_core::dictionary::{self, common_form, Dictionary};
use allreads_core::text::compound::split_compound;
use allreads_core::text::separable::{find_split_verbs, Slot};

use crate::app::App;
use crate::error::{lock, AllreadsError};
use crate::records::{
    saturate_u32, AvailableDictionary, CompoundPart, Definition, DictionaryLookup, FormCheck,
    InstalledDictionary, PhraseSuggestion,
};

/// Definitions in the book's language are read for at most this many words:
/// the looked-up word, then its dictionary forms.
const MAX_DEFINITION_WORDS: usize = 3;

impl App {
    /// Runs `f` on the language's `-en` dictionary, opening it on first use.
    /// `None` if no dictionary is installed for the language.
    pub(crate) fn with_dictionary<T>(
        &self,
        language_code: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        self.with_pair(&format!("{}-en", language_code.to_lowercase()), f)
    }

    /// Runs `f` on the language's definitions in the language itself
    /// (`fr-fr`), opening the file on first use. `None` if it is not installed.
    pub(crate) fn with_definitions<T>(
        &self,
        language_code: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        let code = language_code.to_lowercase();
        self.with_pair(&format!("{code}-{code}"), f)
    }

    fn with_pair<T>(
        &self,
        pair: &str,
        f: impl FnOnce(&Dictionary) -> Result<T, dictionary::DictionaryError>,
    ) -> Result<Option<T>, AllreadsError> {
        let pair = pair.to_string();
        if !dictionary::valid_pair(&pair) {
            return Ok(None);
        }
        let mut open = lock(&self.dictionaries);
        if !open.contains_key(&pair) {
            let path = self.dictionaries_dir().join(format!("{pair}.sqlite"));
            if !path.is_file() {
                return Ok(None);
            }
            open.insert(pair.clone(), Dictionary::open(&path)?);
        }
        Ok(Some(f(&open[&pair])?))
    }

    /// Definitions in the book's language for a looked-up word: the word's
    /// own entries, then its dictionary forms' ("lisait" shows "lire").
    /// Empty when the definitions file is not installed, and when it cannot
    /// be read: the English meanings still show.
    fn definitions_for(
        &self,
        language_code: &str,
        key: &str,
        lookup: &dictionary::Lookup,
    ) -> Vec<Definition> {
        self.read_definitions(language_code, key, lookup)
            .unwrap_or_default()
    }

    fn read_definitions(
        &self,
        language_code: &str,
        key: &str,
        lookup: &dictionary::Lookup,
    ) -> Result<Vec<Definition>, AllreadsError> {
        let rules = self.rules(language_code)?;
        let mut keys = vec![key.to_string()];
        for form in &lookup.forms {
            let lemma_key = rules.key(&form.lemma);
            if !keys.contains(&lemma_key) {
                keys.push(lemma_key);
            }
        }
        let found = self.with_definitions(language_code, |definitions| {
            let mut found: Vec<Definition> = Vec::new();
            for key in keys.iter().take(MAX_DEFINITION_WORDS) {
                for entry in definitions.lookup(key)?.entries {
                    found.push(Definition {
                        word: entry.word,
                        part_of_speech: entry.pos,
                        senses: entry.senses,
                    });
                }
            }
            Ok(found)
        })?;
        Ok(found.unwrap_or_default())
    }

    fn dictionaries_dir(&self) -> PathBuf {
        self.data_dir.join("dictionaries")
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Phrases the offline dictionary knows around a tapped word: `words` are
    /// the sentence's words in order, `index` the tapped one. Empty when no
    /// dictionary is installed for the language.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn phrase_suggestions(
        &self,
        language_code: String,
        words: Vec<String>,
        index: u32,
    ) -> Result<Vec<PhraseSuggestion>, AllreadsError> {
        let rules = self.rules(&language_code)?;
        let keys: Vec<String> = words.iter().map(|w| rules.key(w)).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let hits = self.with_dictionary(&language_code, |dictionary| {
            dictionary.phrases_around(&keys, index)
        })?;
        Ok(hits
            .unwrap_or_default()
            .into_iter()
            .map(|hit| PhraseSuggestion {
                first_word: saturate_u32(hit.first),
                last_word: saturate_u32(hit.last),
                text: hit.word,
                term_key: hit.key,
                gloss: hit.gloss,
            })
            .collect())
    }

    /// A separable verb that the token `index` of a sentence is part of
    /// ("fängt" or "an" in "Er fängt morgen an" → "anfangen"), from the
    /// offline dictionary. `keys` holds each token's term key (`None` for
    /// spaces and punctuation) and `texts` its text, so clauses can be told
    /// apart. `first_word` and `last_word` are the verb's and the particle's
    /// token indexes.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn split_verb_suggestion(
        &self,
        language_code: String,
        keys: Vec<Option<String>>,
        texts: Vec<String>,
        index: u32,
    ) -> Result<Option<PhraseSuggestion>, AllreadsError> {
        let rules = self.rules(&language_code)?;
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let slots: Vec<Slot> = keys
            .iter()
            .zip(&texts)
            .map(|(key, text)| Slot {
                key: key.as_deref(),
                text,
            })
            .collect();
        let found = self.with_dictionary(&language_code, |dictionary| {
            let lemmas_of = |key: &str| -> Vec<String> {
                let mut lemmas = dictionary
                    .word_kinds(key)
                    .map(|kinds| kinds.lemmas)
                    .unwrap_or_default();
                lemmas.push(key.to_string());
                lemmas
            };
            let is_verb = |key: &str| {
                dictionary
                    .word_kinds(key)
                    .is_ok_and(|kinds| kinds.parts_of_speech.iter().any(|p| p == "verb"))
            };
            let Some(split) = find_split_verbs(&slots, &rules, &lemmas_of, &is_verb)
                .into_iter()
                .find(|v| v.verb == index || v.particle == index)
            else {
                return Ok(None);
            };
            let lookup = dictionary.lookup(&split.key)?;
            let entry = lookup.entries.iter().find(|e| e.pos == "verb");
            Ok(Some(PhraseSuggestion {
                first_word: saturate_u32(split.verb),
                last_word: saturate_u32(split.particle),
                text: entry.map_or_else(|| split.key.clone(), |e| e.word.clone()),
                term_key: split.key.clone(),
                gloss: entry
                    .and_then(|e| e.senses.first())
                    .cloned()
                    .unwrap_or_default(),
            }))
        })?;
        Ok(found.flatten())
    }

    /// The installed offline dictionaries, for Settings.
    ///
    /// # Errors
    /// Returns `Storage` if the dictionaries folder cannot be read.
    pub fn installed_dictionaries(&self) -> Result<Vec<InstalledDictionary>, AllreadsError> {
        Ok(dictionary::installed(&self.dictionaries_dir())?
            .into_iter()
            .map(InstalledDictionary::from)
            .collect())
    }

    /// Installs a downloaded dictionary (the `.gz` at `download_path`) after
    /// checking it against the manifest's `sha256`. Kotlin deletes the
    /// download afterwards, whatever the result.
    ///
    /// # Errors
    /// Returns `DictionaryDamaged` for a corrupt download, `DictionaryInvalid`
    /// for a file that is not a usable dictionary for `pair`, and `Storage` if
    /// it cannot be written.
    pub fn install_dictionary(
        &self,
        download_path: String,
        sha256: String,
        pair: String,
    ) -> Result<InstalledDictionary, AllreadsError> {
        // Close an open copy first, so the new file is opened on next lookup.
        lock(&self.dictionaries).remove(&pair);
        let info = dictionary::install(
            Path::new(&download_path),
            &sha256,
            &pair,
            &self.dictionaries_dir(),
        )?;
        Ok(info.into())
    }

    /// Deletes an installed dictionary. Returns `false` if it was not installed.
    ///
    /// # Errors
    /// Returns `DictionaryInvalid` for a bad pair name, `Storage` if deleting fails.
    pub fn remove_dictionary(&self, pair: String) -> Result<bool, AllreadsError> {
        lock(&self.dictionaries).remove(&pair);
        Ok(dictionary::remove(&self.dictionaries_dir(), &pair)?)
    }

    /// Looks a word up in the language's `-en` dictionary. `None` if no
    /// dictionary is installed for it; an empty lookup if the word is not in it.
    ///
    /// # Errors
    /// Returns `Missing` for an unknown language, and `DictionaryInvalid` if
    /// the installed file cannot be read.
    pub fn lookup_word(
        &self,
        language_code: String,
        text: String,
    ) -> Result<Option<DictionaryLookup>, AllreadsError> {
        let key = self
            .db()?
            .term_key(&language_code, text.trim())?
            .ok_or_else(|| AllreadsError::Missing {
                what: format!("language {language_code}"),
            })?;
        // Old books spell some words the old way ("daß"): tried when nothing is found.
        let modern = self.rules(&language_code)?.modern_spellings(&key);
        let splits_compounds = allreads_core::text::capitalises_nouns(&language_code);
        let found = self.with_dictionary(&language_code, |dictionary| {
            let lookup = dictionary.lookup_or_modern(&key, &modern)?;
            // A compound the dictionary lacks ("Bahnhofsuhr") shows its parts.
            let mut compound = Vec::new();
            if lookup.is_empty() && splits_compounds {
                let known = |part: &str| {
                    dictionary
                        .word_kinds(part)
                        .is_ok_and(|kinds| kinds.is_common())
                };
                for part in split_compound(&key, &known).unwrap_or_default() {
                    let found = dictionary.lookup(&part)?;
                    let word = found
                        .entries
                        .iter()
                        .find(|e| e.pos != "name")
                        .map(|e| e.word.clone())
                        .or_else(|| found.dictionary_form.clone())
                        .unwrap_or_else(|| part.clone());
                    let meaning = found
                        .entries
                        .iter()
                        .find(|e| e.pos != "name")
                        .and_then(|e| e.senses.first().cloned())
                        .or_else(|| found.forms.first().and_then(|f| f.meaning.clone()))
                        .unwrap_or_default();
                    compound.push(CompoundPart { word, meaning });
                }
            }
            Ok((lookup, compound))
        })?;
        let Some((lookup, compound)) = found else {
            return Ok(None);
        };
        let definitions = self.definitions_for(&language_code, &key, &lookup);
        let common = common_form(text.trim(), Some(&lookup.kinds()), &language_code);
        let mut result = DictionaryLookup::new(lookup, common, &language_code, compound);
        result.definitions = definitions;
        Ok(Some(result))
    }

    /// Saved words whose stored dictionary form differs from the offline
    /// dictionary's ("il" saved with "ils"), with the dictionary's form, for
    /// Words → "Check forms". Empty without a dictionary.
    ///
    /// # Errors
    /// Returns `Database` or `DictionaryInvalid` if a file cannot be read.
    pub fn dictionary_form_checks(
        &self,
        language_code: String,
    ) -> Result<Vec<FormCheck>, AllreadsError> {
        // Exactly the words the check looks at (no vocabulary-check marks, no
        // phrases), read before the dictionary is opened, so the two locks
        // are never held together.
        let keys: Vec<String> = self
            .db()?
            .terms_with_dictionary_form(&language_code)?
            .into_iter()
            .map(|(key, _, _)| key)
            .collect();
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let verdicts = self.with_dictionary(&language_code, |dictionary| {
            let mut verdicts = HashMap::new();
            for key in &keys {
                verdicts.insert(key.clone(), dictionary.form_verdict(key)?);
            }
            Ok(verdicts)
        })?;
        let Some(verdicts) = verdicts else {
            return Ok(Vec::new());
        };
        // A word saved since the keys were read was not looked up: left alone.
        let checks = self
            .db()?
            .dictionary_form_checks(&language_code, &|key| verdicts.get(key).cloned().flatten())?;
        Ok(checks
            .into_iter()
            .map(|c| FormCheck {
                term_key: c.key,
                display_text: c.display_text,
                stored: c.stored,
                suggested: c.suggested,
            })
            .collect())
    }

    /// Sets (or with `None` clears) a saved word's dictionary form. Returns
    /// false if the word is not saved.
    ///
    /// # Errors
    /// Returns `Database` if the database cannot be written.
    pub fn set_dictionary_form(
        &self,
        language_code: String,
        term_key: String,
        form: Option<String>,
    ) -> Result<bool, AllreadsError> {
        Ok(self
            .db()?
            .set_dictionary_form(&language_code, &term_key, form.as_deref())?)
    }
}

/// Reads the published `dictionaries.json`, keeping the dictionaries this
/// app version can use.
///
/// # Errors
/// Returns `DictionaryInvalid` if the text is not a manifest.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn parse_dictionary_manifest(json: String) -> Result<Vec<AvailableDictionary>, AllreadsError> {
    Ok(dictionary::parse_manifest(&json)?
        .into_iter()
        .map(AvailableDictionary::from)
        .collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::records::{CardInput, TermInput, WordStatus};
    use crate::test_support::*;

    /// A German dictionary with a separable verb, a noun and an old spelling.
    fn german_dictionary_download(dir: &std::path::Path) -> (String, String) {
        use std::io::Write;
        let plain = dir.join("plain-de.sqlite");
        let conn = rusqlite::Connection::open(&plain).unwrap();
        conn.execute_batch(allreads_core::dictionary::SCHEMA)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (1, 'fangen', 'fangen', 'verb', ''),
                 (2, 'anfangen', 'anfangen', 'verb', ''), (3, 'haus', 'Haus', 'noun', ''),
                 (4, 'dass', 'dass', 'conj', ''), (5, 'gehen', 'gehen', 'verb', '');
             INSERT INTO sense (entry_id, position, gloss) VALUES (1, 0, 'to catch'),
                 (2, 0, 'to begin'), (3, 0, 'house'), (4, 0, 'that'), (5, 0, 'to go');
             INSERT INTO noun (entry_id, gender, plural) VALUES (3, 'n', 'Häuser');
             INSERT INTO form (key, lemma, pos, tags)
                 VALUES ('fängt', 'fangen', 'verb', 'indicative present singular third-person');
             INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'de-en'), ('built', '2026-12-05');",
        )
        .unwrap();
        drop(conn);
        let gz = dir.join("de-en.sqlite.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            fs::File::create(&gz).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
        encoder.finish().unwrap();
        let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
        (gz.display().to_string(), sum)
    }

    #[test]
    fn german_reads_split_verbs_old_spellings_and_noun_articles() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (gz, sum) = german_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "de-en".into()).unwrap();

        // "Er fängt morgen an." as tokens.
        let texts: Vec<String> = ["Er", " ", "fängt", " ", "morgen", " ", "an", "."]
            .map(String::from)
            .to_vec();
        let keys: Vec<Option<String>> = texts
            .iter()
            .map(|t| t.chars().any(char::is_alphabetic).then(|| t.to_lowercase()))
            .collect();
        let found = app
            .split_verb_suggestion("de".into(), keys.clone(), texts.clone(), 6)
            .unwrap()
            .unwrap();
        assert_eq!((found.first_word, found.last_word), (2, 6));
        assert_eq!(
            (found.text.as_str(), found.gloss.as_str()),
            ("anfangen", "to begin")
        );
        assert!(app
            .split_verb_suggestion("de".into(), keys, texts, 4)
            .unwrap()
            .is_none());

        // The drawer shows a noun's article, and a compound's parts.
        let house = app
            .lookup_word("de".into(), "Haus".into())
            .unwrap()
            .unwrap();
        assert_eq!(house.entries[0].noun_line, "das Haus · die Häuser");
        let compound = app
            .lookup_word("de".into(), "Gehhaus".into())
            .unwrap()
            .unwrap();
        let parts: Vec<&str> = compound.compound.iter().map(|p| p.word.as_str()).collect();
        assert!(parts.is_empty(), "{parts:?}");
        let compound = app
            .lookup_word("de".into(), "Fangenhaus".into())
            .unwrap()
            .unwrap();
        let parts: Vec<&str> = compound.compound.iter().map(|p| p.word.as_str()).collect();
        assert_eq!(parts, ["fangen", "Haus"]);

        // An old spelling reads as a form of the new one.
        let old = app.lookup_word("de".into(), "daß".into()).unwrap().unwrap();
        assert_eq!(old.suggested_lemma.as_deref(), Some("dass"));

        // "Gehen" at a sentence start is saved small; "Haus" keeps its capital.
        let input = |text: &str| TermInput {
            language_code: "de".into(),
            text: text.into(),
            status: WordStatus::Learning { level: 1 },
            translation: String::new(),
            lemma: None,
            first_card: Some(CardInput {
                meaning: String::new(),
                sentence: format!("{text} ist gut."),
                sentence_translation: String::new(),
                source_book: String::new(),
                source_chapter: String::new(),
                notes: String::new(),
                form: String::new(),
            }),
            notes: None,
        };
        assert_eq!(app.save_term(input("Gehen")).unwrap().display_text, "gehen");
        assert_eq!(app.save_term(input("Haus")).unwrap().display_text, "Haus");

        // The noun's card shows its article and plural.
        let notes = app.pending_anki_notes().unwrap();
        let words: Vec<&str> = notes.iter().map(|n| n.fields[0].as_str()).collect();
        assert!(words.contains(&"das Haus · die Häuser"), "{words:?}");
        assert!(words.contains(&"gehen"));
    }

    /// French definitions of "lire", as `fr-fr` would have them.
    fn french_definitions_download(dir: &std::path::Path) -> (String, String) {
        use std::io::Write;
        let plain = dir.join("plain-fr-fr.sqlite");
        let conn = rusqlite::Connection::open(&plain).unwrap();
        conn.execute_batch(allreads_core::dictionary::SCHEMA)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO entry (id, key, word, pos, ipa) VALUES (1, 'lire', 'lire', 'verb', '');
             INSERT INTO sense (entry_id, position, gloss) VALUES
                 (1, 0, 'Parcourir des yeux ce qui est écrit.'), (1, 1, '(Figuré) Deviner.');
             INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'fr-fr'), ('built', '2026-12-07 10:00');",
        )
        .unwrap();
        drop(conn);
        let gz = dir.join("fr-fr.sqlite.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            fs::File::create(&gz).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&fs::read(&plain).unwrap()).unwrap();
        encoder.finish().unwrap();
        let sum = allreads_core::dictionary::file_sha256(&gz).unwrap();
        (gz.display().to_string(), sum)
    }

    #[test]
    fn definitions_in_the_book_language_come_with_a_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        // Without the definitions file: none.
        let found = app
            .lookup_word("fr".into(), "lisait".into())
            .unwrap()
            .unwrap();
        assert!(found.definitions.is_empty());

        let (gz, sum) = french_definitions_download(dir.path());
        app.install_dictionary(gz, sum, "fr-fr".into()).unwrap();
        // A form shows its dictionary form's definitions; the word itself its own.
        for word in ["lisait", "lire"] {
            let found = app.lookup_word("fr".into(), word.into()).unwrap().unwrap();
            assert_eq!(found.definitions.len(), 1, "{word}");
            assert_eq!(found.definitions[0].word, "lire");
            assert_eq!(
                found.definitions[0].senses,
                ["Parcourir des yeux ce qui est écrit.", "(Figuré) Deviner."]
            );
            // The English meanings are still the English dictionary's.
            assert!(found.definitions[0].part_of_speech == "verb");
        }
        assert_eq!(
            app.lookup_word("fr".into(), "lire".into())
                .unwrap()
                .unwrap()
                .entries[0]
                .senses,
            ["to read"]
        );
        // Removing it takes the definitions away again.
        assert!(app.remove_dictionary("fr-fr".into()).unwrap());
        let found = app
            .lookup_word("fr".into(), "lire".into())
            .unwrap()
            .unwrap();
        assert!(found.definitions.is_empty());
    }

    #[test]
    fn a_dictionary_installs_looks_words_up_and_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        // Nothing installed: no lookup, not an error.
        assert_eq!(app.lookup_word("fr".into(), "Lisait".into()).unwrap(), None);
        assert!(app.installed_dictionaries().unwrap().is_empty());

        let (gz, sum) = tiny_dictionary_download(dir.path());
        assert!(matches!(
            app.install_dictionary(gz.clone(), "00".into(), "fr-en".into()),
            Err(AllreadsError::DictionaryDamaged)
        ));
        let installed = app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        assert_eq!(installed.built, "2026-11-25");
        assert_eq!(app.installed_dictionaries().unwrap(), [installed]);

        // Looked up by term key, so case does not matter.
        let lookup = app
            .lookup_word("fr".into(), "Lisait".into())
            .unwrap()
            .unwrap();
        assert!(lookup.entries.is_empty());
        assert_eq!(lookup.suggested_lemma.as_deref(), Some("lire"));
        assert_eq!(
            lookup.forms[0].tags,
            "imperfect indicative singular third-person"
        );
        let lire = app
            .lookup_word("fr".into(), "lire".into())
            .unwrap()
            .unwrap();
        assert_eq!(lire.entries[0].senses, ["to read"]);
        assert_eq!(lire.entries[0].part_of_speech, "verb");
        // A word the dictionary does not know is an empty lookup.
        assert!(app
            .lookup_word("fr".into(), "xyz".into())
            .unwrap()
            .unwrap()
            .entries
            .is_empty());
        // Other languages have no dictionary.
        assert_eq!(app.lookup_word("de".into(), "Haus".into()).unwrap(), None);

        assert!(app.remove_dictionary("fr-en".into()).unwrap());
        assert_eq!(app.lookup_word("fr".into(), "lire".into()).unwrap(), None);
        assert!(matches!(
            app.remove_dictionary("../x".into()),
            Err(AllreadsError::DictionaryInvalid { .. })
        ));
    }

    #[test]
    fn the_manifest_is_parsed_for_kotlin() {
        let list = parse_dictionary_manifest(
            r#"{"format": 1, "dictionaries": [{"pair": "fr-en", "language": "fr",
               "url": "https://example.org/fr-en.sqlite.gz", "built": "2026-11-25",
               "download_bytes": 10, "installed_bytes": 40, "sha256": "ab"}]}"#
                .into(),
        )
        .unwrap();
        assert_eq!(list[0].language_code, "fr");
        assert!(parse_dictionary_manifest("nope".into()).is_err());
    }

    #[test]
    fn the_dictionary_suggests_phrases_around_a_word() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let words: Vec<String> = ["d'", "une", "Pierre", "précieuse"]
            .map(String::from)
            .to_vec();
        // No dictionary yet: no suggestions.
        assert!(app
            .phrase_suggestions("fr".into(), words.clone(), 2)
            .unwrap()
            .is_empty());
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let found = app.phrase_suggestions("fr".into(), words, 2).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].first_word, found[0].last_word), (2, 3));
        assert_eq!(found[0].gloss, "gemstone");
        assert_eq!(found[0].term_key, "pierre précieuse");
    }

    #[test]
    fn a_wrong_dictionary_form_is_listed_and_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let saved = TermInput {
            lemma: Some("lir".into()),
            ..input("lisait", WordStatus::Learning { level: 1 })
        };
        app.save_term(saved).unwrap();
        // No dictionary yet: nothing to compare with.
        assert!(app.dictionary_form_checks("fr".into()).unwrap().is_empty());
        let (gz, sum) = tiny_dictionary_download(dir.path());
        app.install_dictionary(gz, sum, "fr-en".into()).unwrap();
        let checks = app.dictionary_form_checks("fr".into()).unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(
            (checks[0].stored.as_str(), checks[0].suggested.as_deref()),
            ("lir", Some("lire"))
        );
        assert!(app
            .set_dictionary_form("fr".into(), "lisait".into(), Some("lire".into()))
            .unwrap());
        assert!(app.dictionary_form_checks("fr".into()).unwrap().is_empty());
    }
}
