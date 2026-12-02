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

/// A client for an OpenAI-compatible speech server.
pub struct OpenAiSpeech {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl OpenAiSpeech {
    /// A client for the server at `base_url`, with an optional key.
    #[must_use]
    pub fn new(base_url: &str, key: &str) -> Self {
        OpenAiSpeech {
            key: key.trim().to_string(),
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            agent: http_agent(),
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
        "openai-compatible"
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let model = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        let body = json!({
            "model": model,
            "input": request.text,
            "voice": request.voice,
            "response_format": "mp3",
        });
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
        Ok(list
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str().or_else(|| model.as_str())?;
                Some(VoiceModel {
                    id: id.to_string(),
                    name: id.to_string(),
                    description: String::new(),
                    languages: Vec::new(),
                })
            })
            .collect())
    }
}
