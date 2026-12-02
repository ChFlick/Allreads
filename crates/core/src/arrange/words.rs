//! The Words screen: which saved words it lists, in which order, and the
//! counts on its chips.

use std::collections::{HashMap, HashSet};

use super::{alphabetical, fold};
use crate::db::term::Status;
use crate::db::vocab_check::VOCABULARY_CHECK_SOURCE;

/// What the word list needs to know about a saved word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedWord {
    pub id: i64,
    pub term_key: String,
    pub translation: String,
    pub status: Status,
    pub lemma: Option<String>,
    /// Where an imported word came from; empty for words saved in the reader.
    pub imported_from: String,
    /// Still waiting to go to `AnkiDroid`.
    pub waiting_for_anki: bool,
    /// Has a card in `AnkiDroid` that is up to date (sent, nothing waiting).
    pub in_anki: bool,
    /// The meanings on its sentence cards, which the search also looks in.
    pub card_meanings: Vec<String>,
}

impl ListedWord {
    /// A form of another word ("lisait" with dictionary form "lire"), shown
    /// under that word when it is saved too: one row per word family. Forms
    /// the vocabulary check marked, and forms saved on their own alike.
    fn is_form(&self) -> bool {
        self.lemma
            .as_deref()
            .is_some_and(|lemma| !lemma.is_empty() && lemma != self.term_key)
    }

    fn is_imported(&self) -> bool {
        !self.imported_from.trim().is_empty()
    }
}

/// Which words the list shows by level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordFilter {
    #[default]
    All,
    Learning,
    Known,
    Ignored,
}

/// Words saved in the reader, imported ones, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordSource {
    #[default]
    All,
    Mine,
    Imported,
}

/// How the list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordSort {
    /// The words saved last first.
    #[default]
    Recent,
    /// As in a dictionary: "été" with "ete", not after "z".
    Alphabetical,
    /// Least known first: levels 1 to 5, then known, then ignored.
    Level,
}

/// The list's search, filters and order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordView {
    pub query: String,
    pub filter: WordFilter,
    pub source: WordSource,
    pub sort: WordSort,
    /// Only words still waiting to go to `AnkiDroid`.
    pub waiting_only: bool,
    /// Only words in `AnkiDroid` with nothing waiting.
    pub in_anki_only: bool,
    /// "Check forms": only these term keys; `None` shows every word.
    pub only_keys: Option<HashSet<String>>,
}

/// How many words each chip would show. Marked forms listed under their
/// word are not counted on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WordCounts {
    pub all: u32,
    pub learning: u32,
    pub known: u32,
    pub ignored: u32,
    pub waiting: u32,
    pub in_anki: u32,
    pub imported: u32,
    pub mine: u32,
}

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordArrangement {
    /// The ids of the words to show, in order.
    pub ids: Vec<i64>,
    pub counts: WordCounts,
    /// How many marked forms each dictionary form holds ("and 12 forms").
    pub form_counts: HashMap<String, u32>,
}

