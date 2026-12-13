use super::meanings::usable;
use super::*;

/// 30,000 stand-in dictionary forms, most common first: words of two to
/// four random syllables, a sparse sample of millions of possible ones, so
/// made-up words spliced from them are as rarely real (or one letter from a
/// real one) as in a real language.
fn ranked() -> Vec<String> {
    words().to_vec()
}

/// The stand-in words, made once.
fn words() -> &'static [String] {
    use std::sync::OnceLock;
    static WORDS: OnceLock<Vec<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let onsets = [
            "b", "d", "f", "g", "l", "m", "n", "p", "r", "s", "t", "v", "ch", "br", "tr", "pl",
        ];
        let vowels = ["a", "e", "i", "o", "u", "ou", "ai", "é"];
        let codas = ["", "", "", "r", "n", "s", "l"];
        let mut rng = Rng::new(2026);
        let mut seen = std::collections::HashSet::new();
        let mut words = Vec::new();
        while words.len() < 30_000 {
            let syllables = 2 + rng.below(3);
            let word: String = (0..syllables)
                .map(|_| {
                    format!(
                        "{}{}{}",
                        onsets[rng.below(onsets.len())],
                        vowels[rng.below(vowels.len())],
                        codas[rng.below(codas.len())]
                    )
                })
                .collect();
            if seen.insert(word.clone()) {
                words.push(word);
            }
        }
        words
    })
}

/// The stand-in word at `rank`.
fn word_at(rank: usize) -> String {
    words()[rank].clone()
}

/// The rank of a stand-in word.
fn rank_of(word: &str) -> usize {
    use std::sync::OnceLock;
    static RANKS: OnceLock<std::collections::HashMap<String, usize>> = OnceLock::new();
    RANKS.get_or_init(|| {
        ranked()
            .into_iter()
            .enumerate()
            .map(|(rank, w)| (w, rank))
            .collect()
    })[word]
}

/// A simulated reader: knows the word at rank r with a chance that falls
/// from near 1 to near 0 around `known` (as real readers do, gradually),
/// slips on 3 % of known words, and says "yes" to `over_claim` of the words
/// (and made-up words) they do not know.
struct Learner {
    known: f64,
    over_claim: f64,
    /// Says "yes" to this share of the real words they do not know but have
    /// seen (up to three times their level), without knowing the meaning.
    recognises: f64,
    rng: Rng,
    knows: std::collections::HashMap<usize, bool>,
}

impl Learner {
    fn new(known: usize, over_claim: f64, seed: u64) -> Self {
        Self {
            known: known as f64,
            over_claim,
            recognises: 0.0,
            rng: Rng::new(seed.wrapping_mul(7919)),
            knows: std::collections::HashMap::new(),
        }
    }

    /// A reader who honestly recognises words they cannot explain.
    fn recognising(known: usize, recognises: f64, seed: u64) -> Self {
        Self {
            recognises,
            ..Self::new(known, 0.0, seed)
        }
    }

    fn knows(&mut self, rank: usize) -> bool {
        let chance = 1.0 / (1.0 + ((rank as f64 - self.known) / (0.2 * self.known)).exp());
        let roll = self.rng.chance(chance);
        *self.knows.entry(rank).or_insert(roll)
    }

    fn answer(&mut self, word: &CheckWord) -> bool {
        match word.rank {
            Some(rank) if self.knows(rank) => !self.rng.chance(0.03),
            // Only a recognising reader rolls for it, so the others' answers stay as they were.
            Some(rank)
                if self.recognises > 0.0
                    && (rank as f64) < self.known * 3.0
                    && self.rng.chance(self.recognises) =>
            {
                true
            }
            _ => self.rng.chance(self.over_claim),
        }
    }

    /// Picks the right meaning of a word they know (mostly), else a random one.
    fn picks_right(&mut self, question: &MeaningQuestion) -> bool {
        if self.knows(question.rank) {
            !self.rng.chance(0.05)
        } else {
            self.rng.below(4) == 0
        }
    }

    /// Takes the whole check, the meaning questions included.
    fn take_with_meanings(&mut self, check: VocabCheck) -> (VocabCheck, usize) {
        let (mut check, mut asked) = self.take(check);
        for question in check.meaning_questions(&stand_in_meaning) {
            asked += 1;
            let right = self.picks_right(&question);
            check.answer_meaning(question.rank, right);
        }
        (check, asked)
    }

