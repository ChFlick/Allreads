//! The form a word is saved and translated in: "Coq" at the start of a
//! sentence is the common word "coq", while "Pierre" the name stays "Pierre".

use super::WordKinds;
use crate::text::capitalises_nouns;

/// The form of `text` to save and to send to a translator.
///
/// A capitalised word is lower-cased when the dictionary (`kinds`) knows it as
/// a common word, so "Coq" at a sentence start becomes "coq" and DeepL does
/// not read it as a name.
///
/// In a language that capitalises every noun, only a word the dictionary
/// writes small everywhere is lower-cased: "Gehen" at a sentence start
/// becomes "gehen", while "Haus", "Essen" (also a noun) and "Berlin" stay.
///
/// It stays as written when:
/// - the dictionary knows it only as a name ("Paris"), or does not know it,
/// - there is no dictionary (`kinds` is `None`).
#[must_use]
pub fn common_form(text: &str, kinds: Option<&WordKinds>, language_code: &str) -> String {
    let lower = text.to_lowercase();
    let lower_it = lower != text
        && kinds.is_some_and(|kinds| {
            kinds.is_common() && !(capitalises_nouns(language_code) && kinds.capitalised)
        });
    if lower_it {
        lower
    } else {
        text.to_string()
    }
}

/// [`common_form`], for a word met in `sentence`: in a language that
/// capitalises nouns, a capital inside a sentence marks a noun or a name
/// ("das Lesen"), so only a word at the sentence start is lower-cased.
#[must_use]
pub fn common_form_in(
    text: &str,
    kinds: Option<&WordKinds>,
    language_code: &str,
    sentence: Option<&str>,
) -> String {
    let inside = sentence.is_some_and(|sentence| {
        let start = sentence.trim_start_matches(|c: char| !c.is_alphanumeric());
        !start.is_empty() && !start.starts_with(text)
    });
    if capitalises_nouns(language_code) && inside {
        text.to_string()
    } else {
        common_form(text, kinds, language_code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(parts: &[&str], lemmas: &[&str]) -> WordKinds {
        WordKinds {
            parts_of_speech: parts.iter().map(|p| (*p).to_string()).collect(),
            lemmas: lemmas.iter().map(|l| (*l).to_string()).collect(),
            dictionary_form: None,
            capitalised: false,
        }
    }

    #[test]
    fn a_capitalised_common_word_is_lower_cased() {
        assert_eq!(
            common_form("Coq", Some(&kinds(&["noun"], &[])), "fr"),
            "coq"
        );
        // A name that is also a common word: "Pierre" / "pierre" (stone).
        assert_eq!(
            common_form("Pierre", Some(&kinds(&["name", "noun"], &[])), "fr"),
            "pierre"
        );
        // A form of a common word.
        assert_eq!(
            common_form("Lisait", Some(&kinds(&[], &["lire"])), "fr"),
            "lisait"
        );
        assert_eq!(
            common_form("Pierre précieuse", Some(&kinds(&["noun"], &[])), "fr"),
            "pierre précieuse"
        );
    }

    #[test]
    fn a_german_word_written_small_everywhere_is_lower_cased() {
        assert_eq!(
            common_form("Gehen", Some(&kinds(&["verb"], &[])), "de"),
            "gehen"
        );
        assert_eq!(
            common_form("Ging", Some(&kinds(&[], &["gehen"])), "de"),
            "ging"
        );
    }

    #[test]
    fn names_unknown_words_and_german_nouns_stay_as_written() {
        assert_eq!(
            common_form("Paris", Some(&kinds(&["name"], &[])), "fr"),
            "Paris"
        );
        assert_eq!(
            common_form("Gregor", Some(&WordKinds::default()), "de"),
            "Gregor"
        );
        assert_eq!(common_form("Coq", None, "fr"), "Coq");
        let capitalised = |parts: &[&str], lemmas: &[&str]| WordKinds {
            capitalised: true,
            ..kinds(parts, lemmas)
        };
        assert_eq!(
            common_form("Haus", Some(&capitalised(&["noun"], &[])), "de"),
            "Haus"
        );
        // "Essen" is a noun and "essen" a verb: as written.
        assert_eq!(
            common_form("Essen", Some(&capitalised(&["verb", "noun"], &[])), "de"),
            "Essen"
        );
        assert_eq!(
            common_form("chat", Some(&kinds(&["noun"], &[])), "fr"),
            "chat"
        );
    }

    #[test]
    fn a_german_capital_inside_a_sentence_stays() {
        let verb = WordKinds {
            parts_of_speech: vec!["verb".into()],
            ..WordKinds::default()
        };
        assert_eq!(
            common_form_in(
                "Lesen",
                Some(&verb),
                "de",
                Some("Das Lesen fällt ihm schwer.")
            ),
            "Lesen"
        );
        assert_eq!(
            common_form_in("Lesen", Some(&verb), "de", Some("„Lesen wir weiter!“")),
            "lesen"
        );
        assert_eq!(common_form_in("Lesen", Some(&verb), "de", None), "lesen");
    }
}
