//! Help from a language model ("Explain"), behind one small trait so
//! providers can be added or swapped. Prompts, parsing and the cache sit
//! above the trait and know nothing about the provider.
//!
//! Only OpenRouter is implemented, through the OpenAI-compatible API that
//! most hosts and local servers share. The API key is passed in per call
//! from the Android Keystore; it is never stored or logged.

pub mod explain;
pub mod openai;

use std::time::Duration;

use thiserror::Error;

pub use explain::{
    ask, ask_any, ask_streaming, cached, explain, parse_sections, remember, ExplainKind,
    ExplainRequest, Explanation,
};
pub use openai::OpenAiCompatible;

/// Errors from a model provider. None of them contain the API key.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum AiError {
    #[error("could not reach the AI service: {0}")]
    Network(String),
    #[error("the AI service rejected the API key")]
    Unauthorized,
    /// The account has no credits left for a paid model.
    #[error("the AI service needs credits for this model")]
    NoCredits,
    /// Too many requests (free models allow few); try again in a moment.
    #[error("the AI service is busy; try again in a moment")]
    RateLimited,
    #[error("the AI service answered HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("unexpected answer from the AI service: {0}")]
    BadResponse(String),
    /// The answer was stopped on purpose (the screen asking for it closed).
    #[error("the answer was stopped")]
    Cancelled,
}

impl AiError {
    /// A failure another model may not have: the service is overloaded or
    /// down, rate-limits this model, cannot be reached, or no longer offers
    /// it. A rejected key or missing credits are not: another model of the
    /// same provider would fail the same way.
    #[must_use]
    pub fn worth_another_model(&self) -> bool {
        match self {
            AiError::Network(_) | AiError::RateLimited => true,
            AiError::Http { status, .. } => *status == 404 || *status == 408 || *status >= 500,
            AiError::Unauthorized
            | AiError::NoCredits
            | AiError::BadResponse(_)
            | AiError::Cancelled => false,
        }
    }
}

/// One question for a model: instructions and the question itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatRequest<'a> {
    /// The model's id at the provider, e.g. `meta-llama/llama-3.3-70b-instruct:free`.
    pub model: &'a str,
    pub system: &'a str,
    pub user: &'a str,
}

/// A model a provider offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModel {
    pub id: String,
    pub name: String,
    /// Costs nothing to use (with the provider's rate limits).
    pub free: bool,
}

/// A language model provider.
pub trait AiProvider {
    /// A stable name, used in the cache key together with the model.
    fn name(&self) -> &'static str;

    /// Asks the model and returns its reply as text.
    ///
    /// # Errors
    /// Returns an `AiError` if the service cannot be reached or refuses.
    fn complete(&self, request: &ChatRequest) -> Result<String, AiError>;

    /// Asks the model and passes its reply on piece by piece as it is
    /// written, until `on_text` returns false (which stops it with
    /// `Cancelled`). Returns the whole reply. Without its own way to do this,
    /// a provider passes the whole reply at once.
    ///
    /// # Errors
    /// As for `complete`, or `Cancelled`.
    fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_text: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, AiError> {
        let reply = self.complete(request)?;
        if on_text(&reply) {
            Ok(reply)
        } else {
            Err(AiError::Cancelled)
        }
    }

    /// Checks that the key is accepted, before it is saved. Listing models
    /// is no check: OpenRouter lists them for any key.
    ///
    /// # Errors
    /// Returns `Unauthorized` for a key the service refuses, or another
    /// `AiError` if it cannot be asked.
    fn check_key(&self) -> Result<(), AiError>;

    /// The models it offers, free ones first, then by name.
    ///
    /// # Errors
    /// Returns an `AiError` if the list cannot be fetched.
    fn models(&self) -> Result<Vec<AiModel>, AiError>;
}

/// The HTTP client for model providers: models can take a while to answer,
/// so the timeout is longer than for translation.
pub(crate) fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}
