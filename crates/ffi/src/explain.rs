//! "Explain" with a language model (see `allreads_core::assist`).

use allreads_core::assist::{self as core, AiProvider, OpenAiCompatible};

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::app::App;
use crate::error::AllreadsError;

/// Which provider to ask.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AiProviderKind {
    OpenRouter,
    /// Google's Gemini API.
    Google,
    /// Any OpenAI-compatible API at `base_url` (a local model, or tests).
    OpenAiCompatible {
        base_url: String,
    },
}

impl AiProviderKind {
    fn client(&self, key: &str) -> OpenAiCompatible {
        match self {
            AiProviderKind::OpenRouter => OpenAiCompatible::openrouter(key),
            AiProviderKind::Google => OpenAiCompatible::google(key),
            AiProviderKind::OpenAiCompatible { base_url } => {
                OpenAiCompatible::with_base_url("openai-compatible", key, base_url)
            }
        }
    }
}

/// What is being explained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ExplainKind {
    Word,
    Phrase,
    Sentence,
}

/// A question for "Explain".
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ExplainInput {
    pub kind: ExplainKind,
    /// The word, phrase or sentence.
    pub text: String,
    /// The sentence it is in.
    pub sentence: String,
    /// The sentence with the ones around it.
    pub context: String,
    /// The book's language code.
    pub language_code: String,
    /// The language to answer in, e.g. `en`.
    pub answer_language: String,
}

/// An answer; empty sections are left out by the app. `plain` holds a reply
/// the model did not give in sections.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Explanation {
    pub literal: String,
    pub natural: String,
    pub why: String,
    pub grammar: String,
    pub expression: String,
    pub plain: String,
}

/// A model the provider offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AiModel {
    pub id: String,
    pub name: String,
    pub free: bool,
}

/// English names for the languages the app answers in, for the prompt.
fn known_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "English",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "nl" => "Dutch",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "ja" => "Japanese",
        "zh" => "Chinese",
        _ => return None,
    })
}

/// Gets an answer while it is written (see `App::explain_streaming`).
#[uniffi::export(with_foreign)]
pub trait ExplainListener: Send + Sync {
    /// The answer so far. Returns false to stop it (the screen closed).
    fn on_partial(&self, partial: Explanation) -> bool;
}

/// How often a growing answer is passed to Kotlin at most.
const PARTIAL_EVERY: Duration = Duration::from_millis(150);

impl From<core::Explanation> for Explanation {
    fn from(answer: core::Explanation) -> Self {
        Explanation {
            literal: answer.literal,
            natural: answer.natural,
            why: answer.why,
            grammar: answer.grammar,
            expression: answer.expression,
            plain: answer.plain,
        }
    }
}

impl App {
    /// The core's question for `input`, with the languages' names.
    fn explain_request(&self, input: ExplainInput) -> Result<core::ExplainRequest, AllreadsError> {
        let name_of = |code: &str| -> Result<String, AllreadsError> {
            Ok(match known_name(code) {
                Some(name) => name.to_string(),
                None => self
                    .db()?
                    .language(code)?
                    .map_or_else(|| code.to_string(), |language| language.name),
            })
        };
        Ok(core::ExplainRequest {
            kind: match input.kind {
                ExplainKind::Word => core::ExplainKind::Word,
                ExplainKind::Phrase => core::ExplainKind::Phrase,
                ExplainKind::Sentence => core::ExplainKind::Sentence,
            },
            source_name: name_of(&input.language_code)?,
            answer_name: name_of(&input.answer_language)?,
            text: input.text,
            sentence: input.sentence,
            context: input.context,
            source_code: input.language_code,
            answer_code: input.answer_language,
        })
    }

    /// A cached answer from any of `models`, unless `fresh`. The model can
    /// take many seconds, so the database is held only for the cache, never
    /// during the request.
    fn cached_answer(
        &self,
        client: &OpenAiCompatible,
        models: &[String],
        request: &core::ExplainRequest,
        fresh: bool,
    ) -> Result<Option<core::Explanation>, AllreadsError> {
        if fresh {
            return Ok(None);
        }
        let db = self.db()?;
        Ok(models
            .iter()
            .find_map(|model| core::cached(&db, client.name(), model, request)))
    }

    /// Caches a new answer; it is returned even if it cannot be cached.
    fn remember_answer(
        &self,
        client: &OpenAiCompatible,
        model: &str,
        request: &core::ExplainRequest,
        answer: &core::Explanation,
    ) {
        if let Ok(db) = self.db() {
            core::remember(&db, client.name(), model, request, answer);
        }
    }
}

