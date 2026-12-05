//! Separable verbs: German moves a verb's particle to the end of the clause,
//! so "Er fängt morgen früh an" holds "anfangen" in two words, apart.

use super::LanguageRules;

/// A verb and its particle found apart in a sentence, by token index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitVerb {
    /// The token of the conjugated verb ("fängt").
    pub verb: usize,
    /// The token of the particle at the clause end ("an").
    pub particle: usize,
    /// The whole verb's term key ("anfangen").
    pub key: String,
}

/// Words that start a new clause without a comma ("Er stand auf und ging").
const CLAUSE_WORDS: [&str; 5] = ["und", "oder", "aber", "denn", "sondern"];

/// Marks that end a clause.
const CLAUSE_MARKS: &str = ",;:.!?…–—()[]«»„“‚‘\"";

/// One token as the search needs it: its term key (words only) and its text.
#[derive(Debug, Clone, Copy)]
pub struct Slot<'a> {
    pub key: Option<&'a str>,
    pub text: &'a str,
}

/// Finds separable verbs in one sentence's tokens. A clause whose last word
/// is a particle ("an") is searched for an earlier word whose dictionary form
/// ("fangen", from `lemmas_of`) makes a verb with it that `is_verb` knows
/// ("anfangen"). The first such word in the clause wins.
///
/// `lemmas_of` gives the dictionary forms of a term key, the key itself
/// included when it is one; `is_verb` says whether a term key is a known verb
/// (or, in the reader, a saved word).
#[must_use]
pub fn find_split_verbs(
    slots: &[Slot],
    rules: &LanguageRules,
    lemmas_of: &dyn Fn(&str) -> Vec<String>,
    is_verb: &dyn Fn(&str) -> bool,
) -> Vec<SplitVerb> {
    if rules.separable_particles.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for clause in clauses(slots) {
        let words: Vec<usize> = clause
            .iter()
            .copied()
            .filter(|&i| slots[i].key.is_some())
            .collect();
        let (Some(&particle), true) = (words.last(), words.len() >= 2) else {
            continue;
        };
        let Some(particle_key) = slots[particle].key else {
            continue;
        };
        if !rules.is_separable_particle(particle_key) {
            continue;
        }
        let verb = words[..words.len() - 1].iter().find_map(|&i| {
            let key = slots[i].key?;
            lemmas_of(key)
                .into_iter()
                .map(|lemma| format!("{particle_key}{}", lemma.to_lowercase()))
                .find(|whole| is_verb(whole))
                .map(|whole| (i, whole))
        });
        if let Some((verb, key)) = verb {
            found.push(SplitVerb {
                verb,
                particle,
                key,
            });
        }
    }
    found
}

/// The token indexes of each clause: split at punctuation and at words like "und".
fn clauses(slots: &[Slot]) -> Vec<Vec<usize>> {
    let mut clauses = vec![Vec::new()];
    for (i, slot) in slots.iter().enumerate() {
        let boundary = match slot.key {
            Some(key) => CLAUSE_WORDS.contains(&key),
            None => slot.text.chars().any(|c| CLAUSE_MARKS.contains(c)),
        };
        if boundary {
            clauses.push(Vec::new());
        } else if let Some(last) = clauses.last_mut() {
            last.push(i);
        }
    }
    clauses.retain(|c| !c.is_empty());
    clauses
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::test_rules::builtin;
    use crate::text::tokens::tokenize;

    /// Splits `text` into tokens and finds its verbs with a tiny dictionary.
    fn verbs(text: &str) -> Vec<(String, String, String)> {
        let rules = builtin("de");
        let tokens = tokenize(text, &rules);
        let slots: Vec<Slot> = tokens
            .iter()
            .map(|t| Slot {
                key: t.key.as_deref(),
                text: &t.text,
            })
            .collect();
        let lemmas = |key: &str| -> Vec<String> {
            match key {
                "fängt" => vec!["fangen".into()],
                "kam" => vec!["kommen".into()],
                "sah" => vec!["sehen".into()],
                "hört" => vec!["hören".into()],
                other => vec![other.to_string()],
            }
        };
        let known = |key: &str| matches!(key, "anfangen" | "zurückkommen" | "ansehen" | "aufhören");
        find_split_verbs(&slots, &rules, &lemmas, &known)
            .into_iter()
            .map(|v| {
                (
                    tokens[v.verb].text.clone(),
                    tokens[v.particle].text.clone(),
                    v.key,
                )
            })
            .collect()
    }

    fn found(verb: &str, particle: &str, key: &str) -> (String, String, String) {
        (verb.into(), particle.into(), key.into())
    }

    #[test]
    fn a_particle_at_the_clause_end_joins_its_verb() {
        assert_eq!(
            verbs("Er fängt morgen früh an."),
            [found("fängt", "an", "anfangen")]
        );
        assert_eq!(
            verbs("Sie kam spät zurück, und er sah sie lange an."),
            [
                found("kam", "zurück", "zurückkommen"),
                found("sah", "an", "ansehen")
            ]
        );
    }

    #[test]
    fn a_particle_inside_the_clause_is_a_preposition() {
        assert!(verbs("Er denkt an sie.").is_empty());
        assert!(verbs("Er fängt an der Tür an zu weinen").is_empty());
    }

    #[test]
    fn und_ends_a_clause() {
        assert_eq!(
            verbs("Er hört auf und geht."),
            [found("hört", "auf", "aufhören")]
        );
    }

    #[test]
    fn only_known_verbs_count() {
        assert!(verbs("Er schläft an.").is_empty());
        assert!(verbs("Er fängt an.").len() == 1);
    }

    #[test]
    fn languages_without_particles_find_nothing() {
        let rules = builtin("fr");
        let slots = [
            Slot {
                key: Some("il"),
                text: "il",
            },
            Slot {
                key: Some("an"),
                text: "an",
            },
        ];
        assert!(find_split_verbs(&slots, &rules, &|k| vec![k.into()], &|_| true).is_empty());
    }
}