/// Arranges the saved words of one language for the Words screen.
///
/// A form whose dictionary form is saved too is listed under it, not on its
/// own (one row per word family; the vocabulary check alone marks every form
/// of each word, which would bury the list), unless a search looks for it.
/// A form with a level of its own, other than its word's, stays a row, and
/// the AnkiDroid filters and "Check forms" show grouped forms too.
#[must_use]
pub fn arrange_words(words: &[ListedWord], view: &WordView) -> WordArrangement {
    let statuses: HashMap<&str, Status> = words
        .iter()
        .map(|w| (w.term_key.as_str(), w.status))
        .collect();
    let grouped = |word: &ListedWord| {
        word.is_form()
            && word
                .lemma
                .as_deref()
                .and_then(|l| statuses.get(l))
                .is_some_and(|&status| {
                    word.imported_from == VOCABULARY_CHECK_SOURCE || status == word.status
                })
    };

    let mut counts = WordCounts::default();
    let mut form_counts: HashMap<String, u32> = HashMap::new();
    for word in words {
        if grouped(word) {
            let lemma = word.lemma.clone().unwrap_or_default();
            *form_counts.entry(lemma).or_default() += 1;
            // Still found by the AnkiDroid filters, so still counted there.
            if word.in_anki {
                counts.in_anki += 1;
            }
            if word.waiting_for_anki {
                counts.waiting += 1;
            }
            continue;
        }
        counts.all += 1;
        match word.status {
            Status::Learning(_) => counts.learning += 1,
            Status::WellKnown => counts.known += 1,
            Status::Ignored => counts.ignored += 1,
        }
        if word.in_anki {
            counts.in_anki += 1;
        }
        if word.waiting_for_anki {
            counts.waiting += 1;
        }
        if word.is_imported() {
            counts.imported += 1;
        } else {
            counts.mine += 1;
        }
    }

    let query = fold(view.query.trim());
    let mut shown: Vec<&ListedWord> = words
        .iter()
        .filter(|word| {
            // A search or a narrowing filter also finds a grouped form;
            // otherwise it stays under its word.
            (!query.is_empty()
                || view.waiting_only
                || view.in_anki_only
                || view.only_keys.is_some()
                || !grouped(word))
                && match view.filter {
                    WordFilter::All => true,
                    WordFilter::Learning => matches!(word.status, Status::Learning(_)),
                    WordFilter::Known => word.status == Status::WellKnown,
                    WordFilter::Ignored => word.status == Status::Ignored,
                }
                && match view.source {
                    WordSource::All => true,
                    WordSource::Mine => !word.is_imported(),
                    WordSource::Imported => word.is_imported(),
                }
                && (!view.waiting_only || word.waiting_for_anki)
                && (!view.in_anki_only || word.in_anki)
                && view
                    .only_keys
                    .as_ref()
                    .is_none_or(|only| only.contains(&word.term_key))
                && (query.is_empty()
                    || fold(&word.term_key).contains(&query)
                    || fold(&word.translation).contains(&query)
                    || word.card_meanings.iter().any(|m| fold(m).contains(&query)))
        })
        .collect();

    match view.sort {
        WordSort::Recent => shown.sort_by_key(|word| std::cmp::Reverse(word.id)),
        WordSort::Alphabetical => shown.sort_by(|a, b| alphabetical(&a.term_key, &b.term_key)),
        WordSort::Level => shown.sort_by(|a, b| {
            level_rank(a.status)
                .cmp(&level_rank(b.status))
                .then_with(|| alphabetical(&a.term_key, &b.term_key))
        }),
    }

    WordArrangement {
        ids: shown.iter().map(|word| word.id).collect(),
        counts,
        form_counts,
    }
}

