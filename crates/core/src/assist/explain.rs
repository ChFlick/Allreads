//! "Explain": what a word, phrase or sentence means here, why it translates
//! the way it does, its grammar, and whether it is a set expression.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AiError, AiProvider, ChatRequest};
use crate::db::explanation_cache::ExplanationKey;
use crate::db::Database;

/// What is being explained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplainKind {
    /// One word, in its sentence.
    Word,
    /// Several words the reader selected, in their sentence.
    Phrase,
    /// A whole sentence.
    Sentence,
}

impl ExplainKind {
    fn name(self) -> &'static str {
        match self {
            ExplainKind::Word => "word",
            ExplainKind::Phrase => "phrase",
            ExplainKind::Sentence => "sentence",
        }
    }
}

/// A question for "Explain".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplainRequest {
    pub kind: ExplainKind,
    /// The word, phrase or sentence.
    pub text: String,
    /// The sentence it is in (the sentence itself for `Sentence`).
    pub sentence: String,
    /// The sentence with the ones around it, for meaning.
    pub context: String,
    /// The book's language: code and name ("fr", "French").
    pub source_code: String,
    pub source_name: String,
    /// The language to answer in.
    pub answer_code: String,
    pub answer_name: String,
}

/// An answer. When the model did not answer in the asked format, `plain`
/// holds its reply and the sections are empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Explanation {
    /// A word-for-word rendering.
    pub literal: String,
    /// How one would say it naturally.
    pub natural: String,
    /// Why the natural translation is not the literal one.
    pub why: String,
    /// The grammar that matters here.
    pub grammar: String,
    /// An idiom, saying or set phrase: what it is, its register, an equivalent.
    pub expression: String,
    pub plain: String,
}

impl Explanation {
    fn is_empty(&self) -> bool {
        [
            &self.literal,
            &self.natural,
            &self.why,
            &self.grammar,
            &self.expression,
            &self.plain,
        ]
        .iter()
        .all(|s| s.trim().is_empty())
    }
}

/// The version of the prompt, part of the cache key: answers to an older
/// prompt are asked again rather than shown in the old shape.
const PROMPT_VERSION: u32 = 2;

/// The instructions every question carries.
fn system_prompt(request: &ExplainRequest) -> String {
    format!(
        "You help someone learning {source} by reading books. Answer in {answer}, briefly and \
         concretely, for a learner. Reply with one JSON object only, no other text, with these \
         fields:\n\
         \"literal\": a word-for-word rendering into {answer} (a string),\n\
         \"natural\": the one most natural way to say it in {answer} (a string),\n\
         \"why\": why the natural rendering differs from the literal one, as a list of at most \
         3 short points (empty list if it does not),\n\
         \"grammar\": the grammar that matters here (forms, tenses, moods, agreement, word order, \
         pronouns), as a list of at most 3 short points,\n\
         \"expression\": if it is or contains an idiom, saying or set phrase, say so, give its \
         register (casual, literary, dated...) and a near-equivalent in {answer}, in one or two \
         sentences; else empty.\n\
         Each point is one idea in at most 20 words. Mark {source} words and phrases with \
         asterisks, like *on a*; write {answer} meanings plainly, without quotes. Do not offer \
         alternatives with slashes. Skip punctuation, dialogue dashes and speaker tags. Leave a \
         field empty rather than guess.",
        source = request.source_name,
        answer = request.answer_name,
    )
}

/// The question itself. A word saved without a sentence (an import) is
/// asked about on its own.
fn user_prompt(request: &ExplainRequest) -> String {
    let around =
        if request.context.trim().is_empty() || request.context.trim() == request.sentence.trim() {
            String::new()
        } else {
            format!("\nText around it: «{}»", request.context.trim())
        };
    match request.kind {
        ExplainKind::Sentence => format!("Explain this sentence: «{}»{around}", request.text),
        ExplainKind::Word | ExplainKind::Phrase if request.sentence.trim().is_empty() => {
            format!("Explain «{}» (no sentence is given).", request.text)
        }
        ExplainKind::Word | ExplainKind::Phrase => format!(
            "Explain «{}» in the sentence «{}».{around}",
            request.text, request.sentence
        ),
    }
}

