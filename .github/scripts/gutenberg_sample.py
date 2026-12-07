#!/usr/bin/env python3
"""Picks a sample of books from a book list (gutenberg_books.py's output) for
word frequencies: `count` books spread evenly over the list (ordered by
Gutenberg number, so the same catalog gives the same sample), as
"<id> <EPUB link>" lines.

    python3 gutenberg_sample.py books.jsonl 300 sample.txt
"""

import json
import sys


def main() -> None:
    source, count, output = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    with open(source, encoding="utf-8") as lines:
        books = sorted((json.loads(line) for line in lines if line.strip()), key=lambda b: b["id"])
    step = max(1, len(books) / count) if books else 1
    picked = [books[int(i * step)] for i in range(min(count, len(books)))]
    with open(output, "w", encoding="utf-8") as out:
        for book in picked:
            out.write(f"{book['id']} {book['url']}\n")
    print(f"{output}: {len(picked)} of {len(books)} books")


if __name__ == "__main__":
    main()
