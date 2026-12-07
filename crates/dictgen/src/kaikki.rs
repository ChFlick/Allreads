//! Reading kaikki.org's Wiktionary extract: one JSON object per line, one
//! per word and part of speech. Only the fields we use are parsed; serde
//! ignores the rest.

use serde::Deserialize;

use allreads_core::text::LanguageRules;

/// One line of the extract.
#[derive(Debug, Deserialize)]
pub struct KaikkiEntry {
    /// Empty for the raw extracts' redirect lines ({"title", "redirect"}),
    /// which are skipped.
    #[serde(default)]
    pub word: String,
    #[serde(default)]
    pub pos: String,
    #[serde(default)]
    pub lang_code: String,
    #[serde(default)]
    pub senses: Vec<KaikkiSense>,
    #[serde(default)]
    pub sounds: Vec<KaikkiSound>,
    #[serde(default)]
    pub forms: Vec<KaikkiForm>,
    /// Synonyms of the whole entry; senses can have their own too.
    #[serde(default)]
    pub synonyms: Vec<KaikkiWord>,
    /// The headword line, e.g. "Haus n (strong, genitive Hauses, plural Häuser)".
    #[serde(default)]
    pub head_templates: Vec<KaikkiHead>,
}

#[derive(Debug, Deserialize)]
pub struct KaikkiHead {
    #[serde(default)]
    pub expansion: String,
}

#[derive(Debug, Deserialize)]
pub struct KaikkiSense {
    #[serde(default)]
    pub glosses: Vec<String>,
    /// For a form like "lisait": the word it is a form of ("lire").
    #[serde(default)]
    pub form_of: Vec<KaikkiWord>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Labels as the edition writes them ("Figuré", "Félinologie"); only
    /// the non-English editions have them.
    #[serde(default)]
    pub raw_tags: Vec<String>,
    #[serde(default)]
    pub synonyms: Vec<KaikkiWord>,
}

#[derive(Debug, Deserialize)]
pub struct KaikkiWord {
    pub word: String,
}

#[derive(Debug, Deserialize)]
pub struct KaikkiSound {
    pub ipa: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct KaikkiForm {
    pub form: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A headword with its meanings, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headword {
    pub key: String,
    pub word: String,
    pub pos: String,
    pub ipa: String,
    pub glosses: Vec<String>,
    /// Synonyms in the word's own language, entry-wide first, without repeats.
    pub synonyms: Vec<String>,
    /// A noun's gender: "m", "f", "n", or several joined by spaces ("m f"); empty if unknown.
    pub gender: String,
    /// A noun's plural, e.g. "Häuser"; empty if unknown.
    pub plural: String,
}

/// At most this many synonyms are kept per headword; the drawer has little room.
const MAX_SYNONYMS: usize = 8;

/// Where a form link's tags came from. The two sources disagree on purpose:
/// a lemma's table gives one precise reading per cell, while a form's own
/// page gives one lumped reading for all of its cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormSource {
    /// The lemma's table of forms ("rigoler" lists "rigole" once per cell).
    Table,
    /// A sense of the form's own page that says "form of X".
    Sense,
}

/// A form and the dictionary form it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormLink {
    pub key: String,
    pub lemma: String,
    pub pos: String,
    /// Grammatical tags, sorted and space-separated, e.g. "imperfect indicative singular third-person".
    pub tags: String,
    pub source: FormSource,
}

/// Tags that describe Wiktionary's tables rather than the form.
const NOISE_TAGS: [&str; 5] = [
    "form-of",
    "table-tags",
    "inflection-template",
    "multiword-construction",
    "class",
];