/// The sections a reply's JSON object is read from.
const FIELDS: [&str; 5] = ["literal", "natural", "why", "grammar", "expression"];

/// Reads the model's reply: the first JSON object in it, or the reply as
/// plain text. An object with nothing in it is no answer.
fn parse(reply: &str) -> Result<Explanation, AiError> {
    // The first brace that starts a complete JSON object; text around it is
    // ignored, so a stray brace in a preamble ("{word}") does not hide the answer.
    let object = reply.match_indices('{').find_map(|(start, _)| {
        serde_json::Deserializer::from_str(&reply[start..])
            .into_iter::<Value>()
            .next()
            .and_then(Result::ok)
            .filter(|value| FIELDS.iter().any(|field| value.get(field).is_some()))
    });
    let Some(value) = object else {
        let plain = reply.trim().to_string();
        if plain.is_empty() {
            return Err(AiError::BadResponse(
                "the model gave an empty answer".into(),
            ));
        }
        return Ok(Explanation {
            plain,
            ..Explanation::default()
        });
    };
    let explanation = Explanation {
        literal: flatten(&value["literal"]),
        natural: flatten(&value["natural"]),
        why: flatten(&value["why"]),
        grammar: flatten(&value["grammar"]),
        expression: flatten(&value["expression"]),
        plain: String::new(),
    };
    if explanation.is_empty() {
        return Err(AiError::BadResponse(
            "the model gave an empty answer".into(),
        ));
    }
    Ok(explanation)
}