    /// Takes the whole check and returns it finished.
    fn take(&mut self, mut check: VocabCheck) -> (VocabCheck, usize) {
        let mut asked = 0;
        loop {
            let words = check.next_words();
            if words.is_empty() {
                return (check, asked);
            }
            for word in &words {
                asked += 1;
                let yes = self.answer(word);
                check.answer(word, yes);
            }
        }
    }
}

/// A stand-in dictionary: three parts of speech in turn, and a meaning
/// made from the word, so no two words share a meaning word.
fn stand_in_meaning(word: &str) -> Option<WordMeaning> {
    let rank = rank_of(word);
    Some(WordMeaning {
        part_of_speech: ["noun", "verb", "adj"][rank % 3].into(),
        meanings: vec![format!("{word}x (a stand-in)"), format!("{word}y")],
    })
}

/// The share of marked words the learner really knows.
fn true_accuracy(check: &VocabCheck, choice: &MarkChoice, learner: &mut Learner) -> f64 {
    let words = check.words_to_mark(choice);
    if words.is_empty() {
        return 1.0;
    }
    let known = words.iter().filter(|w| learner.knows(rank_of(w))).count();
    known as f64 / words.len() as f64
}

#[test]
fn stand_in_words_are_unique_and_read_back() {
    let words = ranked();
    let unique: std::collections::HashSet<&String> = words.iter().collect();
    assert_eq!(unique.len(), words.len());
    for rank in [0, 1, 59, 60, 12_345, 29_999] {
        assert_eq!(rank_of(&word_at(rank)), rank);
    }
}

#[test]
fn simulated_readers_get_at_least_97_percent_right_with_the_safe_choice() {
    for known in [300, 1_000, 3_000, 8_000] {
        for over_claim in [0.0, 0.1] {
            let (mut accuracy, mut predicted, mut marked, mut asked) = (0.0, 0.0, 0.0, 0.0);
            let mut untrusted = 0;
            let runs: u32 = 40;
            for seed in 0..u64::from(runs) {
                let mut learner = Learner::new(known, over_claim, seed);
                let (check, questions) = learner.take(VocabCheck::new(ranked(), &|_| false, seed));
                let result = check.result();
                if !result.reliable {
                    untrusted += 1;
                    continue;
                }
                // Nothing offered (a near-beginner): nothing marked, nothing wrong.
                let safe = result.choices.first().copied().unwrap_or(MarkChoice {
                    up_to_rank: 0,
                    words: 0,
                    expected_accuracy: 1.0,
                });
                accuracy += true_accuracy(&check, &safe, &mut learner);
                predicted += safe.expected_accuracy;
                marked += safe.words as f64;
                asked += questions as f64;
            }
            // A careful reader is nearly always trusted.
            assert!(
                untrusted <= runs / 10,
                "knows {known}: {untrusted} of {runs} runs not trusted"
            );
            let counted_runs = f64::from(runs - untrusted);
            let (accuracy, predicted, marked, asked) = (
                accuracy / counted_runs,
                predicted / counted_runs,
                marked / counted_runs,
                asked / counted_runs,
            );
            assert!(
                accuracy >= 0.97,
                "knows {known}, over-claims {over_claim}: {accuracy:.3} right"
            );
            // The accuracy shown to the reader is close to the real one.
            assert!(
                (predicted - accuracy).abs() < 0.03,
                "predicted {predicted:.3}, really {accuracy:.3}"
            );
            // It still marks a useful share of what they know, in a short test.
            assert!(
                marked >= known as f64 * 0.15,
                "knows {known}: marks only {marked:.0}"
            );
            assert!(asked <= 100.0, "{asked:.0} questions");
        }
    }
}

#[test]
fn the_larger_choice_marks_more_and_stays_mostly_right() {
    for known in [1_000, 3_000, 8_000] {
        let runs: usize = 30;
        let (mut accuracy, mut more_than_safe) = (0.0, 0);
        for seed in 0..runs as u64 {
            let mut learner = Learner::new(known, 0.0, seed);
            let (check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, seed));
            let result = check.result();
            let more = *result.choices.last().unwrap();
            if result.choices.len() > 1 {
                more_than_safe += usize::from(more.words > result.choices[0].words);
            }
            accuracy += true_accuracy(&check, &more, &mut learner);
        }
        let accuracy = accuracy / runs as f64;
        assert!(accuracy >= 0.93, "knows {known}: {accuracy:.3}");
        assert!(
            more_than_safe > runs / 2,
            "knows {known}: the larger choice rarely adds words"
        );
    }
}

