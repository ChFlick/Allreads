//! Builds a dictionary from a tiny hand-written extract and checks what lands in it.

use std::path::PathBuf;

use rusqlite::Connection;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-fr.jsonl")
}

fn built() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("fr-en.sqlite");
    let counts = allreads_dictgen::build(
        &fixture(),
        &output,
        "fr",
        "fr-en",
        "2026-11-25",
        &allreads_dictgen::Kind::Dictionary,
    )
    .unwrap();
    // lit (noun), lire and rigoler (verbs), l'homme, bon ben; the form-of entries and the German one are not headwords.
    assert_eq!(counts.entries, 5);
    let conn = Connection::open(&output).unwrap();
    (dir, conn)
}

fn rows(conn: &Connection, sql: &str, key: &str) -> Vec<String> {
    let mut statement = conn.prepare(sql).unwrap();
    statement
        .query_map([key], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn headwords_keep_their_meanings_and_pronunciation() {
    let (_dir, conn) = built();
    let glosses = rows(
        &conn,
        "SELECT e.pos || ' ' || e.ipa || ' ' || s.gloss FROM entry e JOIN sense s ON s.entry_id = e.id
         WHERE e.key = ?1 ORDER BY e.id, s.position",
        "lit",
    );
    assert_eq!(glosses, ["noun /li/ bed", "noun /li/ layer"]);
    // A sub-sense keeps only its own, specific gloss, and repeats are dropped.
    assert_eq!(
        rows(
            &conn,
            "SELECT s.gloss FROM entry e JOIN sense s ON s.entry_id = e.id WHERE e.key = ?1",
            "lire"
        ),
        ["to read", "to read aloud"]
    );
}

#[test]
fn synonyms_are_kept_once_without_thesaurus_links() {
    let (_dir, conn) = built();
    let synonyms = rows(
        &conn,
        "SELECT y.word FROM entry e JOIN synonym y ON y.entry_id = e.id WHERE e.key = ?1 ORDER BY y.position",
        "lit",
    );
    assert_eq!(synonyms, ["couche", "couchette"]);
}

#[test]
fn forms_point_to_their_lemma_once_with_their_tags() {
    let (_dir, conn) = built();
    let lit = rows(
        &conn,
        "SELECT lemma || ': ' || tags FROM form WHERE key = ?1",
        "lit",
    );
    // Listed both in lit's own entry and in lire's table: one row.
    assert_eq!(lit, ["lire: indicative present singular third-person"]);
    assert_eq!(
        rows(
            &conn,
            "SELECT lemma || ': ' || tags FROM form WHERE key = ?1",
            "lits"
        ),
        ["lit: plural"]
    );
    // Table placeholders, phrases and the lemma itself are not forms.
    for junk in ["fr-conj-auto", "lire", "avoir + past participle"] {
        assert!(
            rows(&conn, "SELECT lemma FROM form WHERE key = ?1", junk).is_empty(),
            "{junk}"
        );
    }
}

#[test]
fn a_form_keeps_each_reading_from_its_lemma_s_table() {
    let (_dir, conn) = built();
    // rigoler's table has one cell per reading. The form's own page lumps them
    // all into one reading, which must not replace the precise ones.
    assert_eq!(
        rows(
            &conn,
            "SELECT lemma || ': ' || tags FROM form WHERE key = ?1",
            "rigole"
        ),
        ["rigoler: first-person indicative present singular; first-person present singular subjunctive; imperative present second-person singular; indicative present singular third-person; present singular subjunctive third-person"]
    );
}

#[test]
fn a_form_with_no_table_keeps_its_sense_reading() {
    let (_dir, conn) = built();
    // lue is a participle that lire's table does not list, so its page is the only source.
    assert_eq!(
        rows(
            &conn,
            "SELECT lemma || ': ' || tags FROM form WHERE key = ?1",
            "lue"
        ),
        ["lire: feminine participle past singular"]
    );
}

#[test]
fn keys_match_the_app_s_term_keys() {
    let (_dir, conn) = built();
    // Lower case, the elided "L’" keyed as its full word, as the reader's tokens are.
    assert_eq!(
        rows(&conn, "SELECT word FROM entry WHERE key = ?1", "le homme"),
        ["L’Homme"]
    );
}

#[test]
fn the_file_says_what_it_is() {
    let (_dir, conn) = built();
    let meta = rows(
        &conn,
        "SELECT key || '=' || value FROM meta WHERE key != ?1 ORDER BY key",
        "source",
    );
    assert_eq!(
        meta,
        ["built=2026-11-25", "entries=5", "format=1", "pair=fr-en"]
    );
}

#[test]
fn a_broken_line_names_its_number() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bad.jsonl");
    std::fs::write(
        &input,
        "{\"word\": \"a\", \"lang_code\": \"fr\"}\nnot json\n",
    )
    .unwrap();
    let error = allreads_dictgen::build(
        &input,
        &dir.path().join("out.sqlite"),
        "fr",
        "fr-en",
        "x",
        &allreads_dictgen::Kind::Dictionary,
    )
    .unwrap_err();
    assert!(error.starts_with("line 2:"), "{error}");
}

#[test]
fn a_gzipped_extract_is_read_too() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("tiny.jsonl.gz");
    let mut gz = flate2::write::GzEncoder::new(
        std::fs::File::create(&input).unwrap(),
        flate2::Compression::fast(),
    );
    gz.write_all(&std::fs::read(fixture()).unwrap()).unwrap();
    gz.finish().unwrap();
    let counts = allreads_dictgen::build(
        &input,
        &dir.path().join("out.sqlite"),
        "fr",
        "fr-en",
        "x",
        &allreads_dictgen::Kind::Dictionary,
    )
    .unwrap();
    assert_eq!(counts.entries, 5);
}

