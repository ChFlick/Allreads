//! The OpenAI-compatible chat API, as OpenRouter (and many other hosts and
//! local servers) offer it: `POST /chat/completions` with a bearer key, and
//! `GET /models`.

use std::io::{self, BufRead};

use serde_json::{json, Value};

use super::{http_agent, AiError, AiModel, AiProvider, ChatRequest};

/// OpenRouter's API.
pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
/// Google's Gemini API, through its OpenAI-compatible endpoint.
pub const GOOGLE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

/// How a host is told to keep a model's thinking short: answers come much
/// sooner, and an explanation needs little reasoning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Thinking {
    /// Not sent: the host's own default.
    Default,
    /// OpenAI's `reasoning_effort: "low"`, which Google's endpoint also reads.
    ReasoningEffort,
    /// OpenRouter's `reasoning: {"effort": "low"}`, passed on to models that
    /// think and ignored by those that do not.
    OpenRouter,
}

/// A client for an OpenAI-compatible API.
pub struct OpenAiCompatible {
    name: &'static str,
    /// The path that only answers for a valid key: OpenRouter's `/key`; other
    /// hosts' `/models`, which OpenAI and most others guard.
    key_path: &'static str,
    /// Google lists its models without prices; its free tier covers every
    /// chat model, so they all count as free, and models that do not chat
    /// (embeddings, speech, images) are left out.
    google_models: bool,
    /// How this host is asked to think little before answering.
    thinking: Thinking,
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl OpenAiCompatible {
    /// A client for OpenRouter with this key.
    #[must_use]
    pub fn openrouter(key: &str) -> Self {
        OpenAiCompatible {
            key_path: "/key",
            thinking: Thinking::OpenRouter,
            ..Self::with_base_url("openrouter", key, OPENROUTER_URL)
        }
    }

    /// A client for Google's Gemini API with this key.
    #[must_use]
    pub fn google(key: &str) -> Self {
        OpenAiCompatible {
            google_models: true,
            thinking: Thinking::ReasoningEffort,
            ..Self::with_base_url("google", key, GOOGLE_URL)
        }
    }

    /// A client that talks to `base_url` (for tests, or another host).
    #[must_use]
    pub fn with_base_url(name: &'static str, key: &str, base_url: &str) -> Self {
        OpenAiCompatible {
            name,
            key_path: "/models",
            google_models: false,
            thinking: Thinking::Default,
            key: key.trim().to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }

    /// The status and body of a finished request.
    fn read(
        response: Result<ureq::http::Response<ureq::Body>, impl std::fmt::Display>,
    ) -> Result<(u16, String), AiError> {
        let mut response = response.map_err(|e| AiError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| AiError::Network(e.to_string()))?;
        Ok((status, body))
    }
}

/// True when an error body is about the thinking setting.
fn mentions_thinking(body: &str) -> bool {
    let message = error_message(body).to_lowercase();
    message.contains("reasoning") || message.contains("thinking")
}

impl OpenAiCompatible {
    /// The body of a chat request, with `thinking` kept short as this host is
    /// told to, and the answer sent in pieces when `stream` is set.
    fn chat_body(request: &ChatRequest, thinking: Thinking, stream: bool) -> Value {
        let mut body = json!({
            "model": request.model,
            "messages": [
                {"role": "system", "content": request.system},
                {"role": "user", "content": request.user},
            ],
            "temperature": 0.2,
        });
        match thinking {
            Thinking::Default => {}
            Thinking::ReasoningEffort => body["reasoning_effort"] = json!("low"),
            Thinking::OpenRouter => body["reasoning"] = json!({"effort": "low"}),
        }
        if stream {
            body["stream"] = json!(true);
        }
        body
    }

    /// Sends a chat request; the response is not read yet.
    fn send_chat(&self, body: &Value) -> Result<ureq::http::Response<ureq::Body>, AiError> {
        self.agent
            .post(format!("{}/chat/completions", self.base_url))
            .header("Authorization", format!("Bearer {}", self.key))
            .header("X-Title", "Allreads")
            .send_json(body)
            .map_err(|e| AiError::Network(e.to_string()))
    }

    /// Sends a chat request and reads the whole answer.
    fn post_chat(
        &self,
        request: &ChatRequest,
        thinking: Thinking,
    ) -> Result<(u16, String), AiError> {
        Self::read(self.send_chat(&Self::chat_body(request, thinking, false)))
    }

    /// Sends a chat request whose answer comes in pieces. An error status is
    /// read whole and returned as `Err((status, body))` for the caller to judge.
    fn open_stream(
        &self,
        request: &ChatRequest,
        thinking: Thinking,
    ) -> Result<Result<ureq::http::Response<ureq::Body>, (u16, String)>, AiError> {
        let response = self.send_chat(&Self::chat_body(request, thinking, true))?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(Ok(response));
        }
        let (status, body) = Self::read(Ok::<_, AiError>(response))?;
        Ok(Err((status, body)))
    }
}

/// Reads an answer sent in pieces (server-sent events: `data: {…}` lines,
/// ending with `data: [DONE]`), passing each piece of text to `on_text`
/// until it returns false. Returns the whole text.
///
/// # Errors
/// `Network` if the connection breaks (also when it ends before the answer
/// is finished), `Cancelled` if `on_text` stopped it, or the error the
/// service sent in the middle of the answer.
pub(crate) fn read_stream(
    reader: impl io::Read,
    on_text: &mut dyn FnMut(&str) -> bool,
) -> Result<String, AiError> {
    let mut text = String::new();
    // `[DONE]` or a `finish_reason` says the answer is whole; a connection
    // that just ends without either broke off, and its half answer must not be cached.
    let mut finished = false;
    for line in io::BufReader::new(reader).lines() {
        let line = line.map_err(|e| AiError::Network(e.to_string()))?;
        // Blank lines end an event; lines starting with ':' keep the connection open.
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            finished = true;
            break;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(message) = event["error"]["message"].as_str() {
            let code = event["error"]["code"]
                .as_u64()
                .and_then(|c| u16::try_from(c).ok());
            return Err(match code {
                Some(429) => AiError::RateLimited,
                Some(status) => AiError::Http {
                    status,
                    message: message.to_string(),
                },
                None => AiError::BadResponse(message.to_string()),
            });
        }
        if event["choices"][0]["finish_reason"].is_string() {
            finished = true;
        }
        let piece = event["choices"][0]["delta"]["content"]
            .as_str()
            .unwrap_or("");
        if piece.is_empty() {
            continue;
        }
        text.push_str(piece);
        if !on_text(piece) {
            return Err(AiError::Cancelled);
        }
    }
    if !finished {
        return Err(AiError::Network("the answer broke off".into()));
    }
    if text.trim().is_empty() {
        return Err(AiError::BadResponse("no reply in the answer".into()));
    }
    Ok(text)
}

/// Turns an error status into an `AiError`, with the service's message.
fn check_status(status: u16, body: &str) -> Result<(), AiError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let message = error_message(body);
    Err(match status {
        401 | 403 => AiError::Unauthorized,
        // Google answers a wrong key with 400 "API key not valid".
        400 if message.to_lowercase().contains("api key") => AiError::Unauthorized,
        402 => AiError::NoCredits,
        429 => AiError::RateLimited,
        _ => AiError::Http { status, message },
    })
}

