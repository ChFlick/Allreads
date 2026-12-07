//! Meaning questions: after the yes/no rounds, a few words answered "yes"
//! near the cut-off are asked again with four meanings to choose from.

use super::{band_of, VocabCheck, BANDS, MEANING_QUESTIONS, MIN_MEANING_QUESTIONS};

/// What the dictionary says about a word, for a meaning question: the part
/// of speech of its first entry that is not a name, and that entry's meanings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordMeaning {
    pub part_of_speech: String,
    pub meanings: Vec<String>,
}

/// "What does *huella* mean?" with four choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningQuestion {
    pub word: String,
    pub rank: usize,
    /// Four short meanings, the right one among them.
    pub choices: Vec<String>,
    /// Which of `choices` is right.
    pub right: usize,
}

/// Meanings that only point at another word ("misspelling of Sra."), no use
/// as a choice. Matched where a word starts, so "platform of" or a plain
/// "alternative" is still a meaning.
const POINTERS: [&str; 9] = [
    "misspelling of",
    "abbreviation of",
    "spelling of",
    "form of",
    "plural of",
    "initialism of",
    "acronym of",
    "short for",
    "synonym of",
];

/// How many words near a question's word are looked up for wrong choices.
const DISTRACTOR_TRIES: usize = 80;

/// Words that say nothing about a meaning, so sharing them does not make two
/// meanings alike ("to go", "to say").
const FILLER_WORDS: [&str; 22] = [
    "the",
    "and",
    "for",
    "with",
    "from",
    "into",
    "that",
    "this",
    "one",
    "someone",
    "something",
    "somebody",
    "its",
    "out",
    "off",
    "not",
    "who",
    "which",
    "being",
    "used",
    "very",
    "certain",
];

impl VocabCheck {
    /// The meaning questions to ask once [`VocabCheck::next_words`] is done:
    /// six words answered "yes", from the band where the chance of knowing a
    /// word falls below the safe level, then outwards (see
    /// `meaning_candidates`), never from the 250 most common words. `meaning` gives a word's part of speech and meanings, from
    /// the dictionary. Wrong choices are meanings of other ranked words with
    /// the same part of speech nearby that share no word with the right one.
    /// Words without a usable meaning or three wrong choices are left out;
    /// empty when fewer than three can be asked. Answer each with
    /// [`VocabCheck::answer_meaning`].
    pub fn meaning_questions(
        &mut self,
        meaning: &dyn Fn(&str) -> Option<WordMeaning>,
    ) -> Vec<MeaningQuestion> {
        let mut questions = Vec::new();
        for rank in self.meaning_candidates() {
            if questions.len() == MEANING_QUESTIONS {
                break;
            }
            if let Some(question) = self.question_for(rank, meaning) {
                questions.push(question);
            }
        }
        if questions.len() < MIN_MEANING_QUESTIONS {
            return Vec::new();
        }
        questions
    }

    /// Ranks answered "yes", from the band where the chance of knowing a
    /// word falls below the safe level (where "yes" to a word only
    /// recognised does the most harm), then outwards, rarer bands first:
    /// in random order within a band. Band 0 is left out.
    fn meaning_candidates(&mut self) -> Vec<usize> {
        let edge = self.edge_bands();
        let crossing = edge[edge.len() - 1];
        let mut order = vec![crossing];
        for distance in 1..BANDS.len() {
            if crossing + distance < BANDS.len() {
                order.push(crossing + distance);
            }
            if let Some(below) = crossing.checked_sub(distance) {
                order.push(below);
            }
        }
        let mut candidates = Vec::new();
        for band in order.into_iter().filter(|&b| b > 0) {
            let mut in_band: Vec<usize> = self
                .answers
                .iter()
                .filter(|(rank, yes)| *yes && band_of(*rank) == Some(band))
                .map(|(rank, _)| *rank)
                .collect();
            while !in_band.is_empty() {
                candidates.push(in_band.swap_remove(self.rng.below(in_band.len())));
            }
        }
        candidates
    }

    fn question_for(
        &mut self,
        rank: usize,
        meaning: &dyn Fn(&str) -> Option<WordMeaning>,
    ) -> Option<MeaningQuestion> {
        let word = self.ranked.get(rank)?.clone();
        let own = meaning(&word)?;
        // The first meaning that makes a choice ("plural of …" before it is skipped).
        let right = own.meanings.iter().find_map(|m| usable(m))?;
        // Every meaning of the word, so no wrong choice is one of them.
        let mut taken: Vec<String> = own.meanings.iter().flat_map(|m| content_words(m)).collect();
        let mut wrong: Vec<String> = Vec::new();
        // Nearby words: this band and the ones on either side.
        let band = band_of(rank)?;
        let start = BANDS[band.saturating_sub(1)].0;
        let end = BANDS[(band + 1).min(BANDS.len() - 1)]
            .1
            .min(self.ranked.len());
        for _ in 0..DISTRACTOR_TRIES {
            if wrong.len() == 3 || end <= start {
                break;
            }
            let other = start + self.rng.below(end - start);
            if other == rank {
                continue;
            }
            let Some(theirs) = meaning(&self.ranked[other]) else {
                continue;
            };
            if theirs.part_of_speech != own.part_of_speech {
                continue;
            }
            let Some(choice) = theirs.meanings.iter().find_map(|m| usable(m)) else {
                continue;
            };
            let words = content_words(&choice);
            if words.is_empty() || words.iter().any(|w| taken.contains(w)) {
                continue;
            }
            taken.extend(words);
            wrong.push(choice);
        }
        if wrong.len() < 3 {
            return None;
        }
        let at = self.rng.below(4);
        wrong.insert(at, right);
        Some(MeaningQuestion {
            word,
            rank,
            choices: wrong,
            right: at,
        })
    }
}

/// The short form of a meaning, if it makes a choice: not empty, and not
/// only a pointer to another word.
pub(super) fn usable(meaning: &str) -> Option<String> {
    let lower = meaning.to_lowercase();
    if POINTERS.iter().any(|p| starts_word_at(&lower, p)) {
        return None;
    }
    Some(short_meaning(meaning)).filter(|m| !m.is_empty())
}

/// Whether `phrase` is in `text` where a word starts (not inside "platform").
fn starts_word_at(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, _)| {
        !text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphabetic)
    })
}

/// A meaning short enough for a choice: without remarks in brackets, up to
/// the first ";", at most three comma parts. "footprint (impression of the
/// foot in a soft substance)" → "footprint".
#[must_use]
pub fn short_meaning(meaning: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0_usize;
    for c in meaning.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let first = plain.split(';').next().unwrap_or_default();
    let parts: Vec<&str> = first
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .take(3)
        .collect();
    parts
        .join(", ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The words of a meaning that say something: lower-case, three letters or
/// more, no filler words.
fn content_words(meaning: &str) -> Vec<String> {
    meaning
        .split(|c: char| !c.is_alphabetic())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 3 && !FILLER_WORDS.contains(&w.as_str()))
        .collect()
}
