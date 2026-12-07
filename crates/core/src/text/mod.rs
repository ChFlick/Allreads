//! The text pipeline: XHTML becomes blocks with inline styles, block text is
//! split into sentences, and sentences into word and non-word tokens.
//!
//! The sentence rules follow Lukaisu's `findLatinSentenceEnd`
//! (<https://github.com/HugoFara/lukaisu>, Unlicense), rewritten as a plain
//! scan over characters. See `NOTICE`.

pub mod blocks;
pub mod compound;
pub mod key;
pub mod phrases;
pub mod sentences;
pub mod separable;
pub mod tokens;

use regex::Regex;

/// Version of the parser's output. Bump it whenever blocks, sentences or
/// tokens change, so cached chapters from older versions are parsed again.
pub const PARSER_VERSION: i64 = 2;

use crate::presets::LanguagePreset;

/// Collapses runs of ASCII whitespace to one space and trims the ends.
/// Non-breaking spaces (U+00A0) are left alone.
pub(crate) fn normalize_whitespace(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    for word in text
        .split(|c: char| c.is_ascii_whitespace())
        .filter(|word| !word.is_empty())
    {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }
    normalized
}

/// A language's tokenizing rules, compiled once from its preset.
#[derive(Debug, Clone)]
pub struct LanguageRules {
    /// A word: word characters, optionally joined by one apostrophe or hyphen.
    word_run: Regex,
    /// Patterns like `Mr.` that never end a sentence.
    exceptions: Option<Regex>,
    end_chars: Vec<char>,
    /// Lower-case prefixes split off before an apostrophe, e.g. `l` in
    /// `l'homme`, each with the full word it stands for, if given (`le`).
    elisions: Vec<(String, Option<String>)>,
    substitutions: Vec<(String, String)>,
    /// Old spellings tried in order when a word is not in the dictionary,
    /// lower-case (`ß` → `ss`, `th` → `t`). `^…$` matches the whole word only.
    old_spellings: Vec<(String, String)>,
    /// Particles of separable verbs, lower-case (German `an`, `auf`).
    pub(crate) separable_particles: Vec<String>,
    /// Marks that open a quote in this language, e.g. `„` and `»` in German.
    pub(crate) opening_quotes: Vec<char>,
    /// Marks that close a quote in this language, e.g. `“` and `«` in German.
    pub(crate) closing_quotes: Vec<char>,
}

