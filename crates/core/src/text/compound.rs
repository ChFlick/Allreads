//! Compound words: German writes "Bahnhofsuhr" for "Bahnhof" + "Uhr". When
//! the dictionary does not know a compound, its parts usually are known.

/// Linking letters between parts: "Bahnhof-s-uhr", "Kind-er-zimmer".
const LINKS: [&str; 6] = ["es", "en", "er", "s", "n", "e"];

/// The shortest part, in letters.
const MIN_PART: usize = 3;

/// At most this many parts.
const MAX_PARTS: usize = 3;

/// Splits a term key into known parts, last part as long as possible, or
/// `None` if it cannot be split. A single known word is not split. Linking
/// letters (-s-, -en-, -er- …) between parts are dropped:
/// "bahnhofsuhr" gives `["bahnhof", "uhr"]`.
#[must_use]
pub fn split_compound(key: &str, known: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    if key.chars().count() < MIN_PART * 2 {
        return None;
    }
    split(key, known, 1).filter(|parts| parts.len() >= 2)
}

fn split(key: &str, known: &dyn Fn(&str) -> bool, parts_so_far: usize) -> Option<Vec<String>> {
    // Byte offsets where the last part may start, leaving MIN_PART letters on each side.
    let starts: Vec<usize> = key.char_indices().map(|(i, _)| i).collect();
    let letters = starts.len();
    if letters >= MIN_PART * 2 && parts_so_far < MAX_PARTS {
        for &start in &starts[MIN_PART..=letters - MIN_PART] {
            let head = &key[start..];
            if !known(head) {
                continue;
            }
            let left = &key[..start];
            let mut candidates = vec![left];
            for link in LINKS {
                if let Some(stem) = left.strip_suffix(link) {
                    if stem.chars().count() >= MIN_PART {
                        candidates.push(stem);
                    }
                }
            }
            for candidate in candidates {
                if let Some(mut parts) = whole_or_split(candidate, known, parts_so_far + 1) {
                    parts.push(head.to_string());
                    return Some(parts);
                }
            }
        }
    }
    None
}

/// `key` as one known part, or split further.
fn whole_or_split(key: &str, known: &dyn Fn(&str) -> bool, parts: usize) -> Option<Vec<String>> {
    if known(key) {
        return Some(vec![key.to_string()]);
    }
    split(key, known, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(key: &str) -> bool {
        matches!(
            key,
            "bahnhof"
                | "uhr"
                | "kinder"
                | "zimmer"
                | "haus"
                | "tür"
                | "schlüssel"
                | "arbeit"
                | "zeit"
        )
    }

    fn parts(key: &str) -> Option<Vec<&'static str>> {
        split_compound(key, &known).map(|p| {
            p.into_iter()
                .map(|s| &*Box::leak(s.into_boxed_str()))
                .collect()
        })
    }

    #[test]
    fn a_compound_splits_into_known_parts() {
        assert_eq!(parts("kinderzimmer"), Some(vec!["kinder", "zimmer"]));
        assert_eq!(parts("haustür"), Some(vec!["haus", "tür"]));
    }

    #[test]
    fn linking_letters_are_dropped() {
        assert_eq!(parts("bahnhofsuhr"), Some(vec!["bahnhof", "uhr"]));
        assert_eq!(parts("arbeitszeit"), Some(vec!["arbeit", "zeit"]));
    }

    #[test]
    fn three_parts_at_most() {
        assert_eq!(
            parts("haustürschlüssel"),
            Some(vec!["haus", "tür", "schlüssel"])
        );
    }

    #[test]
    fn unknown_or_short_words_are_not_split() {
        assert_eq!(parts("uhr"), None);
        assert_eq!(parts("haus"), None);
        assert_eq!(parts("blumenkohl"), None);
    }
}
