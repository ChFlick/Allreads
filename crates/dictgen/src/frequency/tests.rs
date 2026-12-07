use allreads_core::dictionary::{Dictionary, INDEXES, SCHEMA};

use super::*;

/// A small French dictionary: lit (bed), lire (to read), chien (dog), and the
/// forms "lit" and "lisait" of "lire".
fn dictionary(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("fr-en.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute_batch(
        "INSERT INTO entry (id, key, word, pos, ipa) VALUES
             (1, 'lit', 'lit', 'noun', ''), (2, 'lire', 'lire', 'verb', ''), (3, 'chien', 'chien', 'noun', '');
         INSERT INTO form (key, lemma, pos, tags) VALUES
             ('lit', 'lire', 'verb', ''), ('lisait', 'lire', 'verb', ''), ('chiens', 'chien', 'noun', '');
         INSERT INTO meta (key, value) VALUES ('format', '1'), ('pair', 'fr-en'), ('built', '2026-11-27');",
    )
    .unwrap();
    conn.execute_batch(INDEXES).unwrap();
    path
}

/// The columns this reader uses, between others as in the real file.
const LEXIQUE: &str =
    "ortho\tphon\tlemme\tcgram\tfreqlemfilms2\tfreqlemlivres\tfreqfilms2\tfreqlivres
lit\tli\tlit\tNOM\t30\t40\t30\t40
lit\tli\tlire\tVER\t300\t500\t20\t30
lisait\tlizE\tlire\tVER\t300\t500\t5\t15
lire\tliR\tlire\tVER\t300\t500\t40\t60
Chiens\tSj5\tchien\tNOM\t80\t60\t20\t10
chien\tSj5\tchien\tNOM\t80\t60\t60\t50
jean\tZA\tjean\tNOM\t9\t9\t9\t9
";

const FREQUENCY_WORDS: &str = "lire 500
lit 400
lisait 200
chiens 150
chien 140
john 900
12 80
";

fn build(
    source: &dyn FrequencySource,
    input: &str,
) -> (tempfile::TempDir, std::path::PathBuf, FrequencySummary) {
    let dir = tempfile::tempdir().unwrap();
    let path = dictionary(dir.path());
    let list = dir.path().join("list.txt");
    std::fs::write(&list, input).unwrap();
    let summary = add_frequencies(&path, &[(source, list.as_path())], "fr").unwrap();
    (dir, path, summary)
}

#[test]
fn lexique_ranks_dictionary_forms_with_their_forms() {
    let (_dir, path, summary) = build(&Lexique, LEXIQUE);
    let dictionary = Dictionary::open(&path).unwrap();
    // lire: 25 + 10 + 50 = 85; chien: 15 + 55 = 70; lit (bed): 35. "jean" is not in the dictionary.
    assert_eq!(dictionary.ranked_words().unwrap(), ["lire", "chien", "lit"]);
    assert_eq!(
        dictionary.ranked_forms().unwrap(),
        [
            vec!["lire", "lisait", "lit"],
            vec!["chien", "chiens"],
            vec!["lit"]
        ]
    );
    assert_eq!(
        summary,
        FrequencySummary {
            ranked: 3,
            forms: 6,
            skipped: 1
        }
    );
    assert!(dictionary
        .frequency_source()
        .unwrap()
        .unwrap()
        .starts_with("Lexique 3"));
}

#[test]
fn frequency_words_take_dictionary_forms_from_the_dictionary_and_drop_names() {
    let (_dir, path, summary) = build(&FrequencyWords, FREQUENCY_WORDS);
    let dictionary = Dictionary::open(&path).unwrap();
    // lire: its own count, plus "lisait" (a form of lire); "lit" has an entry of
    // its own, so it counts as "lit". "john" and "12" are not words here.
    assert_eq!(dictionary.ranked_words().unwrap(), ["lire", "lit", "chien"]);
    assert_eq!(dictionary.ranked_forms().unwrap()[0], ["lire", "lisait"]);
    assert_eq!(summary.skipped, 2);
    assert!(dictionary
        .frequency_source()
        .unwrap()
        .unwrap()
        .starts_with("FrequencyWords"));
}

#[test]
fn adding_again_replaces_the_frequencies() {
    let (dir, path, _) = build(&FrequencyWords, FREQUENCY_WORDS);
    let list = dir.path().join("lexique.tsv");
    std::fs::write(&list, LEXIQUE).unwrap();
    add_frequencies(&path, &[(&Lexique, list.as_path())], "fr").unwrap();
    let dictionary = Dictionary::open(&path).unwrap();
    assert_eq!(dictionary.ranked_words().unwrap(), ["lire", "chien", "lit"]);
    assert!(dictionary
        .frequency_source()
        .unwrap()
        .unwrap()
        .starts_with("Lexique"));
}

#[test]
fn a_dictionary_without_frequencies_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let dictionary = Dictionary::open(&dictionary(dir.path())).unwrap();
    assert!(dictionary.ranked_words().unwrap().is_empty());
    assert!(dictionary.ranked_forms().unwrap().is_empty());
    assert_eq!(dictionary.frequency_source().unwrap(), None);
}

