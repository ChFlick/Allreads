//! Anki cards: the note type per language, and notes built from saved terms.
//!
//! Cards are sentence mining: the front shows the sentence the word was met
//! in, with the word in bold, and Anki reads it aloud with its `{{tts}}` tag.
//! The back has the word, its translation and dictionary form, the sentence's
//! translation, and the source. An optional second card goes from the word to
//! its meaning. Kotlin hands all of this to `AnkiDroid` unchanged.

use std::collections::HashMap;

use crate::db::card::{Card, CardFields};
use crate::db::term::Term;
use crate::db::{Database, DbError};
use crate::presets::LanguagePreset;
use crate::text::phrases::{find_phrases, WordSlot};
use crate::text::tokens::tokenize;
use crate::text::LanguageRules;

/// The note's fields, in order. Kotlin creates the note type with these, and
/// every note's `fields` follow the same order.
pub const FIELDS: [&str; 6] = [
    "Word",
    "Lemma",
    "Translation",
    "Sentence",
    "SentenceTranslation",
    "Source",
];

/// One card template of the note type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardTemplate {
    pub name: String,
    pub front: String,
    pub back: String,
}

/// The note type for one language, e.g. "Allreads (French)".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteType {
    pub name: String,
    pub fields: Vec<String>,
    pub cards: Vec<CardTemplate>,
    pub css: String,
}

/// The note type for `language`: a sentence card, plus a word card if asked.
/// The `{{tts}}` tag needs a fixed locale, which is why there is one note type
/// per language.
/// The field the second version of the note type adds: the sentence's recording.
pub const AUDIO_FIELD: &str = "Audio";

/// The note type version new notes are sent as.
pub const CURRENT_VERSION: u8 = 2;

/// The note type for a language in a version. Version 1 is "Allreads
/// (Language)", where the question speaks with `AnkiDroid`'s own voice;
/// version 2, "Allreads v2 (Language)", adds an Audio field with the
/// sentence's recording, played on the question instead (`AnkiDroid`'s voice
/// only while a card has none). The word card plays it on its answer.
#[must_use]
pub fn note_type_version(
    language: &LanguagePreset,
    include_word_card: bool,
    version: u8,
) -> NoteType {
    let mut note_type = note_type(language, include_word_card);
    if version < 2 {
        return note_type;
    }
    let locale = language.tts_locale.replace('-', "_");
    note_type.name = format!("Allreads v2 ({})", language.name);
    note_type.fields.push(AUDIO_FIELD.to_string());
    note_type.cards[0].front = format!(
        "<div class=\"sentence\">{{{{Sentence}}}}</div>\n\
         {{{{#Audio}}}}{{{{Audio}}}}{{{{/Audio}}}}{{{{^Audio}}}}{{{{tts {locale}:Sentence}}}}{{{{/Audio}}}}"
    );
    if let Some(word) = note_type.cards.get_mut(1) {
        word.back.push_str("\n{{Audio}}");
    }
    note_type
}

#[must_use]
pub fn note_type(language: &LanguagePreset, include_word_card: bool) -> NoteType {
    // Anki writes locales with an underscore: fr_FR, not fr-FR.
    let locale = language.tts_locale.replace('-', "_");
    let back_details = "{{#Lemma}}<div class=\"lemma\">{{Lemma}}</div>{{/Lemma}}\n\
         {{#SentenceTranslation}}<div class=\"sentence-translation\">{{SentenceTranslation}}</div>{{/SentenceTranslation}}\n\
         {{#Source}}<div class=\"source\">{{Source}}</div>{{/Source}}";
    let mut cards = vec![CardTemplate {
        name: "Sentence".into(),
        front: format!(
            "<div class=\"sentence\">{{{{Sentence}}}}</div>\n{{{{tts {locale}:Sentence}}}}"
        ),
        back: format!(
            "{{{{FrontSide}}}}\n<hr id=\"answer\">\n<div class=\"word\">{{{{Word}}}}</div>\n\
             <div class=\"translation\">{{{{Translation}}}}</div>\n{back_details}"
        ),
    }];
    if include_word_card {
        cards.push(CardTemplate {
            name: "Word".into(),
            front: format!("<div class=\"word\">{{{{Word}}}}</div>\n{{{{tts {locale}:Word}}}}"),
            back: format!(
                "{{{{FrontSide}}}}\n<hr id=\"answer\">\n<div class=\"translation\">{{{{Translation}}}}</div>\n\
                 <div class=\"sentence\">{{{{Sentence}}}}</div>\n{back_details}"
            ),
        });
    }
    NoteType {
        name: format!("Allreads ({})", language.name),
        fields: FIELDS.iter().map(|f| (*f).to_string()).collect(),
        cards,
        css: CSS.to_string(),
    }
}

