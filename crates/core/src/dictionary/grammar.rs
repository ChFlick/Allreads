//! Readable grammar for a word form: Wiktionary's tags ("first-person
//! indicative present singular subjunctive third-person") as a reader would
//! write them ("present indicative & subjunctive, 1st/3rd sg.").
//!
//! Tags are sets of words, so the same tag can be a fact about one reading in
//! one place and about many readings in another. Readings that differ only in
//! their person are joined first, then readings that differ only in their mood.

use std::collections::BTreeSet;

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

const PERSON_TAGS: [&str; 3] = ["first-person", "second-person", "third-person"];

const NUMBERS: [(&str, &str); 2] = [("singular", "sg."), ("plural", "pl.")];

const GENDERS: [(&str, &str); 3] = [
    ("masculine", "masc."),
    ("feminine", "fem."),
    ("neuter", "neut."),
];

/// Formats a form's readings (separated by "; ", each a set of tags) for
/// the word drawer: "present indicative & subjunctive, 1st/3rd sg. ·
/// imperative, 2nd sg.". Readings that differ only in person are joined first,
/// then those that differ only in mood (and have the same persons). Tags it
/// does not know are kept at the end.
#[must_use]
pub fn describe_readings(tags: &str) -> String {
    let readings: Vec<Vec<String>> = tags
        .split(';')
        .map(|reading| reading.split_whitespace().map(String::from).collect())
        .collect();
    let readings = join_along(readings, &PERSON_TAGS);
    let readings = join_along(readings, &MOODS);
    readings
        .iter()
        .map(|reading| describe_reading(&reading.join(" ")))
        .filter(|reading| !reading.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Joins readings that differ only in the tags of one axis (persons, or
/// moods): their tags along that axis are merged into the first reading
/// ("first-person" and "third-person" become one reading that the formatter
/// writes as "1st/3rd"). Readings with no tag on the axis are never joined,
/// so a reading that names no person does not take one from another.
fn join_along(readings: Vec<Vec<String>>, axis: &[&str]) -> Vec<Vec<String>> {
    let mut joined: Vec<Vec<String>> = Vec::new();
    for reading in readings {
        if has_tag_on(&reading, axis) {
            let rest = tags_off(&reading, axis);
            let same = joined
                .iter_mut()
                .find(|other| has_tag_on(other, axis) && tags_off(other, axis) == rest);
            if let Some(other) = same {
                for tag in reading {
                    if !other.contains(&tag) {
                        other.push(tag);
                    }
                }
                continue;
            }
        }
        joined.push(reading);
    }
    joined
}

/// Whether a reading has a tag from `axis`.
fn has_tag_on(reading: &[String], axis: &[&str]) -> bool {
    reading.iter().any(|tag| axis.contains(&tag.as_str()))
}

/// The tags of a reading that are not on `axis`, sorted, so that two readings
/// can be compared whatever order their tags came in.
fn tags_off(reading: &[String], axis: &[&str]) -> BTreeSet<String> {
    reading
        .iter()
        .filter(|tag| !axis.contains(&tag.as_str()))
        .cloned()
        .collect()
}

fn describe_reading(reading: &str) -> String {
    let tags: Vec<&str> = reading.split_whitespace().collect();
    let has = |tag: &str| tags.contains(&tag);

    // Wiktionary's tables mark imperatives as "present", but an imperative is
    // always present, so saying so adds nothing ("imperative, 2nd sg."). Only
    // when imperative is the only mood: joined with the indicative, "present"
    // belongs to the indicative.
    let imperative = has("imperative") && MOODS.iter().filter(|m| has(m)).count() == 1;
    let tenses: Vec<&str> = TENSES
        .iter()
        .copied()
        .filter(|t| has(t) && !(imperative && *t == "present"))
        .collect();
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

    #[test]
    fn readings_that_differ_only_in_person_are_joined() {
        assert_eq!(
            describe_readings(
                "first-person indicative present singular; third-person indicative present singular"
            ),
            "present indicative, 1st/3rd sg."
        );
        // Numbers are not persons: singular and plural stay apart.
        assert_eq!(
            describe_readings(
                "first-person indicative present singular; third-person indicative present plural"
            ),
            "present indicative, 1st sg. · present indicative, 3rd pl."
        );
    }

    #[test]
    fn readings_that_differ_only_in_mood_are_joined_when_the_persons_match() {
        assert_eq!(
            describe_readings(
                "first-person indicative present singular; first-person present singular subjunctive"
            ),
            "present indicative & subjunctive, 1st sg."
        );
    }

    #[test]
    fn persons_are_not_joined_across_moods() {
        assert_eq!(
            describe_readings(
                "first-person indicative present singular; third-person subjunctive present singular"
            ),
            "present indicative, 1st sg. · present subjunctive, 3rd sg."
        );
    }

    #[test]
    fn rigole_table_readings_are_one_short_line() {
        // The five readings of "rigole" as rigoler's table gives them, one per cell.
        assert_eq!(
            describe_readings(
                "first-person indicative present singular; third-person indicative present singular; \
                 first-person present singular subjunctive; third-person present singular subjunctive; \
                 imperative present second-person singular"
            ),
            "present indicative & subjunctive, 1st/3rd sg. · imperative, 2nd sg."
        );
    }

    #[test]
    fn a_present_imperative_joined_with_the_indicative_keeps_its_tense() {
        assert_eq!(
            describe_readings(
                "second-person indicative present singular; imperative present second-person singular"
            ),
            "present indicative & imperative, 2nd sg."
        );
    }

    #[test]
    fn a_reading_without_a_person_is_not_joined_with_one_that_has_it() {
        assert_eq!(
            describe_readings("indicative present; first-person indicative present"),
            "present indicative · present indicative, 1st"
        );
    }
}