#[test]
fn sources_are_found_by_name_and_bad_files_are_errors() {
    assert!(source_named("Lexique", "fr").is_some());
    assert!(source_named("frequencywords", "fr").is_some());
    assert!(source_named("other", "fr").is_none());
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.tsv");
    std::fs::write(&bad, "word\tcount\nx\t1\n").unwrap();
    assert!(Lexique.read(&bad).unwrap_err().contains("ortho"));
    std::fs::write(&bad, "chat lots\n").unwrap();
    assert!(FrequencyWords.read(&bad).unwrap_err().contains("line 1"));
}

#[test]
fn sources_are_averaged_and_named_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dictionary(dir.path());
    let films = dir.path().join("films.txt");
    std::fs::write(&films, "lire 100\nchien 100\n").unwrap();
    let books = dir.path().join("books.txt");
    std::fs::write(&books, "chien 100\n").unwrap();
    add_frequencies(
        &path,
        &[
            (&FrequencyWords, films.as_path()),
            (&FrequencyWords, books.as_path()),
        ],
        "fr",
    )
    .unwrap();
    // chien: (500,000 + 1,000,000) / 2; lire: 500,000 / 2.
    let dictionary = Dictionary::open(&path).unwrap();
    assert_eq!(dictionary.ranked_words().unwrap(), ["chien", "lire"]);
    let name = FrequencyWords.name();
    assert_eq!(
        dictionary.frequency_source().unwrap(),
        Some(format!("{name} + {name}"))
    );
}

#[test]
fn books_count_words_found_in_two_books_each_book_the_same() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny.epub", "layout.epub", "broken.epub"] {
        std::fs::copy(fixtures.join(name), dir.path().join(name)).unwrap();
    }
    let books = Books {
        language: "fr".into(),
        min_book_words: 0,
    };
    // The broken book is skipped.
    let records = books.read(dir.path()).unwrap();
    let per_million = |form: &str| {
        records
            .iter()
            .find(|r| r.form == form)
            .map(|r| r.per_million)
    };
    // "il" and "deux" are in both books; "homme" (tiny) and "citation" (layout) in one.
    assert!(per_million("il").is_some() && per_million("deux").is_some());
    assert_eq!(per_million("homme"), None);
    assert_eq!(per_million("citation"), None);
    // Each book counts the same: the average of the two shares, at most half a million.
    assert!(per_million("il").unwrap() < 500_000.0);
    assert!(records.iter().all(|r| r.lemma.is_none()));

    // Books shorter than the minimum are left out, and with none left it is an error.
    let short = Books {
        language: "fr".into(),
        min_book_words: 5_000,
    };
    assert!(short.read(dir.path()).is_err());
    assert!(source_named("gutenberg", "es").is_some());
}

#[test]
fn gutenberg_header_and_licence_are_left_out() {
    use allreads_core::text::blocks::{Block, BlockKind, Span, Style};
    let block = |text: &str| Block {
        kind: BlockKind::Paragraph,
        spans: vec![Span {
            text: text.into(),
            style: Style::default(),
        }],
    };
    let texts = |chapters: &[Vec<Block>]| -> Vec<Vec<String>> {
        chapters
            .iter()
            .map(|c| c.iter().map(Block::text).collect())
            .collect()
    };
    let book = vec![
        vec![
            block("The Project Gutenberg eBook of Doña Perfecta"),
            block("*** START OF THE PROJECT GUTENBERG EBOOK DOÑA PERFECTA ***"),
            block("Capítulo primero"),
        ],
        vec![block("Era una mañana.")],
        vec![
            block("Fin."),
            block("*** END OF THE PROJECT GUTENBERG EBOOK DOÑA PERFECTA ***"),
            block("Updated editions will replace the previous one."),
        ],
    ];
    assert_eq!(
        texts(&gutenberg_text(book)),
        [
            vec!["Capítulo primero"],
            vec!["Era una mañana."],
            vec!["Fin."]
        ]
    );
    // A book without the lines is kept whole.
    let plain = vec![vec![block("Hola."), block("Adiós.")]];
    assert_eq!(texts(&gutenberg_text(plain)), [vec!["Hola.", "Adiós."]]);
}

#[test]
fn readers_with_english_notes_are_recognised() {
    use allreads_core::word_tally::BookWord;
    let words = |pairs: &[(&str, u32)]| -> HashMap<String, BookWord> {
        pairs
            .iter()
            .map(|(key, count)| {
                (
                    (*key).to_string(),
                    BookWord {
                        count: *count,
                        lemma_key: None,
                        is_name: false,
                    },
                )
            })
            .collect()
    };
    // 4 % "the", "and" and "of": a Spanish reader for English students.
    assert!(mostly_english_notes(
        &words(&[("the", 20), ("of", 10), ("and", 10), ("casa", 960)]),
        1_000
    ));
    // A novel with a stray English phrase.
    assert!(!mostly_english_notes(
        &words(&[("the", 2), ("casa", 998)]),
        1_000
    ));
    assert!(!mostly_english_notes(&words(&[]), 0));
}
