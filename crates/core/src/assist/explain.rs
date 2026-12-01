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

/// The instructions every question carries.
fn system_prompt(request: &ExplainRequest) -> String {
    format!(
        "You help someone learning {source} by reading books. Answer in {answer}, briefly and \
         concretely, for a learner. Reply with one JSON object only, no other text, with these \
         string fields:\n\
         \"literal\": a word-for-word rendering into {answer},\n\
         \"natural\": how one would naturally say it in {answer},\n\
         \"why\": why the natural rendering differs from the literal one (empty if it does not),\n\
         \"grammar\": the grammar that matters here (forms, tenses, moods, agreement, word order, \
         pronouns), in a few short points,\n\
         \"expression\": if it is or contains an idiom, saying or set phrase, say so, give its \
         register (casual, literary, dated...) and a near-equivalent in {answer}; else empty.\n\
         Leave a field empty rather than guess. Quote {source} words in «».",
        source = request.source_name,
        answer = request.answer_name,
    )
}

/// The question itself.
fn user_prompt(request: &ExplainRequest) -> String {
    match request.kind {
        ExplainKind::Sentence => format!(
            "Explain this sentence: «{}»\nText around it: «{}»",
            request.text, request.context
        ),
        ExplainKind::Word | ExplainKind::Phrase => format!(
            "Explain «{}» in the sentence «{}».\nText around it: «{}»",
            request.text, request.sentence, request.context
        ),
    }
}

/// Reads the model's reply: the JSON object in it, or the reply as plain text.
fn parse(reply: &str) -> Explanation {
    let object = reply
        .find('{')
        .zip(reply.rfind('}'))
        .filter(|(start, end)| start < end)
        .and_then(|(start, end)| serde_json::from_str::<Value>(&reply[start..=end]).ok());
    let field = |value: &Value, name: &str| -> String {
        match &value[name] {
            Value::String(text) => text.trim().to_string(),
            // Some models give a list of points.
            Value::Array(items) => items
                .iter()
                .filter_map(|item| item.as_str().map(|s| format!("• {}", s.trim())))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        }
    };
    if let Some(value) = object.filter(Value::is_object) {
        let explanation = Explanation {
            literal: field(&value, "literal"),
            natural: field(&value, "natural"),
            why: field(&value, "why"),
            grammar: field(&value, "grammar"),
            expression: field(&value, "expression"),
            plain: String::new(),
        };
        if !explanation.is_empty() {
            return explanation;
        }
    }
    Explanation {
        plain: reply.trim().to_string(),
        ..Explanation::default()
    }
}

fn cache_key(provider: &str, model: &str, request: &ExplainRequest) -> ExplanationKey {
    ExplanationKey {
        text: request.text.trim().to_string(),
        context: request.context.trim().to_string(),
        source_lang: request.source_code.to_lowercase(),
        answer_lang: request.answer_code.to_lowercase(),
        kind: request.kind.name().to_string(),
        model: format!("{provider}/{model}"),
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
    Ok(parse(&reply))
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