const CSS: &str = ".card { font-family: Georgia, serif; font-size: 22px; line-height: 1.5; \
text-align: center; color: #1b1b1b; background: #fdfcf9; }
.sentence b { color: #b25e00; }
.word { font-size: 26px; font-weight: bold; margin-top: 8px; }
.translation { font-size: 20px; margin-top: 4px; }
.lemma { color: #666; font-size: 16px; }
.lemma summary { cursor: pointer; }
.sentence-translation { color: #555; font-style: italic; margin-top: 12px; }
.source { color: #999; font-size: 13px; margin-top: 16px; }
.nightMode.card, .night_mode .card { color: #eee; background: #1e1e1e; }
.nightMode .sentence b, .night_mode .sentence b { color: #ffb74d; }
.nightMode .lemma, .nightMode .sentence-translation { color: #bbb; }
";

/// A note ready for `AnkiDroid`: add it when `note_id` is `None`, else update
/// that note's fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnkiNote {
    pub term_id: i64,
    /// The card the note is made from.
    pub card_id: i64,
    /// Pass back to `record_anki_push`.
    pub queue_id: i64,
    pub language_code: String,
    pub note_id: Option<i64>,
    /// In [`FIELDS`] order (and [`AUDIO_FIELD`] last for version 2); text is HTML-escaped.
    pub fields: Vec<String>,
    pub tags: Vec<String>,
    /// The note type version this note goes as: the one it was sent as
    /// before, or [`CURRENT_VERSION`] for a new note.
    pub version: u8,
    /// The sentence as plain text, for the recording.
    pub audio_text: String,
    /// A version 2 note whose card has no recording yet but has a sentence.
    pub needs_audio: bool,
}

/// Builds a note for a term from one of its cards. The word is found in the
/// card's sentence by tokenizing and matching term keys, so case and apostrophe
/// style do not matter. A card without a sentence uses the word itself, so the
/// note still exists.
#[must_use]
pub fn build_note(
    term: &Term,
    card: &Card,
    rules: &LanguageRules,
    queue_id: i64,
    note_id: Option<i64>,
    lemma_field: Option<String>,
    lemmas: &LemmaLookup<'_>,
) -> AnkiNote {
    let fields: &CardFields = &card.fields;
    // A card made from a form ("lisait" on "lire") shows and marks the form.
    let form = fields.form.trim();
    let shown = if form.is_empty() {
        term.display_text.as_str()
    } else {
        form
    };
    let key = if form.is_empty() {
        term.text.clone()
    } else {
        rules.term_key(form)
    };
    let sentence = if fields.sentence.trim().is_empty() {
        format!("<b>{}</b>", escape_html(shown))
    } else {
        bold_word(&fields.sentence, &key, rules, lemmas)
    };
    let source = match (fields.source_book.trim(), fields.source_chapter.trim()) {
        ("", _) => String::new(),
        (book, "") => book.to_string(),
        (book, chapter) => format!("{book} — {chapter}"),
    };
    let mut tags = vec!["allreads".to_string(), term.language_code.clone()];
    if let Some(tag) = book_tag(&fields.source_book) {
        tags.push(tag);
    }
    AnkiNote {
        term_id: term.id,
        card_id: card.id,
        queue_id,
        language_code: term.language_code.clone(),
        note_id,
        fields: vec![
            escape_html(shown),
            lemma_field.unwrap_or_else(|| escape_html(term.lemma.as_deref().unwrap_or(""))),
            escape_html(&fields.meaning),
            sentence,
            escape_html(&fields.sentence_translation),
            escape_html(&source),
        ],
        tags,
        version: 1,
        audio_text: fields.sentence.trim().to_string(),
        needs_audio: false,
    }
}

/// A card's form and its base form, for describing the form on the note:
/// "lisait" of "lire", from a family card or from a form saved on its own
/// with its dictionary form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormOnCard {
    pub language_code: String,
    /// The form's term key ("lisait").
    pub form_key: String,
    /// The base form as written ("lire").
    pub base: String,
}

/// The form and base form of a card, if its word is met as a form: a card
/// made from a form of its word, or a word saved with another dictionary form.
fn form_on_card(term: &Term, card: &Card, rules: &LanguageRules) -> Option<FormOnCard> {
    let form = card.fields.form.trim();
    if !form.is_empty() {
        let form_key = rules.term_key(form);
        return (form_key != term.text).then(|| FormOnCard {
            language_code: term.language_code.clone(),
            form_key,
            base: term.display_text.clone(),
        });
    }
    let lemma = term
        .lemma
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())?;
    (rules.term_key(lemma) != term.text).then(|| FormOnCard {
        language_code: term.language_code.clone(),
        form_key: term.text.clone(),
        base: lemma.to_string(),
    })
}

/// The Lemma field for a form: its grammar ("imperfect indicative, 3rd
/// sg."), with the base form hidden until tapped, so the learner can guess it
/// first. Without the grammar the tap just says "Base form".
#[must_use]
pub fn form_field(readings: &str, base: &str) -> String {
    let summary = if readings.trim().is_empty() {
        "Base form".to_string()
    } else {
        escape_html(readings.trim())
    };
    format!(
        "<details class=\"base\"><summary>{summary}</summary><b>{}</b></details>",
        escape_html(base)
    )
}

/// Where the term stands among `tokens` (see [`whole_tokens`]), and for a
/// separable verb not found whole ("anfangen" in "Er fängt morgen an"), its
/// two parts: the particle at the clause end, and the word whose dictionary
/// form (from `lemmas`, the offline dictionary) makes the verb with it. Without
/// a dictionary answer, a word that starts like the verb counts ("fängt" for
/// "fangen"); failing that, the particle alone is marked.
fn marked_tokens_with(
    tokens: &[crate::text::tokens::Token],
    key: &str,
    rules: Option<&LanguageRules>,
    lemmas: &LemmaLookup<'_>,
) -> Vec<(usize, usize)> {
    let spans = whole_tokens(tokens, key);
    let Some(rules) = rules.filter(|_| spans.is_empty()) else {
        return spans;
    };
    let slots: Vec<crate::text::separable::Slot> = tokens
        .iter()
        .map(|t| crate::text::separable::Slot {
            key: t.key.as_deref(),
            text: &t.text,
        })
        .collect();
    let stem = |word: &str| -> String {
        word.chars()
            .map(|c| match c {
                'ä' => 'a',
                'ö' => 'o',
                'ü' => 'u',
                other => other,
            })
            .take(3)
            .collect()
    };
    let lemmas_of = |word: &str| -> Vec<String> {
        let mut found = lemmas(word);
        found.extend(
            rules
                .separable_particles
                .iter()
                .filter_map(|p| key.strip_prefix(p.as_str()))
                .filter(|verb| verb.chars().count() >= 3 && stem(verb) == stem(word))
                .map(str::to_string),
        );
        found
    };
    let found: Vec<(usize, usize)> =
        crate::text::separable::find_split_verbs(&slots, rules, &lemmas_of, &|whole| whole == key)
            .into_iter()
            .flat_map(|v| [(v.verb, v.verb), (v.particle, v.particle)])
            .collect();
    if !found.is_empty() {
        return found;
    }
    // The verb part was not recognised: mark the clause-final particle at least.
    let any_verb = |word: &str| -> Vec<String> { vec![word.to_string()] };
    crate::text::separable::find_split_verbs(&slots, rules, &any_verb, &|whole| {
        rules
            .separable_particles
            .iter()
            .any(|p| whole.starts_with(p.as_str()) && key.starts_with(p.as_str()))
    })
    .into_iter()
    .filter(|v| {
        tokens[v.particle]
            .key
            .as_deref()
            .is_some_and(|p| key.starts_with(p))
    })
    .map(|v| (v.particle, v.particle))
    .collect()
}

/// Finds a word's dictionary forms by term key ("kam" → "kommen"), from the
/// offline dictionary; an empty list when there is none.
pub type LemmaLookup<'a> = dyn Fn(&str) -> Vec<String> + 'a;

/// No dictionary at hand.
/// A word's dictionary forms by language code: (word key, language code).
pub type LanguageLemmas<'a> = dyn Fn(&str, &str) -> Vec<String> + 'a;

fn no_lemmas(_: &str) -> Vec<String> {
    Vec::new()
}

/// The `(first, last)` token indexes of every occurrence of the term in
/// `tokens`: a word whose key is `key`, or the run of words a phrase key matches.
fn whole_tokens(tokens: &[crate::text::tokens::Token], key: &str) -> Vec<(usize, usize)> {
    let slots: Vec<WordSlot> = tokens
        .iter()
        .map(|t| WordSlot {
            key: t.key.as_deref(),
            sentence: 0,
        })
        .collect();
    let mut spans: Vec<(usize, usize)> = find_phrases(&slots, &|k| k == key)
        .into_iter()
        .map(|span| (span.first, span.last))
        .collect();
    spans.extend(
        tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| t.key.as_deref() == Some(key))
            .map(|(i, _)| (i, i)),
    );
    spans
}

/// The sentence, HTML-escaped, with every occurrence of the term in bold: a
/// word whose key is `key`, or the run of words a phrase key matches.
fn bold_word(sentence: &str, key: &str, rules: &LanguageRules, lemmas: &LemmaLookup<'_>) -> String {
    let tokens = tokenize(sentence, rules);
    let spans = marked_tokens_with(&tokens, key, Some(rules), lemmas);
    let mut html = String::with_capacity(sentence.len() + 7);
    for (i, token) in tokens.iter().enumerate() {
        if spans.iter().any(|&(first, _)| first == i) {
            html.push_str("<b>");
        }
        html.push_str(&escape_html(&token.text));
        if spans.iter().any(|&(_, last)| last == i) {
            html.push_str("</b>");
        }
    }
    html
}

/// Where the word (or phrase) `text` stands in `sentence`, as the Anki card
/// marks it: each occurrence as a `(start, end)` range in UTF-16 code units,
/// the units Kotlin and Swift strings count in. Matched by term key, so "l'"
/// or "Coq" at a sentence start are found and "a" is not found inside "La".
#[must_use]
pub fn word_spans(sentence: &str, text: &str, rules: &LanguageRules) -> Vec<(usize, usize)> {
    word_spans_with(sentence, text, rules, &no_lemmas)
}

/// [`word_spans`], with the offline dictionary's forms for finding a split
/// verb's parts ("kam … zurück" of "zurückkommen").
#[must_use]
pub fn word_spans_with(
    sentence: &str,
    text: &str,
    rules: &LanguageRules,
    lemmas: &LemmaLookup<'_>,
) -> Vec<(usize, usize)> {
    let key = rules.term_key(text);
    if key.is_empty() {
        return Vec::new();
    }
    let tokens = tokenize(sentence, rules);
    // Where each token starts, in UTF-16 units; the tokens cover the sentence.
    let mut starts = Vec::with_capacity(tokens.len() + 1);
    let mut at = 0;
    for token in &tokens {
        starts.push(at);
        at += token.text.encode_utf16().count();
    }
    starts.push(at);
    let mut spans: Vec<(usize, usize)> = marked_tokens_with(&tokens, &key, Some(rules), lemmas)
        .into_iter()
        .map(|(first, last)| (starts[first], starts[last + 1]))
        .collect();
    spans.sort_unstable();
    spans.dedup();
    spans
}

/// A tag for the book: lower case, words joined by `_`, at most 40 characters.
/// Anki tags cannot contain spaces.
fn book_tag(book: &str) -> Option<String> {
    let words: Vec<String> = book
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let tag: String = words.join("_").chars().take(40).collect();
    let tag = tag.trim_end_matches('_').to_string();
    (!tag.is_empty()).then_some(tag)
}

/// Escapes the characters HTML gives meaning to.
fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

/// The notes for every card waiting in the Anki queue, oldest first. Cards
/// whose language cannot be loaded are left queued and skipped, so one bad
/// language never blocks the rest.
///
/// # Errors
/// Returns a database error if a statement fails.
pub fn pending_notes(
    db: &Database,
    describe: &dyn Fn(&FormOnCard) -> Option<String>,
) -> Result<Vec<AnkiNote>, DbError> {
    pending_notes_with_dictionary(db, describe, &|_, _| None, &|_, _| Vec::new())
}

/// Finds a noun's gender and plural: word as written, language code.
pub type NounLookup<'a> = dyn Fn(&str, &str) -> Option<(String, String)> + 'a;

/// [`pending_notes`], with the offline dictionary: each noun's gender and
/// plural from `noun` (word as written, language code), so its Word field
/// reads "das Haus · die Häuser" (a card made from a form keeps the form),
/// and words' dictionary forms from `lemmas`, so a split verb's parts are
/// bold ("kam … zurück").
///
/// # Errors
/// Returns a database error if reading the queue fails.
pub fn pending_notes_with_dictionary(
    db: &Database,
    describe: &dyn Fn(&FormOnCard) -> Option<String>,
    noun: &NounLookup<'_>,
    lemmas: &LanguageLemmas<'_>,
) -> Result<Vec<AnkiNote>, DbError> {
    // `None` marks a language that could not be loaded.
    let mut rules: HashMap<String, Option<LanguageRules>> = HashMap::new();
    let mut notes = Vec::new();
    for queued in db.anki_queue()? {
        let Some(card) = db.card(queued.card_id)? else {
            // Deleting a card also clears its queue entry, so this is only a safeguard.
            continue;
        };
        let Some(term) = db.term(card.term_id)? else {
            continue;
        };
        if !rules.contains_key(&term.language_code) {
            let compiled = db
                .language(&term.language_code)?
                .and_then(|language| LanguageRules::new(&language).ok());
            rules.insert(term.language_code.clone(), compiled);
        }
        let Some(term_rules) = &rules[&term.language_code] else {
            continue;
        };
        let link = db.anki_link(card.id)?;
        let lemma_field = form_on_card(&term, &card, term_rules).and_then(|form| describe(&form));
        let mut note = build_note(
            &term,
            &card,
            term_rules,
            queued.queue_id,
            link.as_ref().map(|link| link.note_id),
            lemma_field,
            &|word: &str| lemmas(word, &term.language_code),
        );
        if card.fields.form.trim().is_empty() {
            let word = term.display_text.trim();
            if let Some(line) = noun(word, &term.language_code).and_then(|(gender, plural)| {
                crate::nouns::noun_line(word, &gender, &plural, &term.language_code)
            }) {
                note.fields[0] = escape_html(&line);
            }
        }
        // A note keeps the note type it was sent as; new notes go as the current one.
        let version = link.map_or(CURRENT_VERSION, |link| link.version);
        if version >= 2 {
            let audio = db.card_audio(card.id)?;
            note.needs_audio = audio.is_empty() && !note.audio_text.is_empty();
            note.fields.push(if audio == crate::db::anki::NO_AUDIO {
                String::new()
            } else {
                audio
            });
        }
        note.version = version;
        notes.push(note);
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::card::CardAnki;
    use crate::db::term::{NewTerm, Status};
    use crate::db::tests_support::french_db;
    use crate::text::test_rules::builtin;

    fn french_preset() -> LanguagePreset {
        crate::presets::builtin_presets()
            .unwrap()
            .into_iter()
            .find(|p| p.code == "fr")
            .unwrap()
    }

    /// A database with the built-in French preset, which splits `l’`.
    fn db() -> Database {
        let db = french_db();
        db.upsert_language(&french_preset()).unwrap();
        db
    }

    fn save(db: &Database, text: &str, status: Status, sentence: &str) -> i64 {
        db.save_term(&NewTerm {
            language_code: "fr".into(),
            text: text.into(),
            lemma: None,
            status,
            translation: "man".into(),
            parent_id: None,
            first_card: Some(CardFields {
                meaning: "man".into(),
                sentence: sentence.into(),
                sentence_translation: "The man stopped.".into(),
                source_book: "Le Comte de Monte-Cristo".into(),
                source_chapter: "Chapitre I".into(),
                ..CardFields::default()
            }),
        })
        .unwrap()
    }

    #[test]
    fn a_card_made_from_a_form_teaches_the_form() {
        let db = db();
        let lire = db
            .save_term(&NewTerm {
                language_code: "fr".into(),
                text: "lire".into(),
                lemma: None,
                status: Status::Learning(2),
                translation: "to read".into(),
                parent_id: None,
                first_card: None,
            })
            .unwrap();
        db.add_card(
            lire,
            &CardFields {
                meaning: "was reading".into(),
                sentence: "Elle lisait chaque papier.".into(),
                form: "lisait".into(),
                ..CardFields::default()
            },
        )
        .unwrap();
        let described = |form: &FormOnCard| {
            assert_eq!(
                (form.form_key.as_str(), form.base.as_str()),
                ("lisait", "lire")
            );
            Some(form_field("imperfect indicative, 3rd sg.", &form.base))
        };
        let note = pending_notes(&db, &described).unwrap().remove(0);
        assert_eq!(note.fields[0], "lisait");
        assert_eq!(note.fields[3], "Elle <b>lisait</b> chaque papier.");
        assert_eq!(
            note.fields[1],
            "<details class=\"base\"><summary>imperfect indicative, 3rd sg.</summary><b>lire</b></details>"
        );
        // A word that is its own base form has nothing to describe.
        assert_eq!(
            form_field("", "lire"),
            "<details class=\"base\"><summary>Base form</summary><b>lire</b></details>"
        );
    }

    #[test]
    fn the_note_type_has_six_fields_and_a_spoken_sentence_card() {
        let note_type = note_type(&french_preset(), false);
        assert_eq!(note_type.name, "Allreads (French)");
        assert_eq!(note_type.fields, FIELDS);
        assert_eq!(note_type.cards.len(), 1);
        assert!(note_type.cards[0].front.contains("{{Sentence}}"));
        assert!(note_type.cards[0].front.contains("{{tts fr_FR:Sentence}}"));
        assert!(note_type.cards[0].back.contains("{{FrontSide}}"));
    }

    #[test]
    fn the_word_card_is_optional() {
        let note_type = note_type(&french_preset(), true);
        let names: Vec<&str> = note_type.cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Sentence", "Word"]);
        assert!(note_type.cards[1].front.contains("{{tts fr_FR:Word}}"));
    }

    #[test]
    fn a_split_verb_is_bold_in_both_parts() {
        let rules = builtin("de");
        assert_eq!(
            bold_word("Er fängt morgen an.", "anfangen", &rules, &no_lemmas),
            "Er <b>fängt</b> morgen <b>an</b>."
        );
        assert_eq!(
            bold_word("Er fängt an.", "aufhören", &rules, &no_lemmas),
            "Er fängt an."
        );
        // A strong verb, found through the dictionary's forms.
        let kommen = |word: &str| -> Vec<String> {
            if word == "kam" {
                vec!["kommen".into()]
            } else {
                Vec::new()
            }
        };
        assert_eq!(
            bold_word("Sie kam spät zurück.", "zurückkommen", &rules, &kommen),
            "Sie <b>kam</b> spät <b>zurück</b>."
        );
        // Without the dictionary, the particle at least.
        assert_eq!(
            bold_word("Sie kam spät zurück.", "zurückkommen", &rules, &no_lemmas),
            "Sie kam spät <b>zurück</b>."
        );
    }

    #[test]
    fn a_noun_goes_with_its_article() {
        let db = db();
        save(&db, "cheval", Status::Learning(2), "Le cheval court.");
        let notes = pending_notes_with_dictionary(
            &db,
            &|_| None,
            &|word, _| (word == "cheval").then(|| ("m".to_string(), "chevaux".to_string())),
            &|_, _| Vec::new(),
        )
        .unwrap();
        assert_eq!(notes[0].fields[0], "le cheval · les chevaux");
        let plain = pending_notes(&db, &|_| None).unwrap();
        assert_eq!(plain[0].fields[0], "cheval");
    }

    #[test]
    fn a_note_bolds_the_word_whatever_its_case_or_apostrophe() {
        let db = db();
        let id = save(
            &db,
            "homme",
            Status::Learning(2),
            "L’Homme s’arrêta, puis un homme rit.",
        );
        let notes = pending_notes(&db, &|_| None).unwrap();
        assert_eq!(notes.len(), 1);
        let note = &notes[0];
        assert_eq!(note.term_id, id);
        assert_eq!(note.note_id, None);
        assert_eq!(
            note.fields[3],
            "L’<b>Homme</b> s’arrêta, puis un <b>homme</b> rit."
        );
        assert_eq!(note.fields[5], "Le Comte de Monte-Cristo — Chapitre I");
        assert_eq!(note.tags, ["allreads", "fr", "le_comte_de_monte_cristo"]);
    }

    #[test]
    fn note_snapshot() {
        let db = db();
        save(&db, "lit", Status::Learning(1), "Il lit un livre.");
        let note = pending_notes(&db, &|_| None).unwrap().remove(0);
        insta::assert_debug_snapshot!((note.fields, note.tags));
    }

    #[test]
    fn html_in_the_text_is_escaped() {
        let term = Term {
            id: 1,
            language_code: "fr".into(),
            text: "chat".into(),
            display_text: "chat".into(),
            lemma: Some("<chat>".into()),
            status: Status::Learning(1),
            translation: "cat & \"kitty\"".into(),
            parent_id: None,
            imported_from: String::new(),
        };
        let fields = CardFields {
            meaning: "cat & \"kitty\"".into(),
            sentence: "Le chat <i>dort</i>.".into(),
            ..CardFields::default()
        };
        let card = Card {
            id: 9,
            term_id: 1,
            fields,
            anki: CardAnki::default(),
        };
        let note = build_note(&term, &card, &builtin("fr"), 1, Some(9), None, &no_lemmas);
        assert_eq!(note.fields[1], "&lt;chat&gt;");
        assert_eq!(note.fields[2], "cat &amp; &quot;kitty&quot;");
        assert_eq!(note.fields[3], "Le <b>chat</b> &lt;i&gt;dort&lt;/i&gt;.");
        assert_eq!(note.note_id, Some(9));
    }

    #[test]
    fn a_word_saved_without_a_sentence_still_gets_a_card() {
        let term = Term {
            id: 1,
            language_code: "fr".into(),
            text: "chat".into(),
            display_text: "Chat".into(),
            lemma: None,
            status: Status::Learning(1),
            translation: "cat".into(),
            parent_id: None,
            imported_from: String::new(),
        };
        let card = Card {
            id: 1,
            term_id: 1,
            fields: CardFields::default(),
            anki: CardAnki::default(),
        };
        let note = build_note(&term, &card, &builtin("fr"), 1, None, None, &no_lemmas);
        assert_eq!(note.fields[3], "<b>Chat</b>");
        assert_eq!(note.fields[5], "");
        assert_eq!(note.tags, ["allreads", "fr"]);
    }

    #[test]
    fn version_two_adds_the_audio_field_and_plays_it_on_the_question() {
        let v2 = note_type_version(&french_preset(), true, 2);
        assert_eq!(v2.name, "Allreads v2 (French)");
        assert_eq!(v2.fields.last().map(String::as_str), Some(AUDIO_FIELD));
        assert_eq!(v2.fields.len(), FIELDS.len() + 1);
        let front = &v2.cards[0].front;
        assert!(front.contains("{{#Audio}}{{Audio}}{{/Audio}}"), "{front}");
        assert!(
            front.contains("{{^Audio}}{{tts fr_FR:Sentence}}{{/Audio}}"),
            "{front}"
        );
        assert!(v2.cards[1].back.contains("{{Audio}}"));
        assert_eq!(
            note_type_version(&french_preset(), true, 1),
            note_type(&french_preset(), true)
        );
    }

    #[test]
    fn a_new_note_waits_for_its_recording_which_then_never_changes() {
        let db = db();
        let id = save(&db, "homme", Status::Learning(2), "Un homme.");
        let note = pending_notes(&db, &|_| None).unwrap().remove(0);
        assert_eq!(note.version, CURRENT_VERSION);
        assert_eq!(note.fields.len(), FIELDS.len() + 1);
        assert_eq!(note.fields[6], "");
        assert_eq!(note.audio_text, "Un homme.");
        assert!(note.needs_audio);
        assert_eq!(db.cards_waiting_for_audio().unwrap(), 1);

        let card = db.cards_for_term(id).unwrap()[0].id;
        db.set_card_audio(card, "[sound:allreads-1.mp3]").unwrap();
        db.record_anki_push(card, note.queue_id, 1001, 7, 2)
            .unwrap();
        // An edit sends the note again, with the same recording.
        let mut fields = db.card(card).unwrap().unwrap().fields;
        fields.sentence = "Un autre homme.".into();
        db.update_card(card, &fields).unwrap();
        let again = pending_notes(&db, &|_| None).unwrap().remove(0);
        assert_eq!(again.version, 2);
        assert_eq!(again.fields[6], "[sound:allreads-1.mp3]");
        assert!(!again.needs_audio);
    }

    #[test]
    fn a_note_sent_as_version_one_stays_version_one() {
        let db = db();
        let id = save(&db, "homme", Status::Learning(2), "Un homme.");
        let queue_id = pending_notes(&db, &|_| None).unwrap()[0].queue_id;
        let card = db.cards_for_term(id).unwrap()[0].id;
        db.record_anki_push(card, queue_id, 1001, 7, 1).unwrap();
        db.queue_for_anki(card).unwrap();
        let note = pending_notes(&db, &|_| None).unwrap().remove(0);
        assert_eq!(note.version, 1);
        assert_eq!(note.fields.len(), FIELDS.len());
        assert!(!note.needs_audio);
    }

    #[test]
    fn waiting_cards_can_go_without_audio() {
        let db = db();
        save(&db, "homme", Status::Learning(2), "Un homme.");
        db.send_waiting_without_audio().unwrap();
        let note = pending_notes(&db, &|_| None).unwrap().remove(0);
        assert!(!note.needs_audio);
        assert_eq!(note.fields[6], "");
        assert_eq!(db.cards_waiting_for_audio().unwrap(), 0);
    }

    #[test]
    fn recreating_forgets_the_notes_and_queues_their_cards_as_new_ones() {
        let db = db();
        let id = save(&db, "homme", Status::Learning(2), "Un homme.");
        let note = pending_notes(&db, &|_| None).unwrap().remove(0);
        let card = db.cards_for_term(id).unwrap()[0].id;
        db.set_card_audio(card, "[sound:old.mp3]").unwrap();
        db.record_anki_push(card, note.queue_id, 1001, 7, 1)
            .unwrap();
        assert!(pending_notes(&db, &|_| None).unwrap().is_empty());

        assert_eq!(db.recreate_anki_notes().unwrap(), [1001]);
        let again = pending_notes(&db, &|_| None).unwrap().remove(0);
        assert_eq!(again.note_id, None);
        assert_eq!(again.version, 2);
        assert!(again.needs_audio);
        assert_eq!(db.anki_link(card).unwrap(), None);
    }

    #[test]
    fn a_pushed_note_leaves_the_queue_and_is_updated_next_time() {
        let db = db();
        let id = save(&db, "homme", Status::Learning(2), "Un homme.");
        let queue_id = pending_notes(&db, &|_| None).unwrap()[0].queue_id;
        let card = db.cards_for_term(id).unwrap()[0].id;
        db.record_anki_push(card, queue_id, 1001, 7, 1).unwrap();
        assert!(pending_notes(&db, &|_| None).unwrap().is_empty());
        // Editing the card queues it again, now as an update of note 1001.
        let mut fields = db.card(card).unwrap().unwrap().fields;
        fields.notes = "edited".into();
        db.update_card(card, &fields).unwrap();
        assert_eq!(
            pending_notes(&db, &|_| None).unwrap()[0].note_id,
            Some(1001)
        );
    }

    #[test]
    fn a_phrase_is_bold_as_a_whole() {
        let rules = builtin("fr");
        assert_eq!(
            bold_word(
                "D’un Coq et d’une Pierre précieuse.",
                "pierre précieuse",
                &rules,
                &no_lemmas
            ),
            "D’un Coq et d’une <b>Pierre précieuse</b>."
        );
        assert_eq!(
            bold_word("Un chat, un chat.", "chat", &rules, &no_lemmas),
            "Un <b>chat</b>, un <b>chat</b>."
        );
    }

    #[test]
    fn a_word_is_found_by_its_key_not_inside_another() {
        let rules = builtin("fr");
        // "a" is the verb, not the "a" inside "La".
        assert_eq!(
            word_spans("La maison a deux portes.", "a", &rules),
            [(10, 11)]
        );
        // Any case; offsets in UTF-16 units ("é" is one unit).
        assert_eq!(
            word_spans("Été comme hiver, l'été passe.", "été", &rules),
            [(0, 3), (19, 22)]
        );
        assert!(word_spans("Il dort.", "chat", &rules).is_empty());
    }

    #[test]
    fn book_tags_are_tidy() {
        assert_eq!(
            book_tag("  L'Étranger (Camus) ").as_deref(),
            Some("l_étranger_camus")
        );
        assert_eq!(book_tag("???"), None);
        assert_eq!(book_tag(&"a ".repeat(40)).unwrap().len(), 39);
    }
}