#[test]
fn an_over_claimer_is_caught_and_offered_nothing() {
    for seed in 0..5 {
        let mut learner = Learner::new(1_000, 0.6, seed);
        let (check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, seed));
        let result = check.result();
        assert!(!result.reliable, "seed {seed}");
        assert!(result.choices.is_empty());
    }
}

#[test]
fn words_answered_no_are_never_marked() {
    let mut learner = Learner::new(3_000, 0.0, 5);
    let (check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, 5));
    let result = check.result();
    for choice in &result.choices {
        let marked: std::collections::HashSet<String> =
            check.words_to_mark(choice).into_iter().collect();
        for (rank, yes) in &check.answers {
            let is_marked = marked.contains(&word_at(*rank));
            if !*yes {
                assert!(!is_marked, "rank {rank} answered no");
            } else if *rank < choice.up_to_rank {
                assert!(is_marked, "rank {rank} answered yes within the cut-off");
            }
        }
    }
}

#[test]
fn a_beginner_stops_early_and_an_advanced_reader_goes_through_every_band() {
    let mut beginner = Learner::new(150, 0.0, 2);
    let (_, asked) = beginner.take(VocabCheck::new(ranked(), &|_| false, 2));
    assert!(asked <= 45, "{asked}");
    let mut advanced = Learner::new(30_000, 0.0, 2);
    let (check, asked) = advanced.take(VocabCheck::new(ranked(), &|_| false, 2));
    assert!(asked > 70, "{asked}");
    assert!(check.result().estimated_known > 15_000);
}

#[test]
fn made_up_words_look_real_but_are_not_words() {
    let words = ranked();
    let real: std::collections::HashSet<String> = words.iter().cloned().collect();
    // Some other words the dictionary knows.
    let in_dictionary = |w: &str| w.ends_with("ra");
    let mut check = VocabCheck::new(words.clone(), &in_dictionary, 3);
    assert_eq!(check.made_up.len(), MADE_UP);
    let spelling = Spelling::learn(&words[..COMMON_WORDS]);
    for word in check.made_up.clone() {
        assert!(!real.contains(&word) && !in_dictionary(&word), "{word}");
        assert!(
            spelling.looks_real(&word) && !spelling.one_letter_from_a_word(&word),
            "{word}"
        );
        assert!(
            word.chars().all(char::is_alphabetic) && (5..=11).contains(&word.chars().count()),
            "{word}"
        );
    }
    // They are mixed into the first round and reported apart from real words.
    let first = check.next_words();
    assert_eq!(first.iter().filter(|w| w.rank.is_none()).count(), 2);
    for word in &first {
        check.answer(word, word.rank.is_some());
    }
    assert_eq!(check.false_yes(), 0.0);
}

#[test]
fn the_same_seed_asks_the_same_words() {
    let first = VocabCheck::new(ranked(), &|_| false, 9).next_words();
    let again = VocabCheck::new(ranked(), &|_| false, 9).next_words();
    let other = VocabCheck::new(ranked(), &|_| false, 10).next_words();
    assert_eq!(first, again);
    assert_ne!(first, other);
}

#[test]
fn a_falling_curve_pools_values_out_of_order() {
    let close = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    };
    assert!(close(
        &falling(&[1.0, 0.8, 0.9, 0.2], &[1.0; 4]),
        &[1.0, 0.85, 0.85, 0.2]
    ));
    assert!(close(&falling(&[0.5, 0.7], &[1.0, 3.0]), &[0.65, 0.65]));
    assert!(falling(&[], &[]).is_empty());
}

#[test]
fn single_letters_and_elided_bits_are_not_asked() {
    assert!(askable("table") && askable("homme-grenouille") && askable("oh"));
    assert!(!askable("l") && !askable("l'un") && !askable("d"));
    let mut words = vec!["l".to_string(), "d".to_string(), "l'un".to_string()];
    words.extend(ranked());
    let mut check = VocabCheck::new(words, &|_| false, 4);
    let mut asked = Vec::new();
    loop {
        let batch = check.next_words();
        if batch.is_empty() {
            break;
        }
        for word in &batch {
            asked.push(word.word.clone());
            check.answer(word, true);
        }
    }
    assert!(!asked.iter().any(|w| w == "l" || w == "d" || w == "l'un"));
}