#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Explains a word, phrase or sentence, from the cache unless `fresh`.
    /// `models` holds the chosen model, then its fallbacks: the next is asked
    /// when one is busy or down. The key is used for this call only, never stored.
    ///
    /// # Errors
    /// Returns `AiKeyRejected`, `AiNoCredits`, `AiRateLimited`,
    /// `AiUnavailable` or `AiFailed` from the service.
    pub fn explain(
        &self,
        input: ExplainInput,
        provider: AiProviderKind,
        models: Vec<String>,
        key: String,
        fresh: bool,
    ) -> Result<Explanation, AllreadsError> {
        let request = self.explain_request(input)?;
        let client = provider.client(&key);
        if let Some(answer) = self.cached_answer(&client, &models, &request, fresh)? {
            return Ok(answer.into());
        }
        let (answer, model) = core::ask_any(&client, &models, &request)?;
        self.remember_answer(&client, model, &request, &answer);
        Ok(answer.into())
    }

    /// As `explain`, but shows the answer while it is written: `listener`
    /// gets what has come so far, a few times a second, and can stop it.
    /// A cached answer is passed to it once.
    ///
    /// # Errors
    /// As for `explain`; a stopped answer is `AiFailed`.
    pub fn explain_streaming(
        &self,
        input: ExplainInput,
        provider: AiProviderKind,
        models: Vec<String>,
        key: String,
        fresh: bool,
        listener: Arc<dyn ExplainListener>,
    ) -> Result<Explanation, AllreadsError> {
        let request = self.explain_request(input)?;
        let client = provider.client(&key);
        if let Some(answer) = self.cached_answer(&client, &models, &request, fresh)? {
            let answer: Explanation = answer.into();
            listener.on_partial(answer.clone());
            return Ok(answer);
        }
        // Crossing into Kotlin for every few letters would be wasteful: pass
        // the answer on at most every PARTIAL_EVERY (the finished one follows).
        let mut last_sent: Option<Instant> = None;
        let mut on_partial = |partial: &core::Explanation| {
            let due = last_sent.is_none_or(|at| at.elapsed() >= PARTIAL_EVERY);
            if !due {
                return true;
            }
            last_sent = Some(Instant::now());
            listener.on_partial(partial.clone().into())
        };
        let (answer, model) = core::ask_streaming(&client, &models, &request, &mut on_partial)?;
        self.remember_answer(&client, model, &request, &answer);
        let answer: Explanation = answer.into();
        listener.on_partial(answer.clone());
        Ok(answer)
    }

    /// Checks that the provider accepts `key`, before it is saved.
    ///
    /// # Errors
    /// `AiKeyRejected` for a key it refuses; otherwise as for `explain`.
    pub fn check_ai_key(&self, provider: AiProviderKind, key: String) -> Result<(), AllreadsError> {
        Ok(provider.client(&key).check_key()?)
    }

    /// The models a provider offers, free ones first.
    ///
    /// # Errors
    /// As for `explain`.
    pub fn ai_models(
        &self,
        provider: AiProviderKind,
        key: String,
    ) -> Result<Vec<AiModel>, AllreadsError> {
        Ok(provider
            .client(&key)
            .models()?
            .into_iter()
            .map(|m| AiModel {
                id: m.id,
                name: m.name,
                free: m.free,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allreads_core::translate::mock_server::serve;

    #[test]
    fn an_explanation_is_asked_once_then_cached() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().display().to_string()).unwrap();
        let (url, server) = serve(&[
            (
                200,
                r#"{"choices":[{"message":{"content":"{\"natural\":\"while you're at it\"}"}}]}"#,
            ),
            (429, r#"{"error":{"message":"slow down"}}"#),
        ]);
        let provider = AiProviderKind::OpenAiCompatible { base_url: url };
        let input = ExplainInput {
            kind: ExplainKind::Phrase,
            text: "tant que tu y es".into(),
            sentence: "Et pourquoi pas, tant que tu y es !".into(),
            context: "Et pourquoi pas, tant que tu y es ! rigole Geoffroy.".into(),
            language_code: "fr".into(),
            answer_language: "en".into(),
        };
        let ask = |fresh| {
            app.explain(
                input.clone(),
                provider.clone(),
                vec!["m".into()],
                "k".into(),
                fresh,
            )
        };
        assert_eq!(ask(false).unwrap().natural, "while you're at it");
        assert_eq!(ask(false).unwrap().natural, "while you're at it");
        assert!(matches!(ask(true), Err(AllreadsError::AiRateLimited)));
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("learning French"));
    }

    struct Collect(std::sync::Mutex<Vec<String>>);

    impl ExplainListener for Collect {
        fn on_partial(&self, partial: Explanation) -> bool {
            self.0.lock().unwrap().push(partial.natural);
            true
        }
    }

    #[test]
    fn a_streamed_answer_reaches_the_listener_and_is_cached() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().display().to_string()).unwrap();
        let events = "data: {\"choices\":[{\"delta\":{\"content\":\"## natural\\nwhile \"}}]}\n\n\
                      data: {\"choices\":[{\"delta\":{\"content\":\"you're at it\"}}]}\n\n\
                      data: [DONE]\n\n";
        let (url, server) = serve(&[(200, events)]);
        let provider = AiProviderKind::OpenAiCompatible { base_url: url };
        let input = ExplainInput {
            kind: ExplainKind::Phrase,
            text: "tant que tu y es".into(),
            sentence: "Et pourquoi pas, tant que tu y es !".into(),
            context: String::new(),
            language_code: "fr".into(),
            answer_language: "en".into(),
        };
        let listener = Arc::new(Collect(std::sync::Mutex::new(Vec::new())));
        let answer = app
            .explain_streaming(
                input.clone(),
                provider.clone(),
                vec!["m".into()],
                "k".into(),
                false,
                listener.clone(),
            )
            .unwrap();
        assert_eq!(answer.natural, "while you're at it");
        let seen = listener.0.lock().unwrap().clone();
        // The first piece at once, the finished answer at the end.
        assert_eq!(seen.first().map(String::as_str), Some("while"));
        assert_eq!(seen.last().map(String::as_str), Some("while you're at it"));
        server.join().unwrap();

        // Asked again: from the cache, with no server, and the plain call finds it too.
        let again = app
            .explain_streaming(
                input.clone(),
                provider.clone(),
                vec!["m".into()],
                "k".into(),
                false,
                listener,
            )
            .unwrap();
        assert_eq!(again, answer);
        assert_eq!(
            app.explain(input, provider, vec!["m".into()], "k".into(), false)
                .unwrap(),
            answer
        );
    }
}
