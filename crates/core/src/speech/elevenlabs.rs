//! ElevenLabs: `POST /v1/text-to-speech/{voice}` with an `xi-api-key`
//! header, answering MP3. Its multilingual models speak French with any of
//! its voices.

use serde_json::{json, Value};

use super::{
    check_status, http_agent, language_part, read, Audio, SpeechError, SpeechRequest, VoiceInfo,
    VoiceProvider,
};

/// ElevenLabs' API.
pub const ELEVENLABS_URL: &str = "https://api.elevenlabs.io/v1";

/// The model used when none is chosen: natural and multilingual.
pub const DEFAULT_MODEL: &str = "eleven_multilingual_v2";

/// A client for ElevenLabs.
pub struct ElevenLabs {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl ElevenLabs {
    /// A client with this key.
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self::with_base_url(key, ELEVENLABS_URL)
    }

    /// A client that talks to `base_url` (for tests).
    #[must_use]
    pub fn with_base_url(key: &str, base_url: &str) -> Self {
        ElevenLabs {
            key: key.trim().to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }
}

impl VoiceProvider for ElevenLabs {
    fn name(&self) -> &'static str {
        "elevenlabs"
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let model = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        let body = json!({ "text": request.text, "model_id": model });
        let (status, bytes) = read(
            self.agent
                .post(format!(
                    "{}/text-to-speech/{}?output_format=mp3_44100_128",
                    self.base_url, request.voice
                ))
                .header("xi-api-key", &self.key)
                .header("Accept", "audio/mpeg")
                .send_json(&body),
        )?;
        check_status(status, &bytes)?;
        if bytes.is_empty() {
            return Err(SpeechError::BadResponse("no audio in the answer".into()));
        }
        Ok(Audio {
            bytes,
            extension: "mp3",
        })
    }

    fn voices(&self, language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
        let (status, bytes) = read(
            self.agent
                .get(format!("{}/voices", self.base_url))
                .header("xi-api-key", &self.key)
                .call(),
        )?;
        check_status(status, &bytes)?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|e| SpeechError::BadResponse(e.to_string()))?;
        let list = value["voices"]
            .as_array()
            .ok_or_else(|| SpeechError::BadResponse("no voice list".into()))?;
        let mut voices: Vec<VoiceInfo> = list
            .iter()
            .filter_map(|voice| {
                Some(VoiceInfo {
                    id: voice["voice_id"].as_str()?.to_string(),
                    name: voice["name"].as_str().unwrap_or("").to_string(),
                    language: voice["labels"]["language"]
                        .as_str()
                        .or_else(|| voice["fine_tuning"]["language"].as_str())
                        .map(str::to_string),
                })
            })
            .collect();
        // Every voice speaks every language with a multilingual model; those
        // made in this language sound most native, so they come first.
        let wanted = language_part(language);
        voices.sort_by_key(|v| {
            (
                v.language.as_deref().map(language_part) != Some(wanted.clone()),
                v.name.to_lowercase(),
            )
        });
        Ok(voices)
    }

    fn check_key(&self) -> Result<(), SpeechError> {
        if self.key.is_empty() {
            return Err(SpeechError::Unauthorized);
        }
        self.voices("").map(|_| ())
    }
}