#[test]
fn marking_includes_every_form_of_each_marked_word() {
    let words: Vec<String> = ["être", "avoir", "lire"]
        .iter()
        .map(|w| (*w).to_string())
        .chain(ranked())
        .collect();
    let mut forms: Vec<Vec<String>> = vec![Vec::new(); words.len()];
    forms[0] = vec!["est".into(), "était".into(), "être".into(), "été".into()];
    forms[2] = vec!["lire".into(), "lisait".into()];
    // "été" is also its own word further down: listed once.
    forms[3] = vec!["été".into()];
    // `new` takes `words` (moves it), so keep the two names the asserts need.
    let (first, third) = (words[0].clone(), words[2].clone());
    let check = VocabCheck::new(words, &|_| false, 6);
    let choice = MarkChoice {
        up_to_rank: 4,
        words: 0,
        expected_accuracy: 1.0,
    };
    let marked = check.forms_to_mark(&choice, &forms);
    let keys: Vec<&str> = marked.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(
        keys,
        ["est", "était", "être", "été", "avoir", "lire", "lisait"]
    );
    // Each form knows its dictionary form; "été" stays under "être", where it came first.
    let under = |key: &str| {
        marked
            .iter()
            .find(|m| m.key == key)
            .map(|m| m.dictionary_form.as_str())
    };
    assert_eq!(under("lisait"), Some(third.as_str()));
    assert_eq!(under("été"), Some(first.as_str()));
    assert_eq!(under("avoir"), Some("avoir"));
}

#[test]
fn made_up_words_use_only_common_letter_sequences_and_are_not_near_a_word() {
    let words = ranked();
    let spelling = Spelling::learn(&words[..COMMON_WORDS]);
    // Real words use common sequences; letters no word puts together do not.
    // Nearly all real words: any word may hold one rare sequence.
    let real = words[..1_000]
        .iter()
        .filter(|w| spelling.looks_real(w))
        .count();
    assert!(real >= 900, "{real} of 1,000");
    assert!(!spelling.looks_real("bxqzé") && !spelling.looks_real("aaaaa"));
    // A word with one letter left out, changed or added is too close.
    let word: Vec<char> = words[7].chars().collect();
    let without: String = word[1..].iter().collect();
    let changed: String = std::iter::once('z')
        .chain(word[1..].iter().copied())
        .collect();
    let added: String = std::iter::once('z').chain(word.iter().copied()).collect();
    for near in [without, changed, added] {
        assert!(spelling.one_letter_from_a_word(&near), "{near}");
    }
    assert!(!spelling.one_letter_from_a_word("zzzzzzzz"));
}

#[test]
fn a_check_without_made_up_words_trusts_nothing() {
    // Too few words to make up any from.
    let words: Vec<String> = (0..300).map(word_at).collect();
    let mut check = VocabCheck::new(words, &|_| false, 1);
    assert!(!check.can_catch_guessing());
    loop {
        let batch = check.next_words();
        if batch.is_empty() {
            break;
        }
        for word in &batch {
            check.answer(word, true);
        }
    }
    let result = check.result();
    assert!(!result.reliable);
    assert!(result.choices.is_empty());
}

#[test]
fn a_reader_who_knows_none_of_the_first_band_gets_nothing_marked() {
    let mut check = VocabCheck::new(ranked(), &|_| false, 8);
    loop {
        let batch = check.next_words();
        if batch.is_empty() {
            break;
        }
        for word in &batch {
            check.answer(word, false);
        }
    }
    let result = check.result();
    assert!(result.reliable);
    assert!(result.choices.is_empty(), "{:?}", result.choices);
}

#[test]
fn meanings_are_shortened_for_choices() {
    assert_eq!(
        short_meaning("footprint (impression of the foot in a soft substance)"),
        "footprint"
    );
    assert_eq!(short_meaning("grandchild; grandson"), "grandchild");
    assert_eq!(
        short_meaning("while, whilst, as (at the same time as), during"),
        "while, whilst, as"
    );
    assert_eq!(short_meaning("(transitive) to reach [a goal]"), "to reach");
    assert_eq!(short_meaning("(archaic)"), "");
    assert_eq!(usable("misspelling of Sra."), None);
    assert_eq!(usable("plural of casa"), None);
    assert_eq!(usable("alternative form of Sra."), None);
    // Real meanings that only look like pointers.
    assert_eq!(usable("alternative"), Some("alternative".into()));
    assert_eq!(usable("abbreviation"), Some("abbreviation".into()));
    assert_eq!(
        usable("the platform of a station"),
        Some("the platform of a station".into())
    );
    assert_eq!(usable("(figuratively) dream"), Some("dream".into()));
}