/// `error.message` from the body (Google may wrap it in a list), or the
/// start of the body.
fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            let error = if v.is_array() {
                &v[0]["error"]
            } else {
                &v["error"]
            };
            error["message"].as_str().map(str::to_string)
        })
        .unwrap_or_else(|| body.chars().take(200).collect())
}

impl AiProvider for OpenAiCompatible {
    fn name(&self) -> &'static str {
        self.name
    }

    fn complete(&self, request: &ChatRequest) -> Result<String, AiError> {
        let (status, text) = match self.post_chat(request, self.thinking) {
            // A model that does not take the thinking setting is asked again without it.
            Ok((400, body)) if self.thinking != Thinking::Default && mentions_thinking(&body) => {
                self.post_chat(request, Thinking::Default)?
            }
            other => other?,
        };
        check_status(status, &text)?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| AiError::BadResponse(e.to_string()))?;
        // OpenRouter can answer 200 with an error from the model's host.
        if let Some(message) = value["error"]["message"].as_str() {
            let code = value["error"]["code"]
                .as_u64()
                .and_then(|c| u16::try_from(c).ok());
            return Err(match code {
                Some(429) => AiError::RateLimited,
                Some(status) => AiError::Http {
                    status,
                    message: message.to_string(),
                },
                None => AiError::BadResponse(message.to_string()),
            });
        }
        value["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_string)
            .filter(|reply| !reply.trim().is_empty())
            .ok_or_else(|| AiError::BadResponse("no reply in the answer".into()))
    }

    fn complete_streaming(
        &self,
        request: &ChatRequest,
        on_text: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, AiError> {
        let opened = match self.open_stream(request, self.thinking)? {
            // A model that does not take the thinking setting is asked again without it.
            Err((400, body)) if self.thinking != Thinking::Default && mentions_thinking(&body) => {
                self.open_stream(request, Thinking::Default)?
            }
            other => other,
        };
        match opened {
            Ok(mut response) => read_stream(response.body_mut().as_reader(), on_text),
            Err((status, body)) => {
                check_status(status, &body)?;
                Err(AiError::Http {
                    status,
                    message: error_message(&body),
                })
            }
        }
    }

    fn check_key(&self) -> Result<(), AiError> {
        if self.key.is_empty() {
            return Err(AiError::Unauthorized);
        }
        let (status, text) = Self::read(
            self.agent
                .get(format!("{}{}", self.base_url, self.key_path))
                .header("Authorization", format!("Bearer {}", self.key))
                .call(),
        )?;
        // A key without credits is still a key; free models work with it.
        if status == 402 {
            return Ok(());
        }
        check_status(status, &text)
    }

    fn models(&self) -> Result<Vec<AiModel>, AiError> {
        let (status, text) = Self::read(
            self.agent
                .get(format!("{}/models", self.base_url))
                .header("Authorization", format!("Bearer {}", self.key))
                .call(),
        )?;
        check_status(status, &text)?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| AiError::BadResponse(e.to_string()))?;
        let data = value["data"]
            .as_array()
            .ok_or_else(|| AiError::BadResponse("no model list".into()))?;
        let is_zero = |price: &Value| {
            price
                .as_str()
                .and_then(|p| p.parse::<f64>().ok())
                .or_else(|| price.as_f64())
                .is_some_and(|p| p == 0.0)
        };
        let mut models: Vec<AiModel> = data
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str()?;
                if self.google_models {
                    return google_model(id);
                }
                let name = model["name"].as_str().unwrap_or(id).to_string();
                let pricing = &model["pricing"];
                let free = is_zero(&pricing["prompt"]) && is_zero(&pricing["completion"]);
                Some(AiModel {
                    id: id.to_string(),
                    name,
                    free,
                })
            })
            .collect();
        models.sort_by(|a, b| b.free.cmp(&a.free).then_with(|| a.name.cmp(&b.name)));
        Ok(models)
    }
}

