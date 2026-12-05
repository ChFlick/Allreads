//! A noun with its article and plural, as cards show it: "das Haus · die
//! Häuser", "la maison", "l'arbre (m.)", "le cheval · les chevaux".

/// The articles of a language: masculine, feminine, neuter (if it has one),
/// plural, and the elided form before a vowel (French "l'").
struct Articles {
    masculine: &'static str,
    feminine: &'static str,
    neuter: Option<&'static str>,
    plural: &'static str,
    elided: Option<&'static str>,
    /// Plurals are shown only when they are not regular (word + s or x).
    irregular_plurals_only: bool,
}

fn articles(language_code: &str) -> Option<Articles> {
    Some(match language_code {
        "de" => Articles {
            masculine: "der",
            feminine: "die",
            neuter: Some("das"),
            plural: "die",
            elided: None,
            irregular_plurals_only: false,
        },
        "fr" => Articles {
            masculine: "le",
            feminine: "la",
            neuter: None,
            plural: "les",
            elided: Some("l'"),
            irregular_plurals_only: true,
        },
        "es" => Articles {
            masculine: "el",
            feminine: "la",
            neuter: None,
            plural: "",
            elided: None,
            irregular_plurals_only: true,
        },
        "it" => Articles {
            masculine: "il",
            feminine: "la",
            neuter: None,
            plural: "",
            elided: Some("l'"),
            irregular_plurals_only: true,
        },
        "pt" => Articles {
            masculine: "o",
            feminine: "a",
            neuter: None,
            plural: "",
            elided: None,
            irregular_plurals_only: true,
        },
        "nl" => Articles {
            masculine: "de",
            feminine: "de",
            neuter: Some("het"),
            plural: "",
            elided: None,
            irregular_plurals_only: true,
        },
        _ => return None,
    })
}

/// True if `word` starts with a vowel, so French writes "l'" before it.
/// Words with "h" are left out: "l'homme" but "la haine" cannot be told apart.
fn starts_with_vowel(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|c| "aeiouyàâäéèêëîïôöûùüæœAEIOUYÀÂÉÈÊÎÔÛÆŒ".contains(c))
}

/// The noun line for a card, or `None` when there is nothing to add (an
/// unknown language, no gender, or an "h" word in French).
///
/// `gender` is "m", "f", "n" or several joined by spaces; `plural` may be empty.
#[must_use]
pub fn noun_line(word: &str, gender: &str, plural: &str, language_code: &str) -> Option<String> {
    let articles = articles(language_code)?;
    let genders: Vec<&str> = gender.split_whitespace().collect();
    let article_for = |g: &str| -> Option<&'static str> {
        match g {
            "m" => Some(articles.masculine),
            "f" => Some(articles.feminine),
            "n" => articles.neuter,
            _ => None,
        }
    };
    let mut names: Vec<&'static str> = Vec::new();
    for g in &genders {
        if let Some(article) = article_for(g) {
            if !names.contains(&article) {
                names.push(article);
            }
        }
    }
    if names.is_empty() {
        return None;
    }
    let lower = word.to_lowercase();
    let head = match articles.elided {
        Some(elided) if starts_with_vowel(word) => {
            // The article no longer shows the gender, so it is written out.
            let short: Vec<String> = genders.iter().map(|g| format!("{g}.")).collect();
            format!("{elided}{word} ({})", short.join("/"))
        }
        Some(_) if lower.starts_with('h') => return None,
        _ => format!("{} {word}", names.join("/")),
    };
    let plural = plural.trim();
    // In French "les souris" says nothing a learner needs; in German "die Löffel" does.
    let regular = plural == word || plural == format!("{word}s") || plural == format!("{word}x");
    let show_plural = !plural.is_empty()
        && !articles.plural.is_empty()
        && !(articles.irregular_plurals_only && regular);
    if show_plural {
        Some(format!("{head} · {} {plural}", articles.plural))
    } else {
        Some(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_nouns_get_article_and_plural() {
        assert_eq!(
            noun_line("Haus", "n", "Häuser", "de").as_deref(),
            Some("das Haus · die Häuser")
        );
        assert_eq!(noun_line("Tür", "f", "", "de").as_deref(), Some("die Tür"));
        assert_eq!(
            noun_line("Löffel", "m", "Löffel", "de").as_deref(),
            Some("der Löffel · die Löffel")
        );
        assert_eq!(
            noun_line("Joghurt", "m n", "Joghurts", "de").as_deref(),
            Some("der/das Joghurt · die Joghurts")
        );
    }

    #[test]
    fn french_nouns_elide_and_show_only_irregular_plurals() {
        assert_eq!(
            noun_line("maison", "f", "maisons", "fr").as_deref(),
            Some("la maison")
        );
        assert_eq!(
            noun_line("arbre", "m", "arbres", "fr").as_deref(),
            Some("l'arbre (m.)")
        );
        assert_eq!(
            noun_line("cheval", "m", "chevaux", "fr").as_deref(),
            Some("le cheval · les chevaux")
        );
        assert_eq!(noun_line("homme", "m", "hommes", "fr"), None);
    }

    #[test]
    fn nothing_without_a_gender_or_for_other_languages() {
        assert_eq!(noun_line("Haus", "", "Häuser", "de"), None);
        assert_eq!(noun_line("house", "n", "houses", "en"), None);
    }
}