#[test]
fn meaning_questions_ask_yes_words_near_the_cut_off_with_four_choices() {
    let mut learner = Learner::new(3_000, 0.0, 11);
    let (mut check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, 11));
    let yes: std::collections::HashSet<usize> = check
        .answers
        .iter()
        .filter(|(_, yes)| *yes)
        .map(|(rank, _)| *rank)
        .collect();
    let questions = check.meaning_questions(&stand_in_meaning);
    assert_eq!(questions.len(), MEANING_QUESTIONS);
    for question in &questions {
        assert!(yes.contains(&question.rank), "{question:?}");
        assert!(question.rank >= BANDS[0].1, "{question:?}");
        assert_eq!(question.word, word_at(question.rank));
        assert_eq!(question.choices.len(), 4);
        assert_eq!(
            question.choices[question.right],
            format!("{}x", question.word)
        );
        let distinct: std::collections::HashSet<&String> = question.choices.iter().collect();
        assert_eq!(distinct.len(), 4, "{question:?}");
        // Wrong choices are meanings of words with the same part of speech.
        for choice in &question.choices {
            let other = choice.strip_suffix('x').unwrap();
            assert_eq!(rank_of(other) % 3, question.rank % 3, "{question:?}");
        }
    }
    // Without meanings in the dictionary, none are asked.
    assert!(check.meaning_questions(&|_| None).is_empty());
}

#[test]
fn a_wrong_meaning_is_never_marked_and_a_right_one_always_is() {
    let mut learner = Learner::new(3_000, 0.0, 12);
    let (mut check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, 12));
    let questions = check.meaning_questions(&stand_in_meaning);
    let (wrong, right) = (questions[0].rank, questions[1].rank);
    check.answer_meaning(wrong, false);
    check.answer_meaning(right, true);
    for choice in &check.result().choices {
        let marked = check.words_to_mark(choice);
        assert!(!marked.contains(&word_at(wrong)));
        assert!(marked.contains(&word_at(right)));
    }
}

#[test]
fn meaning_questions_catch_readers_who_only_recognise_words() {
    // Readers who say "yes" to 60 % of the words they have only seen.
    let mut gain = 0.0;
    for known in [1_000, 3_000, 8_000] {
        let runs: u64 = 40;
        let (mut without, mut with) = (0.0, 0.0);
        for seed in 0..runs {
            let mut learner = Learner::recognising(known, 0.6, seed);
            let (check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, seed));
            without += check
                .result()
                .choices
                .first()
                .map_or(1.0, |safe| true_accuracy(&check, safe, &mut learner));
            let mut learner = Learner::recognising(known, 0.6, seed);
            let (check, questions) =
                learner.take_with_meanings(VocabCheck::new(ranked(), &|_| false, seed));
            assert!(questions <= 110, "{questions} questions");
            with += check
                .result()
                .choices
                .first()
                .map_or(1.0, |safe| true_accuracy(&check, safe, &mut learner));
        }
        let (without, with) = (without / runs as f64, with / runs as f64);
        assert!(
            with >= without,
            "knows {known}: {without:.3} without, {with:.3} with meanings"
        );
        gain += with - without;
    }
    // About a third fewer wrong marks on average (0.92-0.96 right without).
    assert!(gain / 3.0 >= 0.01, "{:.3} better on average", gain / 3.0);
}

#[test]
fn meaning_questions_keep_careful_readers_right_and_their_marks() {
    for known in [1_000, 3_000, 8_000] {
        let runs: u64 = 40;
        let (mut accuracy, mut marked_without, mut marked_with) = (0.0, 0.0, 0.0);
        for seed in 0..runs {
            let mut learner = Learner::new(known, 0.0, seed);
            let (check, _) = learner.take(VocabCheck::new(ranked(), &|_| false, seed));
            marked_without += check.result().choices.first().map_or(0, |c| c.words) as f64;
            let mut learner = Learner::new(known, 0.0, seed);
            let (check, _) =
                learner.take_with_meanings(VocabCheck::new(ranked(), &|_| false, seed));
            let result = check.result();
            if let Some(safe) = result.choices.first() {
                accuracy += true_accuracy(&check, safe, &mut learner);
                marked_with += safe.words as f64;
            } else {
                accuracy += 1.0;
            }
        }
        let accuracy = accuracy / runs as f64;
        assert!(accuracy >= 0.97, "knows {known}: {accuracy:.3}");
        // A slip on a meaning costs a careful reader a few marks, not many.
        assert!(
            marked_with >= marked_without * 0.9,
            "knows {known}: marks {marked_with:.0} with meanings, {marked_without:.0} without"
        );
    }
}