/// Turns one extract entry into a headword (if it has meanings of its own,
/// not only "form of X") and its form links: from "form of" senses (lisait → lire) and from the entry's own
/// table of forms (lire → lis, lisait, …).
#[must_use]
pub fn convert(entry: &KaikkiEntry, rules: &LanguageRules) -> (Option<Headword>, Vec<FormLink>) {
    // Keyed like the app keys saved terms, so phrases match: "bon, ben" is `bon ben`.
    let key = rules.term_key(&entry.word);
    if key.is_empty() {
        return (None, Vec::new());
    }
    let mut links = Vec::new();
    let mut glosses = Vec::new();
    // An entry whose every sense is "form of X" becomes form links only.
    let only_forms = entry.senses.iter().all(|s| !s.form_of.is_empty());
    for sense in &entry.senses {
        // Sub-senses repeat their parent first; the last gloss is the specific one.
        if let Some(gloss) = sense
            .glosses
            .last()
            .map(|g| g.trim())
            .filter(|g| !g.is_empty())
        {
            if !glosses.iter().any(|g: &String| g == gloss) {
                glosses.push(gloss.to_string());
            }
        }
        for lemma in &sense.form_of {
            // Spanish "decírselo" is a form of "decir combined with indirect
            // object le/les and direct object lo": the verb is the first part.
            let lemma = lemma
                .word
                .split(" combined with ")
                .next()
                .unwrap_or_default()
                .trim();
            if !lemma.is_empty() && lemma != entry.word {
                links.push(FormLink {
                    key: key.clone(),
                    lemma: lemma.to_string(),
                    pos: entry.pos.clone(),
                    tags: clean_tags(&sense.tags),
                    source: FormSource::Sense,
                });
            }
        }
    }
    for form in &entry.forms {
        let text = form.form.trim();
        let noise = form.tags.iter().any(|t| NOISE_TAGS.contains(&t.as_str()));
        // Tables also hold placeholders and phrases like "avoir + past participle".
        if noise || text == entry.word || text.contains('+') || text.contains(' ') {
            continue;
        }
        let form_key = rules.term_key(text);
        if !form_key.is_empty() {
            links.push(FormLink {
                key: form_key,
                lemma: entry.word.clone(),
                pos: entry.pos.clone(),
                tags: clean_tags(&form.tags),
                source: FormSource::Table,
            });
        }
    }
    let ipa = entry
        .sounds
        .iter()
        .find_map(|s| s.ipa.clone())
        .unwrap_or_default();
    let mut synonyms: Vec<String> = Vec::new();
    let candidates = entry
        .synonyms
        .iter()
        .chain(entry.senses.iter().flat_map(|s| s.synonyms.iter()));
    for synonym in candidates {
        let word = synonym.word.trim();
        // Wiktionary also lists "Thesaurus:…" pages among synonyms.
        if word.is_empty() || word == entry.word || word.contains(':') {
            continue;
        }
        if synonyms.len() < MAX_SYNONYMS && !synonyms.iter().any(|s| s == word) {
            synonyms.push(word.to_string());
        }
    }
    let (gender, plural) = if entry.pos == "noun" {
        (noun_gender(entry), noun_plural(entry))
    } else {
        (String::new(), String::new())
    };
    let headword = (!glosses.is_empty() && !only_forms).then(|| Headword {
        key,
        word: entry.word.clone(),
        pos: entry.pos.clone(),
        ipa,
        glosses,
        synonyms,
        gender,
        plural,
    });
    (headword, links)
}

/// Turns one entry of a Wiktionary edition in the word's own language (the
/// French Wiktionary for a French word) into a headword with definitions,
/// each led by its labels: "(Figuré) Personne très rusée.". Senses that only
/// say "form of X" are left out, and so is an entry with nothing else: the
/// app finds dictionary forms through the English dictionary.
#[must_use]
pub fn definitions(entry: &KaikkiEntry, rules: &LanguageRules) -> Option<Headword> {
    let key = rules.term_key(&entry.word);
    if key.is_empty() {
        return None;
    }
    let mut glosses: Vec<String> = Vec::new();
    for sense in &entry.senses {
        if !sense.form_of.is_empty() || sense.tags.iter().any(|t| t == "form-of") {
            continue;
        }
        // Sub-senses repeat their parent first; the last gloss is the specific one.
        let Some(gloss) = sense
            .glosses
            .last()
            .map(|g| g.trim())
            .filter(|g| !g.is_empty())
        else {
            continue;
        };
        let labels: Vec<&str> = sense
            .raw_tags
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect();
        let gloss = if labels.is_empty() {
            gloss.to_string()
        } else {
            format!("({}) {gloss}", labels.join(", "))
        };
        if !glosses.contains(&gloss) {
            glosses.push(gloss);
        }
    }
    (!glosses.is_empty()).then(|| Headword {
        key,
        word: entry.word.clone(),
        pos: entry.pos.clone(),
        ipa: String::new(),
        glosses,
        synonyms: Vec::new(),
        gender: String::new(),
        plural: String::new(),
    })
}

/// A noun's gender from its headword line: "Haus n (…)" gives "n", "Butter
/// f or m (…)" gives "f m". Only the words between the headword and the
/// first bracket are read, so genders of diminutives in the brackets are not.
fn noun_gender(entry: &KaikkiEntry) -> String {
    let Some(line) = entry.head_templates.first().map(|h| h.expansion.as_str()) else {
        return String::new();
    };
    let Some(rest) = line.strip_prefix(entry.word.as_str()) else {
        return String::new();
    };
    let head = rest.split('(').next().unwrap_or_default();
    let mut genders: Vec<&str> = Vec::new();
    for word in head.split(|c: char| c.is_whitespace() || c == ',') {
        if matches!(word, "m" | "f" | "n") && !genders.contains(&word) {
            genders.push(word);
        }
    }
    genders.join(" ")
}

