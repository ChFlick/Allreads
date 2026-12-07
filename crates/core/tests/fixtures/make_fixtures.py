"""Regenerates the EPUB test fixtures in this folder.

Run from anywhere: python3 make_fixtures.py
Outputs: tiny.epub (simple French book), layout.epub (tricky markup, creator
roles and a cover image), broken.epub (not a zip, for error handling),
sample.txt (a plain-text book) and frequencies.sqlite (a French dictionary
of made-up words with word frequencies, for the vocabulary check).
"""
import base64
import pathlib
import sqlite3
import zipfile

HERE = pathlib.Path(__file__).resolve().parent

CONTAINER = """<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"""

NAV = """<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><title>Table des matières</title></head>
<body>
  <nav epub:type="toc"><ol>
    <li><a href="chapter1.xhtml">Chapitre un</a></li>
    <li><a href="chapter2.xhtml">Chapitre deux</a></li>
  </ol></nav>
</body>
</html>"""


def xhtml(title, body):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>{title}</title></head>
<body>
{body}
</body>
</html>"""


# A 1x1 PNG, enough to test cover extraction.
COVER_PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
)


def opf(title, creators, identifier, cover=False, cover_page=False):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">{identifier}</dc:identifier>
    <dc:title>{title}</dc:title>
{creators}
    <dc:language>fr</dc:language>
    <meta property="dcterms:modified">2026-11-24T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="chapter2.xhtml" media-type="application/xhtml+xml"/>
{{cover_item}}
{{cover_page_item}}
  </manifest>
  <spine>
{{cover_page_ref}}
    <itemref idref="c1"/>
    <itemref idref="c2"/>
  </spine>
</package>""".replace("{cover_item}", COVER_ITEM if cover else "").replace(
        "{cover_page_item}", COVER_PAGE_ITEM if cover_page else ""
    ).replace("{cover_page_ref}", '    <itemref idref="coverpage"/>' if cover_page else "")


# An image-only page in the reading order, as many real EPUBs have; the
# reader must skip it.
COVER_PAGE_ITEM = (
    '    <item id="coverpage" href="coverpage.xhtml" media-type="application/xhtml+xml"/>'
)

COVER_ITEM = (
    '    <item id="cover" href="cover.png" media-type="image/png" properties="cover-image"/>'
)


def write_epub(name, files):
    with zipfile.ZipFile(HERE / name, "w") as z:
        z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip",
                   compress_type=zipfile.ZIP_STORED)
        for path, body in files.items():
            z.writestr(path, body, compress_type=zipfile.ZIP_DEFLATED)


TINY_FILES = {
    "META-INF/container.xml": CONTAINER,
    "OEBPS/content.opf": opf(
        "Le Petit Test",
        "    <dc:creator>Jean Exemple</dc:creator>",
        "allreads-test-fixture",
    ),
    "OEBPS/nav.xhtml": NAV,
    "OEBPS/chapter1.xhtml": xhtml("Chapitre un", """  <h1>Chapitre un</h1>
  <p>Il était une fois  un   homme   qui lisait.</p>
  <p>Le <i>livre</i> était <b>très</b> long.</p>
  <p>   </p>
  <p>L’homme s’arrêta.</p>"""),
    "OEBPS/chapter2.xhtml": xhtml("Chapitre deux", """  <h2>Chapitre deux</h2>
  <p>La suite commence ici.</p>"""),
}

LAYOUT_FILES = {
    "META-INF/container.xml": CONTAINER,
    "OEBPS/content.opf": opf(
        "Mise en page",
        # The illustrator is listed first, so the author must win on role.
        """    <dc:creator id="c1">Mara Illustratrice</dc:creator>
    <meta refines="#c1" property="role" scheme="marc:relators">ill</meta>
    <dc:creator id="c2">Jules Auteur</dc:creator>
    <meta refines="#c2" property="role" scheme="marc:relators">aut</meta>""",
        "allreads-layout-fixture",
        cover=True,
        cover_page=True,
    ),
    "OEBPS/coverpage.xhtml": xhtml("Couverture", '  <div><img src="cover.png" alt=""/></div>'),
    "OEBPS/cover.png": COVER_PNG,
    "OEBPS/nav.xhtml": NAV,
    "OEBPS/chapter1.xhtml": xhtml("Mise en page", """  Texte nu.
  <div class="chap">
    <div><p>Premier paragraphe &amp; co.</p></div>
    <div>Un<br/>deux</div>
    <script>var x = 1;</script>
    <style>p { color: red; }</style>
    <p>Il dit&#160;: oui.</p>
    <blockquote><p>Citation</p></blockquote>
    <ul><li>Un</li><li>Deux <i>trois</i></li></ul>
    <h3>   </h3>
  </div>"""),
    "OEBPS/chapter2.xhtml": xhtml("Fin", "  <div>Fin.</div>"),
}