#[test]
fn definitions_keep_words_the_dictionary_to_english_knows() {
    let (dir, _conn) = built();
    let edition = dir.path().join("frwiktionary.jsonl");
    std::fs::write(
        &edition,
        [
            r#"{"title": "quelqu'un", "redirect": "quelqu’un", "pos": "hard-redirect"}"#,
            r#"{"word": "lit", "pos": "noun", "lang_code": "fr", "senses": [{"glosses": ["Meuble sur lequel on se couche."]}]}"#,
            r#"{"word": "lire", "pos": "verb", "lang_code": "fr", "senses": [{"glosses": ["Deviner."], "raw_tags": ["Figuré"]}]}"#,
            r#"{"word": "lisait", "pos": "verb", "lang_code": "fr", "senses": [{"glosses": ["Imparfait de lire."], "tags": ["form-of"], "form_of": [{"word": "lire"}]}]}"#,
            r#"{"word": "palimpseste", "pos": "noun", "lang_code": "fr", "senses": [{"glosses": ["Parchemin réécrit."]}]}"#,
            r#"{"word": "Paris", "pos": "name", "lang_code": "fr", "senses": [{"glosses": ["Capitale de la France."]}]}"#,
            r#"{"word": "lit", "pos": "noun", "lang_code": "en", "senses": [{"glosses": ["Allumé."]}]}"#,
        ]
        .join("\n"),
    )
    .unwrap();
    let known = allreads_dictgen::known_words(&dir.path().join("fr-en.sqlite"), "fr").unwrap();
    let output = dir.path().join("fr-fr.sqlite");
    let counts = allreads_dictgen::build(
        &edition,
        &output,
        "fr",
        "fr-fr",
        "2026-12-07 10:00",
        &allreads_dictgen::Kind::Definitions {
            known: Some(&known),
        },
    )
    .unwrap();
    // lit and lire: not the form, the unknown word, the name or the English entry.
    assert_eq!((counts.entries, counts.forms), (2, 0));
    let conn = Connection::open(&output).unwrap();
    let gloss = "SELECT s.gloss FROM entry e JOIN sense s ON s.entry_id = e.id WHERE e.key = ?1";
    assert_eq!(rows(&conn, gloss, "lire"), ["(Figuré) Deviner."]);
    assert_eq!(
        rows(&conn, gloss, "lit"),
        ["Meuble sur lequel on se couche."]
    );
    assert_eq!(
        rows(&conn, "SELECT value FROM meta WHERE key = ?1", "pair"),
        ["fr-fr"]
    );
}
