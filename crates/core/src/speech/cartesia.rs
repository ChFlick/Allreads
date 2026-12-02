//! Cartesia: `POST /tts/bytes` with a Bearer key and a `cartesia-version`
//! header, answering MP3. The book's language goes along (`language`), which
//! helps a lone word; voices from `GET /voices`, each with its language.
//! (The routes follow Cartesia's Python SDK.)

use serde_json::{json, Value};

use super::{
    check_status, http_agent, language_part, read, Audio, SpeechError, SpeechRequest, VoiceInfo,
    VoiceModel, VoiceProvider,
};

/// Cartesia's API.
pub const CARTESIA_URL: &str = "https://api.cartesia.ai";

/// The API version the requests are written for.
const VERSION: &str = "2026-08-14";

/// The model used when none is chosen.
pub const DEFAULT_MODEL: &str = "sonic-3";

/// Cartesia's speech models (no endpoint lists them).
const MODELS: [(&str, &str, &str); 3] = [
    ("sonic-3.5", "Sonic 3.5", "The newest Sonic model."),
    (
        "sonic-3",
        "Sonic 3",
        "Natural and expressive, in 40+ languages.",
    ),
    (
        "sonic-latest",
        "Sonic (latest)",
        "Always the newest Sonic model.",
    ),
];

/// At most this many pages of 100 voices are read for the voice list.
const VOICE_PAGES: usize = 5;

/// A client for Cartesia.
pub struct Cartesia {
    key: String,
    base_url: String,
    agent: ureq::Agent,
}

impl Cartesia {
    /// A client with this key.
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self::with_base_url(key, CARTESIA_URL)
    }

    /// A client that talks to `base_url` (for tests).
    #[must_use]
    pub fn with_base_url(key: &str, base_url: &str) -> Self {
        Cartesia {
            key: key.trim().to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: http_agent(),
        }
    }

    /// One page of voices, after `after` (a voice id) if given.
    fn voice_page(&self, after: Option<&str>) -> Result<Value, SpeechError> {
        let mut url = format!("{}/voices?limit=100", self.base_url);
        if let Some(after) = after {
            url.push_str("&starting_after=");
            url.push_str(after);
        }
        let (status, bytes) = read(
            self.agent
                .get(url)
                .header("Authorization", format!("Bearer {}", self.key))
                .header("cartesia-version", VERSION)
                .call(),
        )?;
        check_status(status, &bytes)?;
        serde_json::from_slice(&bytes).map_err(|e| SpeechError::BadResponse(e.to_string()))
    }
}

impl VoiceProvider for Cartesia {
    fn name(&self) -> &'static str {
        "cartesia"
    }

    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
        let model = if request.model.trim().is_empty() {
            DEFAULT_MODEL
        } else {
            request.model.trim()
        };
        let mut body = json!({
            "model_id": model,
            "transcript": request.text,
            "voice": { "mode": "id", "id": request.voice },
            "output_format": { "container": "mp3", "sample_rate": 44100, "bit_rate": 128_000 },
        });
        let language = language_part(request.language);
        if !language.is_empty() {
            body["language"] = json!(language);
        }
        let (status, bytes) = read(
            self.agent
                .post(format!("{}/tts/bytes", self.base_url))
                .header("Authorization", format!("Bearer {}", self.key))
                .header("cartesia-version", VERSION)
                .send_json(&body),
        )?;
        check_status(status, &bytes)?;
        if bytes.is_empty() || bytes.first() == Some(&b'{') {
            return Err(SpeechError::BadResponse(
                String::from_utf8_lossy(&bytes).chars().take(200).collect(),
            ));
        }
        Ok(Audio {
            bytes,
            extension: "mp3",
        })
    }

    /// The voices of the book's language (each Cartesia voice has one), read
    /// a page at a time.
    fn voices(&self, language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
        let wanted = language_part(language);
        let mut voices = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..VOICE_PAGES {
            let page = self.voice_page(after.as_deref())?;
            let list = page["data"]
                .as_array()
                .or_else(|| page.as_array())
                .cloned()
                .unwrap_or_default();
            for voice in &list {
                let Some(id) = voice["id"].as_str() else {
                    continue;
                };
                let voice_language = voice["language"].as_str().map(str::to_string);
                if !wanted.is_empty()
                    && voice_language
                        .as_deref()
                        .is_some_and(|l| language_part(l) != wanted)
                {
                    continue;
                }
                voices.push(VoiceInfo {
                    id: id.to_string(),
                    name: voice["name"].as_str().unwrap_or(id).to_string(),
                    language: voice_language,
                });
            }
            let more = page["has_more"].as_bool().unwrap_or(false);
            after = list
                .last()
                .and_then(|v| v["id"].as_str())
                .map(str::to_string);
            if !more || after.is_none() {
                break;
            }
        }
        voices.sort_by_key(|v| v.name.to_lowercase());
        Ok(voices)
    }

    fn check_key(&self) -> Result<(), SpeechError> {
        if self.key.is_empty() {
            return Err(SpeechError::Unauthorized);
        }
        self.voice_page(None).map(|_| ())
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