# The dictionary's frequency tables, as allreads_core::dictionary::FREQUENCY_SCHEMA.
FREQUENCY_SCHEMA = """
CREATE TABLE frequency (rank INTEGER PRIMARY KEY, key TEXT NOT NULL, per_million REAL NOT NULL);
CREATE TABLE frequency_form (rank INTEGER NOT NULL, key TEXT NOT NULL, PRIMARY KEY (rank, key)) WITHOUT ROWID;
"""


def stand_in_words(count):
    """Made-up French-looking words of two to four random syllables: a sparse
    sample like a real vocabulary, so the check can splice made-up words from
    them (as it does from real ones)."""
    import random
    onsets = ["b", "d", "f", "g", "l", "m", "n", "p", "r", "s", "t", "v", "ch", "br", "tr", "pl"]
    vowels = ["a", "e", "i", "o", "u", "ou", "ai"]
    codas = ["", "", "", "r", "n", "s", "l"]
    rng = random.Random(2026)
    words, seen = [], set()
    while len(words) < count:
        word = "".join(rng.choice(onsets) + rng.choice(vowels) + rng.choice(codas) for _ in range(rng.randint(2, 4)))
        if word not in seen:
            seen.add(word)
            words.append(word)
    return words


def write_frequency_dictionary(name, words=3000):
    """A French dictionary (the app's format) of made-up words ranked by
    frequency, each meaning "<word>ish"; the most common has the extra form
    "extraform"."""
    path = HERE / name
    path.unlink(missing_ok=True)
    schema = (HERE / "../../src/dictionary/schema.sql").read_text(encoding="utf-8")
    conn = sqlite3.connect(path)
    conn.executescript(schema + FREQUENCY_SCHEMA)
    conn.executemany(
        "INSERT INTO meta (key, value) VALUES (?, ?)",
        [("format", "1"), ("pair", "fr-en"), ("built", "2026-11-27"), ("frequency_source", "Test words")],
    )
    for rank, key in enumerate(stand_in_words(words)):
        conn.execute("INSERT INTO entry (key, word, pos, ipa) VALUES (?, ?, 'noun', '')", (key, key))
        # A meaning of its own for each word, for the meaning questions.
        conn.execute(
            "INSERT INTO sense (entry_id, position, gloss) VALUES (last_insert_rowid(), 0, ?)",
            (f"{key}ish (a stand-in)",),
        )
        conn.execute("INSERT INTO frequency (rank, key, per_million) VALUES (?, ?, ?)", (rank, key, 1000.0 / (rank + 1)))
        conn.execute("INSERT INTO frequency_form (rank, key) VALUES (?, ?)", (rank, key))
    conn.execute("INSERT INTO frequency_form (rank, key) VALUES (0, 'extraform')")
    conn.execute("CREATE INDEX entry_key ON entry (key)")
    conn.commit()
    conn.execute("VACUUM")
    conn.close()


if __name__ == "__main__":
    write_epub("tiny.epub", TINY_FILES)
    write_epub("layout.epub", LAYOUT_FILES)
    (HERE / "broken.epub").write_text("this is not a zip archive\n", encoding="utf-8")
    (HERE / "sample.txt").write_text(
        "\ufeffLe premier paragraphe\r\ncontinue ici.\r\n\r\n\r\n  Le deuxième paragraphe.  \r\n",
        encoding="utf-8",
        newline="",
    )
    write_frequency_dictionary("frequencies.sqlite")
    print("fixtures written to", HERE)
