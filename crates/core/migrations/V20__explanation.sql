-- Answers from "Explain", so asking again is free and works offline.
CREATE TABLE explanation (
    text          TEXT NOT NULL,
    context       TEXT NOT NULL,
    source_lang   TEXT NOT NULL,
    answer_lang   TEXT NOT NULL,
    kind          TEXT NOT NULL,
    model         TEXT NOT NULL,
    answer        TEXT NOT NULL,
    created_at    INTEGER NOT NULL,
    PRIMARY KEY (text, context, source_lang, answer_lang, kind, model)
);