/// Least known first: levels 1 to 5, then known, then ignored.
fn level_rank(status: Status) -> u8 {
    match status {
        Status::Learning(level) => level,
        Status::WellKnown => 6,
        Status::Ignored => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(id: i64, key: &str, status: Status) -> ListedWord {
        ListedWord {
            id,
            term_key: key.into(),
            translation: String::new(),
            status,
            lemma: None,
            imported_from: String::new(),
            waiting_for_anki: false,
            in_anki: false,
            card_meanings: Vec::new(),
        }
    }

    fn check_form(id: i64, key: &str, lemma: &str) -> ListedWord {
        ListedWord {
            lemma: Some(lemma.into()),
            imported_from: VOCABULARY_CHECK_SOURCE.into(),
            ..word(id, key, Status::WellKnown)
        }
    }

    #[test]
    fn marked_forms_are_listed_under_their_word() {
        let words = vec![
            word(1, "lire", Status::WellKnown),
            check_form(2, "lisait", "lire"),
            check_form(3, "lu", "lire"),
            // Its word is not saved, so it stands alone.
            check_form(4, "mangeait", "manger"),
        ];
        let shown = arrange_words(&words, &WordView::default());
        assert_eq!(shown.ids, vec![4, 1]);
        assert_eq!(shown.form_counts.get("lire"), Some(&2));
        assert_eq!(shown.counts.all, 2);

        let searched = arrange_words(
            &words,
            &WordView {
                query: "lis".into(),
                ..WordView::default()
            },
        );
        assert_eq!(searched.ids, vec![2]);
    }

    #[test]
    fn a_form_saved_on_its_own_sits_under_its_saved_word() {
        let mut lisait = word(2, "lisait", Status::Learning(3));
        lisait.lemma = Some("lire".into());
        let mut lu = word(3, "lu", Status::Learning(1));
        // Its word is not saved: it stays a row of its own.
        lu.lemma = Some("lire2".into());
        let mut lis = word(4, "lis", Status::Learning(2));
        lis.lemma = Some("lire".into());
        lis.waiting_for_anki = true;
        let words = vec![word(1, "lire", Status::Learning(2)), lisait, lu, lis];
        let shown = arrange_words(&words, &WordView::default());
        // "lis" follows "lire" (same level) and sits under it; "lisait" has a
        // level of its own and stays a row.
        assert_eq!(shown.ids, vec![3, 2, 1]);
        assert_eq!(shown.form_counts.get("lire"), Some(&1));
        // The Waiting filter finds the grouped form, and counts it.
        let waiting = arrange_words(
            &words,
            &WordView {
                waiting_only: true,
                ..WordView::default()
            },
        );
        assert_eq!(waiting.ids, vec![4]);
        assert_eq!(waiting.counts.waiting, 1);
    }

    #[test]
    fn filters_narrow_the_list_and_counts_stay_whole() {
        let mut waiting = word(3, "chat", Status::Learning(2));
        waiting.waiting_for_anki = true;
        let mut imported = word(4, "chien", Status::Ignored);
        imported.imported_from = "Anki · French".into();
        let mut sent = word(2, "eau", Status::Learning(1));
        sent.in_anki = true;
        sent.card_meanings = vec!["water".into()];
        let words = vec![word(1, "été", Status::WellKnown), sent, waiting, imported];

        let learning = arrange_words(
            &words,
            &WordView {
                filter: WordFilter::Learning,
                ..WordView::default()
            },
        );
        assert_eq!(learning.ids, vec![3, 2]);
        assert_eq!(
            learning.counts,
            WordCounts {
                all: 4,
                learning: 2,
                known: 1,
                ignored: 1,
                waiting: 1,
                in_anki: 1,
                imported: 1,
                mine: 3
            }
        );

        let view = |change: fn(&mut WordView)| {
            let mut view = WordView::default();
            change(&mut view);
            arrange_words(&words, &view).ids
        };
        assert_eq!(view(|v| v.waiting_only = true), vec![3]);
        assert_eq!(view(|v| v.in_anki_only = true), vec![2]);
        // A meaning on one of its cards finds a word too.
        assert_eq!(view(|v| v.query = "WATER".into()), vec![2]);
        assert_eq!(view(|v| v.source = WordSource::Imported), vec![4]);
        assert_eq!(view(|v| v.source = WordSource::Mine), vec![3, 2, 1]);
        assert_eq!(
            view(|v| v.only_keys = Some(HashSet::from(["eau".to_string()]))),
            vec![2]
        );
        // A search ignores accents.
        assert_eq!(view(|v| v.query = "Ete".into()), vec![1]);
    }

    #[test]
    fn words_sort_by_recency_alphabet_or_level() {
        let words = vec![
            word(1, "zut", Status::Learning(3)),
            word(2, "été", Status::Ignored),
            word(3, "avoir", Status::WellKnown),
            word(4, "faire", Status::Learning(1)),
        ];
        let sorted = |sort| {
            arrange_words(
                &words,
                &WordView {
                    sort,
                    ..WordView::default()
                },
            )
            .ids
        };
        assert_eq!(sorted(WordSort::Recent), vec![4, 3, 2, 1]);
        assert_eq!(sorted(WordSort::Alphabetical), vec![3, 2, 4, 1]);
        assert_eq!(sorted(WordSort::Level), vec![4, 1, 3, 2]);
    }
}