/// A Gemini chat model from Google's list (ids like `models/gemini-2.5-flash`),
/// or `None` for one that does not chat.
fn google_model(id: &str) -> Option<AiModel> {
    let id = id.strip_prefix("models/").unwrap_or(id);
    let skip = ["embedding", "tts", "image", "audio", "live"];
    if !id.starts_with("gemini") || skip.iter().any(|word| id.contains(word)) {
        return None;
    }
    // "gemini-2.5-flash" → "Gemini 2.5 Flash"
    let name = id
        .split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(AiModel {
        id: id.to_string(),
        name,
        free: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::mock_server::{serve, serve_once};

    fn request() -> ChatRequest<'static> {
        ChatRequest {
            model: "some/model:free",
            system: "Be brief.",
            user: "Explain « chat ».",
        }
    }

    #[test]
    fn a_reply_is_returned_and_the_request_is_well_formed() {
        let (url, server) = serve_once(
            200,
            r#"{"choices":[{"message":{"role":"assistant","content":"A cat."}}]}"#,
        );
        let client = OpenAiCompatible::with_base_url("test", "sk-secret", &url);
        assert_eq!(client.complete(&request()).unwrap(), "A cat.");
        let raw = server.join().unwrap();
        assert!(raw.starts_with("POST /chat/completions"));
        assert!(raw.contains("Bearer sk-secret"));
        let body: Value = serde_json::from_str(&raw[raw.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body["model"], "some/model:free");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "Explain « chat ».");
    }

    fn body_of(raw: &str) -> Value {
        serde_json::from_str(&raw[raw.find("\r\n\r\n").unwrap() + 4..]).unwrap()
    }

    #[test]
    fn thinking_is_kept_low_as_each_host_reads_it() {
        let reply = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
        for (thinking, field, value) in [
            (Thinking::ReasoningEffort, "reasoning_effort", json!("low")),
            (Thinking::OpenRouter, "reasoning", json!({"effort": "low"})),
        ] {
            let (url, server) = serve_once(200, reply);
            let client = OpenAiCompatible {
                thinking,
                ..OpenAiCompatible::with_base_url("test", "k", &url)
            };
            client.complete(&request()).unwrap();
            assert_eq!(body_of(&server.join().unwrap())[field], value);
        }
        let (url, server) = serve_once(200, reply);
        OpenAiCompatible::with_base_url("test", "k", &url)
            .complete(&request())
            .unwrap();
        let body = body_of(&server.join().unwrap());
        assert!(body.get("reasoning_effort").is_none() && body.get("reasoning").is_none());
    }

    #[test]
    fn a_model_that_refuses_the_thinking_setting_is_asked_without_it() {
        let (url, server) = serve(&[
            (
                400,
                r#"{"error":{"message":"reasoning_effort is not supported by this model"}}"#,
            ),
            (200, r#"{"choices":[{"message":{"content":"ok"}}]}"#),
        ]);
        let client = OpenAiCompatible {
            thinking: Thinking::ReasoningEffort,
            ..OpenAiCompatible::with_base_url("test", "k", &url)
        };
        assert_eq!(client.complete(&request()).unwrap(), "ok");
        let raw = server.join().unwrap();
        assert!(body_of(&raw[1]).get("reasoning_effort").is_none());
    }

    #[test]
    fn an_answer_in_pieces_is_passed_on_as_it_comes() {
        let events = ": OPENROUTER PROCESSING\n\n\
            data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n\
            data: {\"choices\":[{\"delta\":{\"content\":\"## natural\\nwhile \"}}]}\n\n\
            data: {\"choices\":[{\"delta\":{\"content\":\"you're at it\"}}]}\n\n\
            data: [DONE]\n\n";
        let (url, server) = serve_once(200, events);
        let client = OpenAiCompatible {
            thinking: Thinking::ReasoningEffort,
            ..OpenAiCompatible::with_base_url("test", "k", &url)
        };
        let mut pieces = Vec::new();
        let reply = client
            .complete_streaming(&request(), &mut |piece| {
                pieces.push(piece.to_string());
                true
            })
            .unwrap();
        assert_eq!(reply, "## natural\nwhile you're at it");
        assert_eq!(pieces, ["## natural\nwhile ", "you're at it"]);
        let body = body_of(&server.join().unwrap());
        assert_eq!(body["stream"], true);
        assert_eq!(body["reasoning_effort"], "low");
    }

    #[test]
    fn a_stream_can_be_stopped_or_break_with_an_error() {
        let piece = "data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n";
        assert_eq!(
            read_stream(format!("{piece}{piece}").as_bytes(), &mut |_| false),
            Err(AiError::Cancelled)
        );
        let broken =
            format!("{piece}data: {{\"error\":{{\"message\":\"Overloaded\",\"code\":503}}}}\n\n");
        assert_eq!(
            read_stream(broken.as_bytes(), &mut |_| true),
            Err(AiError::Http {
                status: 503,
                message: "Overloaded".into()
            })
        );
        assert!(read_stream("data: [DONE]\n".as_bytes(), &mut |_| true).is_err());
        // Ended without [DONE] or a finish_reason: broken off, not a whole answer.
        assert_eq!(
            read_stream(piece.as_bytes(), &mut |_| true),
            Err(AiError::Network("the answer broke off".into()))
        );
        let ended = format!(
            "{piece}data: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\n"
        );
        assert_eq!(read_stream(ended.as_bytes(), &mut |_| true), Ok("a".into()));
    }

    #[test]
    fn a_refused_stream_is_an_error_like_any_other() {
        let (url, server) = serve_once(429, r#"{"error":{"message":"Slow down"}}"#);
        let client = OpenAiCompatible::with_base_url("test", "k", &url);
        assert_eq!(
            client.complete_streaming(&request(), &mut |_| true),
            Err(AiError::RateLimited)
        );
        server.join().unwrap();
    }

    #[test]
    fn errors_are_told_apart_and_never_hold_the_key() {
        for (status, body, expected) in [
            (
                401,
                r#"{"error":{"message":"No auth"}}"#,
                AiError::Unauthorized,
            ),
            (
                402,
                r#"{"error":{"message":"Credits"}}"#,
                AiError::NoCredits,
            ),
            (
                429,
                r#"{"error":{"message":"Slow down"}}"#,
                AiError::RateLimited,
            ),
            (
                200,
                r#"{"error":{"message":"Provider busy","code":429}}"#,
                AiError::RateLimited,
            ),
            (
                500,
                r#"{"error":{"message":"Oops"}}"#,
                AiError::Http {
                    status: 500,
                    message: "Oops".into(),
                },
            ),
        ] {
            let (url, server) = serve_once(status, body);
            let client = OpenAiCompatible::with_base_url("test", "sk-secret", &url);
            let error = client.complete(&request()).unwrap_err();
            server.join().unwrap();
            assert!(!error.to_string().contains("sk-secret"));
            assert_eq!(error, expected, "{status} {body}");
        }
    }

    #[test]
    fn a_key_is_checked_where_it_must_be_valid() {
        let (url, server) = serve_once(200, r#"{"data":{"label":"sk-or-…"}}"#);
        let client = OpenAiCompatible {
            key_path: "/key",
            ..OpenAiCompatible::with_base_url("test", "sk-good", &url)
        };
        client.check_key().unwrap();
        let raw = server.join().unwrap();
        assert!(raw.starts_with("GET /key"));
        assert!(raw.contains("Bearer sk-good"));

        let (url, server) = serve_once(401, r#"{"error":{"message":"No auth"}}"#);
        let client = OpenAiCompatible::with_base_url("test", "sk-typo", &url);
        assert_eq!(client.check_key(), Err(AiError::Unauthorized));
        assert!(server.join().unwrap().starts_with("GET /models"));

        let blank = OpenAiCompatible::with_base_url("test", "  ", "http://127.0.0.1:9");
        assert_eq!(blank.check_key(), Err(AiError::Unauthorized));
    }

    #[test]
    fn google_lists_its_chat_models_as_free_and_names_them() {
        let (url, server) = serve_once(
            200,
            r#"{"object":"list","data":[
                {"id":"models/gemini-2.5-flash","object":"model","owned_by":"google"},
                {"id":"models/text-embedding-004","object":"model"},
                {"id":"models/gemini-2.5-flash-preview-tts","object":"model"},
                {"id":"models/gemini-2.5-pro","object":"model"}
            ]}"#,
        );
        let client = OpenAiCompatible {
            google_models: true,
            ..OpenAiCompatible::with_base_url("google", "k", &url)
        };
        let models = client.models().unwrap();
        server.join().unwrap();
        let listed: Vec<(&str, &str, bool)> = models
            .iter()
            .map(|m| (m.id.as_str(), m.name.as_str(), m.free))
            .collect();
        assert_eq!(
            listed,
            [
                ("gemini-2.5-flash", "Gemini 2.5 Flash", true),
                ("gemini-2.5-pro", "Gemini 2.5 Pro", true)
            ]
        );
    }

    #[test]
    fn a_wrong_google_key_is_rejected() {
        let (url, server) = serve_once(
            400,
            r#"[{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}]"#,
        );
        let client = OpenAiCompatible::with_base_url("google", "typo", &url);
        assert_eq!(client.check_key(), Err(AiError::Unauthorized));
        server.join().unwrap();
    }

    #[test]
    fn free_models_come_first() {
        let (url, server) = serve_once(
            200,
            r#"{"data":[
                {"id":"b/paid","name":"Paid","pricing":{"prompt":"0.000001","completion":"0.000002"}},
                {"id":"a/free:free","name":"Zed (free)","pricing":{"prompt":"0","completion":"0"}},
                {"id":"c/free","name":"Alpha (free)","pricing":{"prompt":"0","completion":"0"}}
            ]}"#,
        );
        let client = OpenAiCompatible::with_base_url("test", "k", &url);
        let models = client.models().unwrap();
        assert!(server.join().unwrap().starts_with("GET /models"));
        let ids: Vec<(&str, bool)> = models.iter().map(|m| (m.id.as_str(), m.free)).collect();
        assert_eq!(
            ids,
            [("c/free", true), ("a/free:free", true), ("b/paid", false)]
        );
    }
}