/// A noun's plural: the first form tagged only "plural" (or "nominative
/// plural"), also when it is spelt like the word (German "die Löffel").
fn noun_plural(entry: &KaikkiEntry) -> String {
    entry
        .forms
        .iter()
        .find(|f| {
            let tags: Vec<&str> = f.tags.iter().map(String::as_str).collect();
            tags == ["plural"] || tags == ["nominative", "plural"]
        })
        .map(|f| f.form.trim().to_string())
        .filter(|p| !p.is_empty() && !p.contains(' ') && !p.contains('+'))
        .unwrap_or_default()
}

/// Tags without the noise, sorted, and joined by spaces.
fn clean_tags(tags: &[String]) -> String {
    let mut kept: Vec<&str> = tags
        .iter()
        .map(String::as_str)
        .filter(|t| !NOISE_TAGS.contains(t))
        .collect();
    kept.sort_unstable();
    kept.dedup();
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noun(json: &str) -> KaikkiEntry {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_noun_has_its_gender_and_plural() {
        let haus = noun(
            r#"{"word": "Haus", "pos": "noun", "lang_code": "de",
                "head_templates": [{"expansion": "Haus n (strong, genitive Hauses, plural Häuser, diminutive Häuschen n)"}],
                "forms": [{"form": "Hauses", "tags": ["genitive"]}, {"form": "Häuser", "tags": ["plural"]}]}"#,
        );
        assert_eq!(noun_gender(&haus), "n");
        assert_eq!(noun_plural(&haus), "Häuser");
        let butter = noun(
            r#"{"word": "Butter", "pos": "noun", "head_templates": [{"expansion": "Butter f or m (genitive Butter)"}],
                "forms": [{"form": "Löffel", "tags": ["nominative", "plural"]}]}"#,
        );
        assert_eq!(noun_gender(&butter), "f m");
        assert_eq!(noun_plural(&butter), "Löffel");
    }

    #[test]
    fn definitions_keep_labels_and_leave_out_forms() {
        let rules = LanguageRules::new(
            &allreads_core::presets::builtin_presets()
                .unwrap()
                .into_iter()
                .find(|p| p.code == "fr")
                .unwrap(),
        )
        .unwrap();
        let chat = noun(
            r#"{"word": "chat", "pos": "noun", "lang_code": "fr", "senses": [
                {"glosses": ["Mammifère carnivore félin."], "raw_tags": ["Félinologie"]},
                {"glosses": ["Félin.", "Individu mâle de cet animal."], "tags": ["especially"]},
                {"glosses": ["Mammifère carnivore félin."], "raw_tags": ["Félinologie"]}]}"#,
        );
        let headword = definitions(&chat, &rules).unwrap();
        assert_eq!(
            headword.glosses,
            [
                "(Félinologie) Mammifère carnivore félin.",
                "Individu mâle de cet animal."
            ]
        );
        let form = noun(
            r#"{"word": "lisait", "pos": "verb", "lang_code": "fr", "tags": ["form-of"], "senses": [
                {"glosses": ["Troisième personne du singulier de l’imparfait de lire."],
                 "tags": ["form-of"], "form_of": [{"word": "lire"}]}]}"#,
        );
        assert_eq!(definitions(&form, &rules), None);
    }

    #[test]
    fn a_verb_with_pronouns_attached_is_a_form_of_the_verb() {
        let rules = LanguageRules::new(
            &allreads_core::presets::builtin_presets()
                .unwrap()
                .into_iter()
                .find(|p| p.code == "es")
                .unwrap(),
        )
        .unwrap();
        let decirselo = noun(
            r#"{"word": "decírselo", "pos": "verb", "lang_code": "es", "senses": [
                {"glosses": ["infinitive of decir combined with indirect object le/les and direct object lo"],
                 "tags": ["form-of", "infinitive"],
                 "form_of": [{"word": "decir combined with indirect object le/les and direct object lo"}]}]}"#,
        );
        let (headword, links) = convert(&decirselo, &rules);
        assert!(headword.is_none());
        assert_eq!(links.len(), 1);
        assert_eq!(
            (links[0].key.as_str(), links[0].lemma.as_str()),
            ("decírselo", "decir")
        );
    }
}
