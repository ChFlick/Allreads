//! Readable grammar for a word form: Wiktionary's tags ("first-person
//! indicative present singular subjunctive third-person") as a reader would
//! write them ("present indicative & subjunctive, 1st/3rd sg.").

/// Moods, in the order they are written.
const MOODS: [&str; 7] = [
    "indicative",
    "subjunctive",
    "conditional",
    "imperative",
    "infinitive",
    "participle",
    "gerund",
];

/// Tenses and aspects, in the order they are written ("past historic").
const TENSES: [&str; 9] = [
    "present",
    "imperfect",
    "past",
    "historic",
    "future",
    "perfect",
    "pluperfect",
    "anterior",
    "preterite",
];

const PERSONS: [(&str, &str); 3] = [
    ("first-person", "1st"),
    ("second-person", "2nd"),
    ("third-person", "3rd"),
];

const NUMBERS: [(&str, &str); 2] = [("singular", "sg."), ("plural", "pl.")];

const GENDERS: [(&str, &str); 3] = [
    ("masculine", "masc."),
    ("feminine", "fem."),
    ("neuter", "neut."),
];

/// Formats a form's readings (separated by "; ", each a set of tags) for
/// the word drawer: "present indicative & subjunctive, 1st/3rd sg. ·
/// imperative, 2nd sg.". Tags it does not know are kept at the end.
#[must_use]
pub fn describe_readings(tags: &str) -> String {
    tags.split(';')
        .map(describe_reading)
        .filter(|reading| !reading.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn describe_reading(reading: &str) -> String {
    let tags: Vec<&str> = reading.split_whitespace().collect();
    let has = |tag: &str| tags.contains(&tag);

    let tenses: Vec<&str> = TENSES.iter().copied().filter(|t| has(t)).collect();
    let moods: Vec<&str> = MOODS.iter().copied().filter(|m| has(m)).collect();
    let mut head: Vec<String> = Vec::new();
    if !tenses.is_empty() {
        head.push(tenses.join(" "));
    }
    if !moods.is_empty() {
        head.push(moods.join(" & "));
    }

    let short = |table: &[(&str, &'static str)]| -> Vec<&'static str> {
        table
            .iter()
            .filter(|(tag, _)| has(tag))
            .map(|(_, short)| *short)
            .collect()
    };
    let persons = short(&PERSONS);
    let numbers = short(&NUMBERS);
    let genders = short(&GENDERS);
    let mut who: Vec<String> = Vec::new();
    if !persons.is_empty() {
        who.push(persons.join("/"));
    }
    if !genders.is_empty() {
        who.push(genders.join("/"));
    }
    if !numbers.is_empty() {
        who.push(numbers.join("/"));
    }

    let in_table = |table: &[(&str, &str)], tag: &str| table.iter().any(|(t, _)| *t == tag);
    let known = |tag: &&str| {
        MOODS.contains(tag)
            || TENSES.contains(tag)
            || in_table(&PERSONS, tag)
            || in_table(&NUMBERS, tag)
            || in_table(&GENDERS, tag)
    };
    let other: Vec<&str> = tags.iter().copied().filter(|tag| !known(tag)).collect();

    let mut parts: Vec<String> = Vec::new();
    if !head.is_empty() {
        parts.push(head.join(" "));
    }
    if !who.is_empty() {
        parts.push(who.join(" "));
    }
    if !other.is_empty() {
        parts.push(other.join(" "));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_read_in_grammatical_order() {
        assert_eq!(
            describe_readings(
                "first-person indicative present singular subjunctive third-person; \
                 imperative second-person singular"
            ),
            "present indicative & subjunctive, 1st/3rd sg. · imperative, 2nd sg."
        );
        assert_eq!(
            describe_readings("imperfect indicative singular third-person"),
            "imperfect indicative, 3rd sg."
        );
        assert_eq!(
            describe_readings("feminine participle past plural"),
            "past participle, fem. pl."
        );
        assert_eq!(describe_readings("plural"), "pl.");
        assert_eq!(
            describe_readings("historic past singular third-person"),
            "past historic, 3rd sg."
        );
        assert_eq!(describe_readings("archaic plural"), "pl., archaic");
        assert_eq!(describe_readings(""), "");
    }
}