/// A section as text: a string as it is, a list or an object as points.
fn flatten(value: &Value) -> String {
    match value {
        // Points the model ran together in one string go on lines of their own.
        Value::String(text) => text.trim().replace(" • ", "\n• "),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => items
            .iter()
            .map(flatten)
            .filter(|item| !item.is_empty())
            .map(|item| format!("• {item}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, item)| (name, flatten(item)))
            .filter(|(_, item)| !item.is_empty())
            .map(|(name, item)| format!("• {name}: {item}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Bool(_) | Value::Null => String::new(),
    }
}

fn cache_key(provider: &str, model: &str, request: &ExplainRequest) -> ExplanationKey {
    ExplanationKey {
        text: request.text.trim().to_string(),
        context: request.context.trim().to_string(),
        source_lang: request.source_code.to_lowercase(),
        answer_lang: request.answer_code.to_lowercase(),
        kind: request.kind.name().to_string(),
        model: format!("{provider}/{model}#{PROMPT_VERSION}"),
    }
}

/// The cached answer to `request` from `provider`'s `model`, if any. A cache
/// that cannot be read counts as empty.
#[must_use]
pub fn cached(
    db: &Database,
    provider: &str,
    model: &str,
    request: &ExplainRequest,
) -> Option<Explanation> {
    let stored = db
        .cached_explanation(&cache_key(provider, model, request))
        .ok()??;
    serde_json::from_str(&stored).ok()
}

/// Asks the model, without the cache. Call it without holding the database:
/// a model can take many seconds.
///
/// # Errors
/// Returns an `AiError` if the provider fails.
pub fn ask(
    provider: &dyn AiProvider,
    model: &str,
    request: &ExplainRequest,
) -> Result<Explanation, AiError> {
    let system = system_prompt(request);
    let user = user_prompt(request);
    let reply = provider.complete(&ChatRequest {
        model,
        system: &system,
        user: &user,
    })?;
    parse(&reply)
}

/// Asks the first of `models`, and the next one whenever a model fails in a
/// way another may not (see [`AiError::worth_another_model`]). Returns the
/// answer with the model that gave it, or the last model's error.
///
/// # Errors
/// Returns an `AiError` if every model fails, or the first that fails for
/// good (a rejected key, no credits). No models is a `BadResponse`.
pub fn ask_any<'m>(
    provider: &dyn AiProvider,
    models: &'m [String],
    request: &ExplainRequest,
) -> Result<(Explanation, &'m str), AiError> {
    let mut last = AiError::BadResponse("no model is chosen".into());
    for model in models {
        match ask(provider, model, request) {
            Ok(answer) => return Ok((answer, model)),
            Err(error) if error.worth_another_model() => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

/// Caches an answer; a cache that cannot be written only costs a new request later.
pub fn remember(
    db: &Database,
    provider: &str,
    model: &str,
    request: &ExplainRequest,
    answer: &Explanation,
) {
    if let Ok(json) = serde_json::to_string(answer) {
        let _ = db.store_explanation(&cache_key(provider, model, request), &json);
    }
}

/// Explains `request` with `model`, from the cache unless `fresh` asks for a
/// new answer. A new answer is cached.
///
/// # Errors
/// Returns an `AiError` if the provider fails.
pub fn explain(
    provider: &dyn AiProvider,
    db: &Database,
    model: &str,
    request: &ExplainRequest,
    fresh: bool,
) -> Result<Explanation, AiError> {
    if !fresh {
        if let Some(answer) = cached(db, provider.name(), model, request) {
            return Ok(answer);
        }
    }
    let answer = ask(provider, model, request)?;
    remember(db, provider.name(), model, request, &answer);
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::assist::AiModel;
    use crate::db::tests_support::test_database;

    /// Answers with fixed replies and remembers the questions.
    struct Fake {
        replies: RefCell<Vec<Result<String, AiError>>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(replies: Vec<Result<String, AiError>>) -> Self {
            Fake {
                replies: RefCell::new(replies),
                asked: RefCell::new(Vec::new()),
            }
        }
    }

    impl AiProvider for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn complete(&self, request: &ChatRequest) -> Result<String, AiError> {
            self.asked
                .borrow_mut()
                .push(format!("{}\n{}", request.system, request.user));
            let mut replies = self.replies.borrow_mut();
            if replies.is_empty() {
                return Err(AiError::BadResponse("no reply left".into()));
            }
            replies.remove(0)
        }
        fn check_key(&self) -> Result<(), AiError> {
            Ok(())
        }
        fn models(&self) -> Result<Vec<AiModel>, AiError> {
            Ok(Vec::new())
        }
    }

    fn request(kind: ExplainKind) -> ExplainRequest {
        ExplainRequest {
            kind,
            text: "tant que tu y es".into(),
            sentence: "Et pourquoi pas Choucroute, tant que tu y es !".into(),
            context: "Et pourquoi pas Choucroute, tant que tu y es ! rigole Geoffroy.".into(),
            source_code: "fr".into(),
            source_name: "French".into(),
            answer_code: "en".into(),
            answer_name: "English".into(),
        }
    }

    #[test]
    fn a_json_answer_fills_the_sections_and_is_cached() {
        let db = test_database();
        let fake = Fake::new(vec![Ok(r#"Sure! ```json
            {"literal":"as long as you are there","natural":"while you're at it",
             "why":"A set phrase.","grammar":["y: there","es: être, 2nd sg."],
             "expression":"Casual idiom."}
            ```"#
            .into())]);
        let answer = explain(&fake, &db, "m", &request(ExplainKind::Phrase), false).unwrap();
        assert_eq!(answer.natural, "while you're at it");
        assert_eq!(answer.grammar, "• y: there\n• es: être, 2nd sg.");
        assert!(answer.plain.is_empty());
        let asked = fake.asked.borrow()[0].clone();
        assert!(asked.contains("learning French"));
        assert!(asked.contains("Answer in English"));
        assert!(asked.contains("«tant que tu y es» in the sentence"));

        // The same question again comes from the cache: no reply is left to give.
        assert_eq!(
            explain(&fake, &db, "m", &request(ExplainKind::Phrase), false).unwrap(),
            answer
        );
        // Another model is another question.
        assert!(explain(&fake, &db, "other", &request(ExplainKind::Phrase), false).is_err());
    }

    #[test]
    fn a_reply_that_is_not_json_is_kept_as_plain_text() {
        let db = test_database();
        let fake = Fake::new(vec![Ok("It means 'while you're at it'.".into())]);
        let answer = explain(&fake, &db, "m", &request(ExplainKind::Sentence), false).unwrap();
        assert_eq!(answer.plain, "It means 'while you're at it'.");
        assert!(fake.asked.borrow()[0].contains("Explain this sentence"));
    }

    #[test]
    fn odd_replies_are_read_or_refused() {
        let section = |reply: &str| parse(reply).map(|e| e.grammar);
        assert_eq!(
            section(r#"{"grammar":{"tense":"present","mood":"indicative"}} and {more}"#),
            Ok("• mood: indicative\n• tense: present".into())
        );
        assert_eq!(
            parse(r#"About {tant}: {"natural":"while you're at it"}"#).map(|e| e.natural),
            Ok("while you're at it".into())
        );
        assert!(parse(r#"{"literal":"","natural":""}"#).is_err());
        assert!(parse("   ").is_err());
    }

    #[test]
    fn a_busy_model_falls_back_to_the_next_but_a_rejected_key_does_not() {
        let request = request(ExplainKind::Phrase);
        let models = ["a".to_string(), "b".to_string(), "c".to_string()];
        let fake = Fake::new(vec![
            Err(AiError::Http {
                status: 503,
                message: "overloaded".into(),
            }),
            Err(AiError::RateLimited),
            Ok(r#"{"natural":"while you're at it"}"#.into()),
        ]);
        let (answer, model) = ask_any(&fake, &models, &request).unwrap();
        assert_eq!(
            (answer.natural.as_str(), model),
            ("while you're at it", "c")
        );
        assert!(fake.asked.borrow()[2].contains("tant que"));

        let fake = Fake::new(vec![Err(AiError::Unauthorized), Ok("never".into())]);
        assert_eq!(
            ask_any(&fake, &models, &request).unwrap_err(),
            AiError::Unauthorized
        );
        assert_eq!(fake.asked.borrow().len(), 1);

        let fake = Fake::new(vec![Err(AiError::RateLimited); 3]);
        assert_eq!(
            ask_any(&fake, &models, &request).unwrap_err(),
            AiError::RateLimited
        );
    }

    #[test]
    fn points_run_together_go_on_lines_of_their_own() {
        let answer =
            parse(r#"{"grammar":"• *on* takes *a* • *la* goes first","why":["one","two"]}"#)
                .unwrap();
        assert_eq!(answer.grammar, "• *on* takes *a*\n• *la* goes first");
        assert_eq!(answer.why, "• one\n• two");
    }

    #[test]
    fn a_word_without_a_sentence_is_asked_about_on_its_own() {
        let mut alone = request(ExplainKind::Word);
        alone.sentence = String::new();
        alone.context = String::new();
        assert_eq!(
            user_prompt(&alone),
            "Explain «tant que tu y es» (no sentence is given)."
        );
    }

    #[test]
    fn fresh_asks_again_and_errors_are_not_cached() {
        let db = test_database();
        let fake = Fake::new(vec![
            Err(AiError::RateLimited),
            Ok(r#"{"natural":"one"}"#.into()),
            Ok(r#"{"natural":"two"}"#.into()),
        ]);
        let ask = |fresh| explain(&fake, &db, "m", &request(ExplainKind::Word), fresh);
        assert_eq!(ask(false), Err(AiError::RateLimited));
        assert_eq!(ask(false).unwrap().natural, "one");
        assert_eq!(ask(true).unwrap().natural, "two");
        assert_eq!(ask(false).unwrap().natural, "two");
    }
}
