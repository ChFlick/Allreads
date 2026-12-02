//! MiniMax: `POST /v1/t2a_v2` with a Bearer key, answering JSON with the
//! audio as hex. The language is given as `language_boost`, which helps a
//! lone word; voices from `POST /v1/get_voice`. Errors come back as HTTP 200
//! with a `base_resp.status_code`.

use serde_json::{json, Value};

use super::{
    check_status, http_agent, language_part, read, Audio, SpeechError, SpeechRequest, VoiceInfo,
    VoiceModel, VoiceProvider,
};

/// MiniMax's international API.
pub const MINIMAX_URL: &str = "https://api.minimax.io/v1";

/// The model used when none is chosen: the latest high-quality one.
pub const DEFAULT_MODEL: &str = "speech-2.8-hd";

/// MiniMax's speech models (it has no endpoint listing them), newest first.
const MODELS: [(&str, &str, &str); 8] = [
    (
        "speech-2.8-hd",
        "Speech 2.8 HD",
        "The latest, most natural model.",
    ),
    (
        "speech-2.8-turbo",
        "Speech 2.8 Turbo",
        "The latest fast model.",
    ),
    (
        "speech-2.6-hd",
        "Speech 2.6 HD",
        "Natural, with low latency.",
    ),
    (
        "speech-2.6-turbo",
        "Speech 2.6 Turbo",
        "Faster and cheaper.",
    ),
    (
        "speech-02-hd",
        "Speech 02 HD",
        "An earlier high-quality model.",
    ),
    (
        "speech-02-turbo",
        "Speech 02 Turbo",
        "An earlier fast model.",
    ),
    (
        "speech-01-hd",
        "Speech 01 HD",
        "The first high-quality model.",
    ),
    (
        "speech-01-turbo",
        "Speech 01 Turbo",
        "The first fast model.",
    ),
];

/// A client for MiniMax.
pub struct MiniMax {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl MiniMax {
    /// A client with this key.
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self::with_base_url(key, MINIMAX_URL)
    }

    /// A client that talks to `base_url` (for tests).
    #[must_use]
    pub fn with_base_url(key: &str, base_url: &str) -> Self {
        MiniMax {
            key: key.trim().to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }

    /// Posts `body` to `route` and returns the JSON answer, with MiniMax's
    /// own error codes turned into `SpeechError`s.
    fn post(&self, route: &str, body: &Value) -> Result<Value, SpeechError> {
        let (status, bytes) = read(
            self.agent
                .post(format!("{}/{route}", self.base_url))
                .header("Authorization", format!("Bearer {}", self.key))
                .send_json(body),
        )?;
        check_status(status, &bytes)?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|e| SpeechError::BadResponse(e.to_string()))?;
        let code = value["base_resp"]["status_code"].as_i64().unwrap_or(0);
        if code != 0 {
            let message = value["base_resp"]["status_msg"]
                .as_str()
                .unwrap_or("")
                .to_string();
            return Err(match code {
                1004 | 2049 => SpeechError::Unauthorized,
                1008 => SpeechError::NoCredits,
                1002 | 1039 => SpeechError::RateLimited,
                _ => SpeechError::Http {
                    status: u16::try_from(code).unwrap_or(u16::MAX),
                    message,
                },
            });
        }
        Ok(value)
    }
}

/// MiniMax's name for a language, for `language_boost`; "auto" for others.
fn boost(language: &str) -> &'static str {
    match language_part(language).as_str() {
        "fr" => "French",
        "en" => "English",
        "de" => "German",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "pl" => "Polish",
        "ru" => "Russian",
        "ja" => "Japanese",
        "zh" => "Chinese",
        "ko" => "Korean",
        _ => "auto",
    }
}

/// Bytes from a hex string, or `None` if it is not hex.
fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

impl VoiceProvider for MiniMax {
    fn name(&self) -> &'static str {
        "minimax"
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let model = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        let body = json!({
            "model": model,
            "text": request.text,
            "stream": false,
            "voice_setting": { "voice_id": request.voice, "speed": 1.0, "vol": 1.0, "pitch": 0 },
            "audio_setting": { "sample_rate": 32000, "bitrate": 128_000, "format": "mp3", "channel": 1 },
            // The book's language, so a lone word is not read in another.
            "language_boost": boost(request.language),
            "output_format": "hex",
        });
        let value = self.post("t2a_v2", &body)?;
        let hex = value["data"]["audio"]
            .as_str()
            .ok_or_else(|| SpeechError::BadResponse("no audio in the answer".into()))?;
        let bytes =
            from_hex(hex).ok_or_else(|| SpeechError::BadResponse("audio is not hex".into()))?;
        Ok(Audio {
            bytes,
            extension: "mp3",
        })
    }

    fn voices(&self, language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
        let value = self.post("get_voice", &json!({ "voice_type": "all" }))?;
        let mut voices: Vec<VoiceInfo> = ["system_voice", "voice_cloning", "voice_generation"]
            .iter()
            .filter_map(|group| value[*group].as_array())
            .flatten()
            .filter_map(|voice| {
                let id = voice["voice_id"].as_str()?;
                Some(VoiceInfo {
                    id: id.to_string(),
                    name: voice["voice_name"].as_str().unwrap_or(id).to_string(),
                    // System voice ids start with their language: "French_Male_…".
                    language: id.split('_').next().map(str::to_string),
                })
            })
            .collect();
        // Voices of the book's language first; every voice can speak it.
        let wanted = boost(language).to_lowercase();
        voices.sort_by_key(|v| {
            (
                v.language.as_deref().map(str::to_lowercase) != Some(wanted.clone()),
                v.name.to_lowercase(),
            )
        });
        Ok(voices)
    }

    fn check_key(&self) -> Result<(), SpeechError> {
        if self.key.is_empty() {
            return Err(SpeechError::Unauthorized);
        }
        self.post("get_voice", &json!({ "voice_type": "system" }))
            .map(|_| ())
    }

    fn models(&self) -> Result<Vec<VoiceModel>, SpeechError> {
        Ok(MODELS
            .iter()
            .map(|(id, name, description)| VoiceModel {
                id: (*id).to_string(),
                name: (*name).to_string(),
                description: (*description).to_string(),
                languages: Vec::new(),
            })
            .collect())
    }
}
