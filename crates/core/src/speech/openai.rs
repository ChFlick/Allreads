//! A speech server speaking OpenAI's `/audio/speech`: on the reader's own
//! network (Kokoro-FastAPI, LocalAI, openedai-speech and others) or OpenAI
//! itself. The address includes the API's root, e.g.
//! `http://192.168.1.20:8880/v1`; a key is optional.

use serde_json::{json, Value};

use super::{
    check_status, http_agent, read, Audio, SpeechError, SpeechRequest, VoiceInfo, VoiceModel,
    VoiceProvider,
};

/// The model asked for when none is chosen; local servers mostly ignore it.
pub const DEFAULT_MODEL: &str = "tts-1";

/// OpenRouter's API, which offers speech models (Fish Audio, HeyGen…) the same way.
pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";

/// OpenRouter's free speech model, used when none is chosen there.
pub const OPENROUTER_DEFAULT_MODEL: &str = "fish-audio/s2.1-pro-free:free";

/// A client for an OpenAI-compatible speech server.
pub struct OpenAiSpeech {
    /// "openrouter" for OpenRouter, whose model list holds every kind of model.
    name: &'static str,
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl OpenAiSpeech {
    /// A client for the server at `base_url`, with an optional key.
    #[must_use]
    pub fn new(base_url: &str, key: &str) -> Self {
        OpenAiSpeech {
            name: "openai-compatible",
            key: key.trim().to_string(),
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }

    /// A client for OpenRouter's speech models with this key.
    #[must_use]
    pub fn openrouter(key: &str) -> Self {
        Self::openrouter_at(OPENROUTER_URL, key)
    }

    /// A client for OpenRouter's speech models at `base_url` (for tests).
    #[must_use]
    pub fn openrouter_at(base_url: &str, key: &str) -> Self {
        OpenAiSpeech {
            name: "openrouter",
            ..Self::new(base_url, key)
        }
    }

    fn with_key(
        &self,
        request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        if self.key.is_empty() {
            request
        } else {
            request.header("Authorization", format!("Bearer {}", self.key))
        }
    }
}

impl VoiceProvider for OpenAiSpeech {
    fn name(&self) -> &'static str {
        self.name
    }

    /// Two servers may offer voices of the same name: the address keeps
    /// their audio apart.
    fn cache_name(&self) -> String {
        format!("{} {}", self.name, self.base_url)
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let usual = if self.name == "openrouter" {
            OPENROUTER_DEFAULT_MODEL
        } else {
            DEFAULT_MODEL
        };
        let model = if request.model.trim().is_empty() {
            usual
        } else {
            request.model.trim()
        };
        let mut body = json!({
            "model": model,
            "input": request.text,
            "response_format": "mp3",
        });
        // Optional where the model has a default voice (OpenRouter's Fish Audio).
        if !request.voice.trim().is_empty() {
            body["voice"] = json!(request.voice.trim());
        }
        let mut post = self.agent.post(format!("{}/audio/speech", self.base_url));
        if !self.key.is_empty() {
            post = post.header("Authorization", format!("Bearer {}", self.key));
        }
        let (status, bytes) = read(post.send_json(&body))?;
        check_status(status, &bytes)?;
        if bytes.is_empty() {
            return Err(SpeechError::BadResponse("no audio in the answer".into()));
        }
        Ok(Audio {
            bytes,
            extension: "mp3",
        })
    }

    /// The server's voices, where it lists them (`/audio/voices`, as
    /// Kokoro-FastAPI does); otherwise none, and a voice is typed by name.
    fn voices(&self, _language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
        let (status, bytes) = read(
            self.with_key(self.agent.get(format!("{}/audio/voices", self.base_url)))
                .call(),
        )?;
        if status == 404 || status == 405 {
            return Ok(Vec::new());
        }
        check_status(status, &bytes)?;
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            return Ok(Vec::new());
        };
        let list = value
            .as_array()
            .or_else(|| value["voices"].as_array())
            .cloned()
            .unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|voice| {
                let id = voice
                    .as_str()
                    .or_else(|| voice["id"].as_str())
                    .or_else(|| voice["name"].as_str())?;
                Some(VoiceInfo {
                    id: id.to_string(),
                    name: voice["name"].as_str().unwrap_or(id).to_string(),
                    language: voice["language"].as_str().map(str::to_string),
                })
            })
            .collect())
    }

    /// The server can be reached and does not refuse the key.
    fn check_key(&self) -> Result<(), SpeechError> {
        let (status, bytes) = read(
            self.with_key(self.agent.get(format!("{}/models", self.base_url)))
                .call(),
        )?;
        if status == 404 || status == 405 {
            return Ok(());
        }
        check_status(status, &bytes)
    }

    /// The server's models (`/models`, as OpenAI lists them), where it has the list.
    fn models(&self) -> Result<Vec<VoiceModel>, SpeechError> {
        let (status, bytes) = read(
            self.with_key(self.agent.get(format!("{}/models", self.base_url)))
                .call(),
        )?;
        if status == 404 || status == 405 {
            return Ok(Vec::new());
        }
        check_status(status, &bytes)?;
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            return Ok(Vec::new());
        };
        let list = value["data"]
            .as_array()
            .or_else(|| value.as_array())
            .cloned()
            .unwrap_or_default();
        let openrouter = self.name == "openrouter";
        let mut models: Vec<VoiceModel> = list
            .iter()
            // OpenRouter lists every kind of model: keep those that speak.
            .filter(|model| !openrouter || speaks(model))
            .filter_map(|model| {
                let id = model["id"].as_str().or_else(|| model.as_str())?;
                Some(VoiceModel {
                    id: id.to_string(),
                    name: model["name"].as_str().unwrap_or(id).to_string(),
                    description: model["description"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(160)
                        .collect(),
                    languages: Vec::new(),
                })
            })
            .collect();
        if openrouter {
            // The free ones first.
            models.sort_by_key(|m| (!m.id.ends_with(":free"), m.name.to_lowercase()));
            if models.is_empty() {
                models.push(VoiceModel {
                    id: OPENROUTER_DEFAULT_MODEL.into(),
                    name: "Fish Audio S2.1 Pro (free)".into(),
                    description: "Free, 80+ languages, the language is taken from the text.".into(),
                    languages: Vec::new(),
                });
            }
        }
        Ok(models)
    }
}

/// Whether an OpenRouter model turns text into speech (its output is audio).
fn speaks(model: &Value) -> bool {
    model["architecture"]["output_modalities"]
        .as_array()
        .is_some_and(|out| {
            out.iter()
                .any(|m| matches!(m.as_str(), Some("audio" | "speech")))
        })
        || model["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("fish-audio/"))
}