impl LanguageRules {
    /// Compiles the rules in a preset.
    ///
    /// # Errors
    /// Returns a description of the first rule that is not a valid pattern.
    pub fn new(preset: &LanguagePreset) -> Result<Self, String> {
        let class = &preset.word_characters;
        if class.is_empty() {
            return Err("word_characters is empty".into());
        }
        // An unescaped bracket would close or open a class early. The pattern
        // would still compile, but with a different meaning.
        if has_unescaped_bracket(class) {
            return Err("word_characters must not contain an unescaped [ or ]".into());
        }
        let word_run = Regex::new(&format!("[{class}]+(?:['’-][{class}]+)*"))
            .map_err(|e| format!("word_characters is not a valid character class: {e}"))?;
        let exceptions = if preset.sentence_exceptions.trim().is_empty() {
            None
        } else {
            let pattern = format!("^(?:{})$", preset.sentence_exceptions);
            Some(
                Regex::new(&pattern)
                    .map_err(|e| format!("sentence_exceptions is not a valid pattern: {e}"))?,
            )
        };
        let elisions = parse_elisions(&preset.elision_prefixes);
        let (opening_quotes, closing_quotes) = parse_quotes(&preset.quotes);
        let old_spellings = key::parse_substitutions(&preset.old_spellings.to_lowercase());
        let separable_particles = preset
            .separable_particles
            .split('|')
            .map(|p| p.trim().to_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        Ok(Self {
            old_spellings,
            separable_particles,
            opening_quotes,
            closing_quotes,
            word_run,
            exceptions,
            end_chars: preset.sentence_end_chars.chars().collect(),
            elisions,
            substitutions: key::parse_substitutions(&preset.character_substitutions),
        })
    }

    /// The full word an elided prefix stands for ("le" for "l'"), if the
    /// language maps it.
    #[must_use]
    pub fn elided_word(&self, text: &str) -> Option<&str> {
        let prefix = text.strip_suffix(['\'', '’'])?.to_lowercase();
        self.elisions
            .iter()
            .find(|(known, _)| *known == prefix)
            .and_then(|(_, full)| full.as_deref())
    }

    /// The term key for a single word (or any text, normalised as one).
    #[must_use]
    pub fn key(&self, text: &str) -> String {
        key::term_key(text, &self.substitutions)
    }

    /// Modern spellings to try for a term key the dictionary does not know:
    /// each old-spelling rule applied in turn, so "daß" gives "dass" and
    /// "thür" gives "tür". Empty for languages without such rules.
    #[must_use]
    pub fn modern_spellings(&self, key: &str) -> Vec<String> {
        let mut candidates: Vec<String> = Vec::new();
        let mut current = key.to_string();
        for (old, new) in &self.old_spellings {
            // `^á$` matches only the whole word: Spanish "á" (to) is "a", but
            // "está" keeps its accent.
            if let Some(word) = old.strip_prefix('^').and_then(|o| o.strip_suffix('$')) {
                if current != word {
                    continue;
                }
                current.clone_from(new);
            } else if old.is_empty() || !current.contains(old.as_str()) {
                continue;
            } else {
                current = current.replace(old.as_str(), new);
            }
            if current != key && !candidates.contains(&current) {
                candidates.push(current.clone());
            }
        }
        candidates
    }

    /// True if `key` is a particle that splits off a verb ("an" in "fängt … an").
    #[must_use]
    pub fn is_separable_particle(&self, key: &str) -> bool {
        self.separable_particles.iter().any(|p| p == key)
    }

    /// The term key for a word or phrase as the user saved it. A phrase is
    /// tokenized and its word keys joined (see [`phrases::join_keys`]), so it
    /// matches the reader's tokens whatever punctuation sits between its words.
    /// Text without a word is keyed as it is.
    #[must_use]
    pub fn term_key(&self, text: &str) -> String {
        let tokens = tokens::tokenize(text, self);
        let keys: Vec<&str> = tokens.iter().filter_map(|t| t.key.as_deref()).collect();
        if keys.is_empty() {
            self.key(text)
        } else {
            phrases::join_keys(&keys)
        }
    }
}

/// Reads `quotes`: pairs separated by `|`, each an opening and a closing mark.
fn parse_quotes(text: &str) -> (Vec<char>, Vec<char>) {
    let mut opening = Vec::new();
    let mut closing = Vec::new();
    for pair in text.split('|') {
        let mut marks = pair.trim().chars();
        if let (Some(open), Some(close)) = (marks.next(), marks.next()) {
            opening.push(open);
            closing.push(close);
        }
    }
    (opening, closing)
}

/// Reads `elision_prefixes`: prefixes separated by `|`, each optionally
/// followed by `=` and the full word it is keyed as (`s=se` keys "s'" as "se").
fn parse_elisions(text: &str) -> Vec<(String, Option<String>)> {
    text.split('|')
        .filter_map(|item| {
            let (prefix, full) = match item.split_once('=') {
                Some((prefix, full)) => (prefix, Some(full.trim().to_lowercase())),
                None => (item, None),
            };
            let prefix = prefix.trim().to_lowercase();
            (!prefix.is_empty()).then(|| (prefix, full.filter(|f| !f.is_empty())))
        })
        .collect()
}

/// Languages that capitalise every noun ("das Haus"), where a capital letter
/// says nothing about a name.
const CAPITALISED_NOUNS: [&str; 2] = ["de", "lb"];

/// True for a language that capitalises every noun, such as German.
#[must_use]
pub fn capitalises_nouns(language_code: &str) -> bool {
    CAPITALISED_NOUNS.contains(&language_code)
}

/// True if `class` has a `[` or `]` that is not preceded by a backslash.
fn has_unescaped_bracket(class: &str) -> bool {
    let mut escaped = false;
    for c in class.chars() {
        match c {
            '\\' if !escaped => escaped = true,
            '[' | ']' if !escaped => return true,
            _ => escaped = false,
        }
    }
    false
}

#[cfg(test)]
pub(crate) mod test_rules {
    use super::LanguageRules;
    use crate::presets::{builtin_presets, parse_preset, LanguagePreset};

    /// The rules of a built-in preset, e.g. `"fr"`.
    pub(crate) fn builtin(code: &str) -> LanguageRules {
        let preset = builtin_presets()
            .unwrap()
            .into_iter()
            .find(|p| p.code == code)
            .expect("built-in preset exists");
        LanguageRules::new(&preset).unwrap()
    }

    /// A preset built from the three settings the parser tests vary.
    pub(crate) fn preset(
        word_characters: &str,
        end_chars: &str,
        exceptions: &str,
    ) -> LanguagePreset {
        let mut preset = parse_preset(
            r#"
            name = "Test"
            code = "xx"
            word_characters = "a-z"
            sentence_end_chars = "."
            sentence_exceptions = ""
            character_substitutions = ""
            rtl = false
            remove_spaces = false
            split_each_char = false
            tts_locale = "xx-XX"
            dictionary_url = ""
            translator_url = ""
            "#,
        )
        .unwrap();
        preset.word_characters = word_characters.into();
        preset.sentence_end_chars = end_chars.into();
        preset.sentence_exceptions = exceptions.into();
        preset
    }
}

#[cfg(test)]
mod tests {
    use super::test_rules::preset;
    use super::*;

