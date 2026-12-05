#!/usr/bin/env python3
"""Turns Project Gutenberg's catalog (pg_catalog.csv.gz) into the book list
the `catalog` builder reads, one JSON object per line, for one language.

    curl -o pg_catalog.csv.gz https://www.gutenberg.org/cache/epub/feeds/pg_catalog.csv.gz
    python3 gutenberg_books.py pg_catalog.csv.gz de books.jsonl

Ids are Gutenberg's book numbers, so they stay the same between runs (and
never clash with Wikisource ids, which are large hashes). Only texts are
listed, not audio books.
"""

import csv
import gzip
import json
import re
import sys


def author_name(authors: str) -> str:
    """'Kafka, Franz, 1883-1924; Doe, Jane' -> 'Franz Kafka' (the first author)."""
    first = authors.split(";")[0].strip()
    parts = [p.strip() for p in first.split(",")]
    # Drop life dates and roles like "1883-1924" or "Translator".
    names = [p for p in parts if p and not re.search(r"\d", p)]
    if len(names) >= 2:
        return f"{names[1]} {names[0]}"
    return names[0] if names else ""


def main() -> None:
    source, language, output = sys.argv[1], sys.argv[2], sys.argv[3]
    opener = gzip.open if source.endswith(".gz") else open
    books = 0
    with opener(source, "rt", encoding="utf-8") as rows, open(output, "w", encoding="utf-8") as out:
        for row in csv.DictReader(rows):
            if row["Type"] != "Text" or row["Language"].strip() != language:
                continue
            number = int(row["Text#"])
            subjects = [s.strip() for s in row["Subjects"].split(";") if s.strip()]
            book = {
                "id": number,
                "title": " ".join(row["Title"].split()),
                "author": author_name(row["Authors"]),
                "subjects": subjects,
                "url": f"https://www.gutenberg.org/cache/epub/{number}/pg{number}.epub",
                "popularity": 0,
                "year": None,
            }
            out.write(json.dumps(book, ensure_ascii=False) + "\n")
            books += 1
    print(f"{output}: {books} {language} books from Project Gutenberg")


if __name__ == "__main__":
    main()
