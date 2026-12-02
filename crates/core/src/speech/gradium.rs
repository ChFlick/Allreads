//! Gradium: `POST /api/post/speech/tts` with an `x-api-key` header,
//! answering WAV. English, French, German, Spanish and Portuguese voices.
//! (The routes follow Gradium's own Python SDK.)

use serde_json::{json, Value};

use super::{
    check_status, http_agent, language_part, read, Audio, SpeechError, SpeechRequest, VoiceInfo,
    VoiceModel, VoiceProvider,
};

/// Gradium's API.
pub const GRADIUM_URL: &str = "https://api.gradium.ai/api";

/// A client for Gradium.
pub struct Gradium {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl Gradium {
    /// A client with this key.
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self::with_base_url(key, GRADIUM_URL)
    }

    /// A client that talks to `base_url` (for tests).
    #[must_use]
    pub fn with_base_url(key: &str, base_url: &str) -> Self {
        Gradium {
            key: key.trim().to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }
}

impl VoiceProvider for Gradium {
    fn name(&self) -> &'static str {
        "gradium"
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let mut body = json!({
            "voice_id": request.voice,
            "text": request.text,
            "output_format": "wav",
            "only_audio": true,
        });
        if !request.model.trim().is_empty() {
            body["model_name"] = json!(request.model.trim());
        }
        let (status, bytes) = read(
            self.agent
                .post(format!("{}/post/speech/tts", self.base_url))
                .header("x-api-key", &self.key)
                .send_json(&body),
        )?;
        check_status(status, &bytes)?;
        if bytes.is_empty() {
            return Err(SpeechError::BadResponse("no audio in the answer".into()));
        }
        // An error can come back as JSON with a success status.
        if bytes.first() == Some(&b'{') {
            return Err(SpeechError::BadResponse(
                String::from_utf8_lossy(&bytes).chars().take(200).collect(),
            ));
        }
        Ok(Audio {
            bytes: super::fix_wav_lengths(bytes),
            extension: "wav",
        })
    }

    fn voices(&self, language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
        let (status, bytes) = read(
            self.agent
                .get(format!(
                    "{}/voices/?limit=0&include_catalog=1",
                    self.base_url
                ))
                .header("x-api-key", &self.key)
                .call(),
        )?;
        check_status(status, &bytes)?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|e| SpeechError::BadResponse(e.to_string()))?;
        // A list, or a list under a key.
        let list = value
            .as_array()
            .or_else(|| value["voices"].as_array())
            .or_else(|| value["items"].as_array())
            .or_else(|| value["data"].as_array())
            .ok_or_else(|| SpeechError::BadResponse("no voice list".into()))?;
        let wanted = language_part(language);
        let mut voices: Vec<VoiceInfo> = list
            .iter()
            .filter_map(|voice| {
                let id = ["uid", "voice_uid", "voice_id", "id"]
                    .iter()
                    .find_map(|field| voice[*field].as_str())?;
                Some(VoiceInfo {
                    id: id.to_string(),
                    name: voice["name"].as_str().unwrap_or(id).to_string(),
                    language: voice["language"].as_str().map(str::to_string),
                })
            })
            // Gradium's voices each speak one language.
            .filter(|voice| {
                wanted.is_empty()
                    || voice
                        .language
                        .as_deref()
                        .is_none_or(|l| language_part(l) == wanted)
            })
            .collect();
        voices.sort_by_key(|v| v.name.to_lowercase());
        Ok(voices)
    }

    fn check_key(&self) -> Result<(), SpeechError> {
        if self.key.is_empty() {
            return Err(SpeechError::Unauthorized);
        }
        let (status, bytes) = read(
            self.agent
                .get(format!("{}/usages/credits", self.base_url))
                .header("x-api-key", &self.key)
                .call(),
        )?;
        check_status(status, &bytes)
    }

    /// Gradium has one speech model.
    fn models(&self) -> Result<Vec<VoiceModel>, SpeechError> {
        Ok(vec![VoiceModel {
            id: "default".into(),
            name: "Default".into(),
            description: "Gradium's speech model.".into(),
            languages: vec![
                "en".into(),
                "fr".into(),
                "de".into(),
                "es".into(),
                "pt".into(),
            ],
        }])
    }
}