    /// Lukaisu's golden fixtures, generated from its original PHP parser.
    ///
    /// We match their sentences, and their words with three documented
    /// differences: an abbreviation's dot is not part of the word (`Mr`, not
    /// `Mr.`), numbers are not words, and Hebrew words are words (the PHP
    /// parser got that wrong; Lukaisu's own tests correct it the same way).
    #[test]
    fn german_old_spellings_give_modern_ones() {
        let rules = test_rules::builtin("de");
        assert_eq!(rules.modern_spellings("daß"), ["dass"]);
        assert_eq!(rules.modern_spellings("thür"), ["tür"]);
        assert_eq!(rules.modern_spellings("seyn"), ["sein"]);
        assert!(rules.modern_spellings("haus").is_empty());
        assert!(test_rules::builtin("fr").modern_spellings("daß").is_empty());
    }

    #[test]
    fn spanish_old_spellings_match_whole_words() {
        let rules = test_rules::builtin("es");
        assert_eq!(rules.modern_spellings("fué"), ["fue"]);
        assert_eq!(rules.modern_spellings("á"), ["a"]);
        // Only the whole word: "está" and "fuéramos" are modern spellings.
        assert!(rules.modern_spellings("está").is_empty());
        assert!(rules.modern_spellings("fuéramos").is_empty());
    }

    #[test]
    fn german_separable_particles_are_known() {
        let rules = test_rules::builtin("de");
        assert!(rules.is_separable_particle("an"));
        assert!(rules.is_separable_particle("zurück"));
        assert!(!rules.is_separable_particle("haus"));
    }

    #[test]
    fn matches_lukaisu_parser_fixtures() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/lukaisu-parser-fixtures.json"
        );
        let fixtures: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let latin = "a-zA-ZÀ-ÖØ-öø-ȳ";
        let english = "Mr.|Mrs.|Dr.|[A-Z].";
        let cases = [
            ("english_basic", latin, english),
            ("english_abbrev", latin, english),
            ("english_paragraphs", latin, english),
            ("english_quotes", latin, english),
            ("french_basic", latin, "[A-Z].|Dr."),
            ("german_basic", "a-zA-ZäöüÄÖÜß", "[A-Z].|Dr."),
            ("hebrew_rtl", "\u{0590}-\u{05FF}", ""),
            ("numbers_mixed", latin, english),
        ];
        for (name, word_characters, exceptions) in cases {
            let case = &fixtures[name];
            let rules = LanguageRules::new(&preset(word_characters, ".!?:;", exceptions)).unwrap();
            let text = case["text"].as_str().unwrap();

            let ours: Vec<String> = sentences::sentence_ranges(text, &rules)
                .into_iter()
                .map(|range| text[range].trim().to_string())
                .collect();
            let expected: Vec<String> = case["result"]["sentences"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().trim().to_string())
                .filter(|s| s != "¶")
                .collect();
            assert_eq!(ours, expected, "sentences of {name}");

            let our_words: Vec<String> = tokens::tokenize(text, &rules)
                .into_iter()
                .filter(tokens::Token::is_word)
                .map(|t| t.text)
                .collect();
            let expected_words: Vec<String> = case["result"]["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["w"].as_bool().unwrap() || name == "hebrew_rtl")
                .map(|t| {
                    t["text"]
                        .as_str()
                        .unwrap()
                        .trim()
                        .trim_end_matches('.')
                        .to_string()
                })
                .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
                .filter(|w| w.chars().any(char::is_alphabetic))
                .collect();
            assert_eq!(our_words, expected_words, "words of {name}");
        }
    }

    #[test]
    fn every_built_in_preset_compiles() {
        for preset in crate::presets::builtin_presets().unwrap() {
            assert!(LanguageRules::new(&preset).is_ok(), "{} fails", preset.code);
        }
    }

    #[test]
    fn a_broken_character_class_is_reported() {
        let error = LanguageRules::new(&preset("a-z]", ".", "")).unwrap_err();
        assert!(error.contains("word_characters"), "{error}");
    }

    #[test]
    fn a_broken_exception_pattern_is_reported() {
        let error = LanguageRules::new(&preset("a-z", ".", "Mr.|(")).unwrap_err();
        assert!(error.contains("sentence_exceptions"), "{error}");
    }
}
