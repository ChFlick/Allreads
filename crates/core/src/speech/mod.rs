//! Read-aloud voices from online services (ElevenLabs, Gradium, MiniMax,
//! Cartesia, OpenRouter's speech models) and
//! from a speech server on the reader's own network (any OpenAI-compatible
//! `/audio/speech`, e.g. Kokoro-FastAPI or LocalAI), behind one small trait
//! so more can be added, as for "Explain". The phone's own voices stay on the
//! Android side.
//!
//! Audio is cached on disk by provider, model, voice and text, so a sentence
//! is fetched (and paid for) once and replays offline. API keys are passed in
//! per call from the Android Keystore; they are never stored or logged.

pub mod cache;
pub mod cartesia;
pub mod elevenlabs;
pub mod gradium;
pub mod minimax;
pub mod openai;

use std::io::Read;
use std::time::Duration;

use serde_json::Value;
use thiserror::Error;

pub use cache::{cached_audio, speak_cached};
pub use cartesia::Cartesia;
pub use elevenlabs::ElevenLabs;
pub use gradium::Gradium;
pub use minimax::MiniMax;
pub use openai::OpenAiSpeech;

/// Errors from a voice service. None of them contain the API key.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum SpeechError {
    #[error("could not reach the voice service: {0}")]
    Network(String),
    #[error("the voice service rejected the API key")]
    Unauthorized,
    /// The account's characters or credits are used up.
    #[error("the voice service has no credits left for this")]
    NoCredits,
    #[error("the voice service is busy; try again in a moment")]
    RateLimited,
    #[error("the voice service answered HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("unexpected answer from the voice service: {0}")]
    BadResponse(String),
    #[error("could not keep the audio: {0}")]
    Storage(String),
    /// The key works but lacks a permission this needs (ElevenLabs keys are
    /// scoped); holds the service's message, which names it.
    #[error("the API key lacks a permission: {0}")]
    MissingPermission(String),
}

/// What to say, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeechRequest<'a> {
    pub text: &'a str,
    /// The service's id for the voice.
    pub voice: &'a str,
    /// The service's model, or empty for its usual one.
    pub model: &'a str,
    /// The text's language code, e.g. `fr`.
    pub language: &'a str,
    /// The sentence a single word or phrase was met in, so it is spoken as
    /// it sounds there; empty when the text is the whole sentence.
    pub context: &'a str,
}

/// Spoken audio, as the service sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audio {
    pub bytes: Vec<u8>,
    /// The file extension for its format: `mp3` or `wav`.
    pub extension: &'static str,
}

/// A voice a service offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// Its language, when the service says; multilingual voices have none.
    pub language: Option<String>,
}

/// A model a service offers for speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceModel {
    pub id: String,
    pub name: String,
    /// A line about what it is good at, from the service.
    pub description: String,
    /// The language codes it speaks; empty when the service does not say.
    pub languages: Vec<String>,
}

/// A voice service.
pub trait VoiceProvider {
    /// A stable name.
    fn name(&self) -> &'static str;

    /// What sets this service's audio apart in the cache: its name, plus its
    /// address where one name covers many servers.
    fn cache_name(&self) -> String {
        self.name().to_string()
    }

    /// Speaks the text.
    ///
    /// # Errors
    /// Returns a `SpeechError` if the service cannot be reached or refuses.
    fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError>;

    /// The voices that can speak `language` (e.g. `fr`), the most fitting first.
    ///
    /// # Errors
    /// Returns a `SpeechError` if the list cannot be fetched.
    fn voices(&self, language: &str) -> Result<Vec<VoiceInfo>, SpeechError>;

    /// Checks that the key is accepted, before it is saved.
    ///
    /// # Errors
    /// Returns `Unauthorized` for a key the service refuses.
    fn check_key(&self) -> Result<(), SpeechError>;

    /// The speech models it offers; none for a service with one model or no list.
    ///
    /// # Errors
    /// Returns a `SpeechError` if the list cannot be fetched.
    fn models(&self) -> Result<Vec<VoiceModel>, SpeechError> {
        Ok(Vec::new())
    }
}

/// The HTTP client for voice services: speech can take a few seconds.
pub(crate) fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

/// Largest voice reply we read. A long sentence is well under 5 MB of audio.
const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;

/// A finished response's status and body bytes.
pub(crate) fn read(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, Vec<u8>), SpeechError> {
    read_with_limit(response, MAX_AUDIO_BYTES)
}

fn read_with_limit(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    max_bytes: u64,
) -> Result<(u16, Vec<u8>), SpeechError> {
    let mut response = response.map_err(|e| SpeechError::Network(e.to_string()))?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| SpeechError::Network(e.to_string()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(SpeechError::BadResponse("the audio is too large".into()));
    }
    Ok((status, bytes))
}

/// Turns an error status into a `SpeechError`, with the service's message.
/// A refused key whose message is about quota counts as no credits
/// (ElevenLabs answers 401 "quota_exceeded").
pub(crate) fn check_status(status: u16, body: &[u8]) -> Result<(), SpeechError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let message = error_message(body);
    let about_quota =
        message.to_lowercase().contains("quota") || message.to_lowercase().contains("credit");
    // ElevenLabs keys are scoped: a key without a permission is refused with
    // "missing_permissions" and a message naming it.
    if (status == 401 || status == 403)
        && String::from_utf8_lossy(body).contains("missing_permission")
    {
        return Err(SpeechError::MissingPermission(message));
    }
    Err(match status {
        401 | 403 if about_quota => SpeechError::NoCredits,
        401 | 403 => SpeechError::Unauthorized,
        402 => SpeechError::NoCredits,
        429 => SpeechError::RateLimited,
        _ => SpeechError::Http { status, message },
    })
}

/// The service's error message from a JSON body (`detail`, `message`,
/// `error`), or the start of the body.
fn error_message(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return text.chars().take(200).collect();
    };
    let candidates = [
        &value["detail"]["message"],
        &value["detail"]["status"],
        &value["detail"],
        &value["message"],
        &value["error"]["message"],
        &value["error"],
    ];
    candidates
        .iter()
        .find_map(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| text.chars().take(200).collect())
}

/// A WAV file with its length fields set from the data it holds. Services
/// that stream WAV write placeholders there (`0xFFFFFFFF` or 0), as they do
/// not know the length when they start, and Android's player refuses such a
/// file. Anything that is not a RIFF/WAVE file is returned as it is.
#[must_use]
pub fn fix_wav_lengths(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return bytes;
    }
    let total = u32::try_from(bytes.len() - 8).unwrap_or(u32::MAX);
    bytes[4..8].copy_from_slice(&total.to_le_bytes());
    // Walk the chunks to the "data" chunk and set its size to what follows it.
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        if &id == b"data" {
            let size = u32::try_from(bytes.len() - (at + 8)).unwrap_or(u32::MAX);
            bytes[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
            break;
        }
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        // A chunk's size, padded to an even number of bytes.
        let Some(next) = usize::try_from(size)
            .ok()
            .and_then(|size| at.checked_add(8 + size + size % 2))
        else {
            break;
        };
        if next <= at {
            break;
        }
        at = next;
    }
    bytes
}

/// The language part of a code: `fr` for `fr-FR` or `fr_fr`.
pub(crate) fn language_part(code: &str) -> String {
    code.split(['-', '_']).next().unwrap_or("").to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::translate::mock_server::{serve, serve_once};

    fn request() -> SpeechRequest<'static> {
        SpeechRequest {
            text: "Le chat dort.",
            voice: "v1",
            model: "",
            language: "fr",
            context: "",
        }
    }

    #[test]
    fn a_reply_over_the_limit_is_refused() {
        let (url, server) = serve_once(200, "MORE THAN TEN BYTES");
        let response = http_agent().get(&url).call();
        let result = read_with_limit(response, 10);
        assert!(matches!(result, Err(SpeechError::BadResponse(_))));
        server.join().unwrap();
    }

    fn body_of(raw: &str) -> Value {
        serde_json::from_str(&raw[raw.find("\r\n\r\n").unwrap() + 4..]).unwrap()
    }

    #[test]
    fn elevenlabs_speaks_with_its_key_and_multilingual_model() {
        let (url, server) = serve_once(200, "MP3BYTES");
        let audio = ElevenLabs::with_base_url("sk-el", &url)
            .synthesize(&request())
            .unwrap();
        assert_eq!(
            (audio.bytes.as_slice(), audio.extension),
            (&b"MP3BYTES"[..], "mp3")
        );
        let raw = server.join().unwrap();
        assert!(raw.starts_with("POST /text-to-speech/v1?output_format=mp3_44100_128"));
        assert!(raw.to_lowercase().contains("xi-api-key: sk-el"));
        let body = body_of(&raw);
        assert_eq!(body["model_id"], elevenlabs::DEFAULT_MODEL);
        assert!(body.get("language_code").is_none() && body.get("previous_text").is_none());
    }

    #[test]
    fn a_word_is_spoken_with_its_sentence_around_it_and_its_language() {
        let (url, server) = serve(&[
            (200, "MP3"),
            (
                401,
                r#"{"detail":{"status":"missing_permissions","message":"The API key you used is missing the permission voices_read to execute this operation."}}"#,
            ),
            (
                200,
                r#"[{"model_id":"eleven_flash_v2_5","name":"Eleven Flash v2.5","description":"Fast","can_do_text_to_speech":true,"languages":[{"language_id":"fr","name":"French"}]},
                    {"model_id":"eleven_english_sts_v2","name":"STS","can_do_text_to_speech":false}]"#,
            ),
        ]);
        let client = ElevenLabs::with_base_url("k", &url);
        client
            .synthesize(&SpeechRequest {
                text: "pain",
                model: "eleven_flash_v2_5",
                context: "Il mange du pain chaque matin.",
                ..request()
            })
            .unwrap();
        let error = client.voices("fr").unwrap_err();
        assert!(
            matches!(&error, SpeechError::MissingPermission(m) if m.contains("voices_read")),
            "{error:?}"
        );
        let models = client.models().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(
            (models[0].id.as_str(), models[0].languages.as_slice()),
            ("eleven_flash_v2_5", &["fr".to_string()][..])
        );
        let raw = server.join().unwrap();
        let body = body_of(&raw[0]);
        assert_eq!(body["previous_text"], "Il mange du");
        // Lower-casing "İ" changes its length: the split still falls around the word.
        assert_eq!(
            elevenlabs::around("İstanbul'da pain var.", "pain"),
            Some(("İstanbul'da", "var."))
        );
        assert_eq!(body["next_text"], "chaque matin.");
        assert_eq!(body["language_code"], "fr");
    }

    #[test]
    fn elevenlabs_errors_and_voices() {
        let (url, server) = serve(&[
            (
                401,
                r#"{"detail":{"status":"quota_exceeded","message":"This request exceeds your quota"}}"#,
            ),
            (
                401,
                r#"{"detail":{"status":"invalid_api_key","message":"Invalid API key"}}"#,
            ),
            (
                200,
                r#"{"voices":[{"voice_id":"a","name":"Rachel","labels":{"language":"en"}},
                              {"voice_id":"b","name":"Zoé","labels":{"language":"fr"}}]}"#,
            ),
        ]);
        let client = ElevenLabs::with_base_url("k", &url);
        assert_eq!(client.synthesize(&request()), Err(SpeechError::NoCredits));
        assert_eq!(
            client.synthesize(&request()),
            Err(SpeechError::Unauthorized)
        );
        let voices = client.voices("fr-FR").unwrap();
        // The French voice first, then the others, which speak French too.
        assert_eq!(
            voices.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        server.join().unwrap();
    }

    #[test]
    fn gradium_speaks_lists_its_language_s_voices_and_checks_keys() {
        let (url, server) = serve(&[
            (200, "RIFFWAVE"),
            (
                200,
                r#"[{"uid":"x1","name":"Emma","language":"en"},{"uid":"x2","name":"Élise","language":"fr"}]"#,
            ),
            (401, r#"{"detail":"Invalid API key"}"#),
        ]);
        let client = Gradium::with_base_url("g-key", &url);
        let audio = client.synthesize(&request()).unwrap();
        assert_eq!(audio.extension, "wav");
        let voices = client.voices("fr").unwrap();
        assert_eq!(voices.len(), 1);
        assert_eq!(
            (voices[0].id.as_str(), voices[0].name.as_str()),
            ("x2", "Élise")
        );
        assert_eq!(client.check_key(), Err(SpeechError::Unauthorized));
        let raw = server.join().unwrap();
        assert!(raw[0].starts_with("POST /post/speech/tts"));
        assert!(raw[0].to_lowercase().contains("x-api-key: g-key"));
        let body = body_of(&raw[0]);
        assert_eq!(
            (body["voice_id"].as_str(), body["output_format"].as_str()),
            (Some("v1"), Some("wav"))
        );
        assert!(raw[1].starts_with("GET /voices/?limit=0&include_catalog=1"));
        assert!(raw[2].starts_with("GET /usages/credits"));
    }

    #[test]
    fn a_local_server_needs_no_key_and_may_list_no_voices() {
        let (url, server) = serve(&[
            (200, "MP3"),
            (404, "Not Found"),
            (200, r#"{"voices":["ff_siwis","af_heart"]}"#),
            (404, "Not Found"),
        ]);
        let client = OpenAiSpeech::new(&format!("{url}/v1/"), "");
        client.synthesize(&request()).unwrap();
        assert!(client.voices("fr").unwrap().is_empty());
        let voices = client.voices("fr").unwrap();
        assert_eq!(voices[0].id, "ff_siwis");
        client.check_key().unwrap();
        let raw = server.join().unwrap();
        assert!(raw[0].starts_with("POST /v1/audio/speech"));
        assert!(!raw[0].to_lowercase().contains("authorization"));
        let body = body_of(&raw[0]);
        assert_eq!(
            (body["input"].as_str(), body["voice"].as_str()),
            (Some("Le chat dort."), Some("v1"))
        );
        assert!(raw[1].starts_with("GET /v1/audio/voices"));
        assert!(raw[3].starts_with("GET /v1/models"));
    }

    #[test]
    fn minimax_speaks_from_hex_with_the_language_and_maps_its_codes() {
        let (url, server) = serve(&[
            (
                200,
                r#"{"data":{"audio":"494433","status":2},"base_resp":{"status_code":0,"status_msg":"success"}}"#,
            ),
            (
                200,
                r#"{"base_resp":{"status_code":1004,"status_msg":"login fail"}}"#,
            ),
            (
                200,
                r#"{"base_resp":{"status_code":1008,"status_msg":"insufficient balance"}}"#,
            ),
            (
                200,
                r#"{"system_voice":[{"voice_id":"English_Graceful_Lady","voice_name":"Graceful Lady"},
                                    {"voice_id":"French_Female_News Anchor","voice_name":"Présentatrice"}],
                    "base_resp":{"status_code":0}}"#,
            ),
        ]);
        let client = MiniMax::with_base_url("mm-key", &url);
        let audio = client.synthesize(&request()).unwrap();
        assert_eq!(
            (audio.bytes.as_slice(), audio.extension),
            (&b"ID3"[..], "mp3")
        );
        assert_eq!(
            client.synthesize(&request()),
            Err(SpeechError::Unauthorized)
        );
        assert_eq!(client.synthesize(&request()), Err(SpeechError::NoCredits));
        let voices = client.voices("fr").unwrap();
        assert_eq!(voices[0].id, "French_Female_News Anchor");
        assert_eq!(client.models().unwrap()[0].id, minimax::DEFAULT_MODEL);
        let raw = server.join().unwrap();
        assert!(raw[0].starts_with("POST /t2a_v2"));
        assert!(raw[0].contains("Bearer mm-key"));
        let body = body_of(&raw[0]);
        assert_eq!(body["language_boost"], "French");
        assert_eq!(body["voice_setting"]["voice_id"], "v1");
        assert!(raw[3].starts_with("POST /get_voice"));
    }

    #[test]
    fn streamed_wav_lengths_are_set_from_the_data() {
        // RIFF header with placeholder sizes, a 16-byte "fmt " chunk, then "data".
        let mut wav = b"RIFF\xff\xff\xff\xffWAVEfmt ".to_vec();
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&[0; 16]);
        wav.extend_from_slice(b"data\xff\xff\xff\xff");
        wav.extend_from_slice(&[1, 2, 3, 4]);
        let fixed = fix_wav_lengths(wav.clone());
        assert_eq!(
            u32::from_le_bytes(fixed[4..8].try_into().unwrap()),
            u32::try_from(wav.len() - 8).unwrap()
        );
        assert_eq!(u32::from_le_bytes(fixed[40..44].try_into().unwrap()), 4);
        // Not a WAV file: left as it is.
        assert_eq!(fix_wav_lengths(b"ID3abc".to_vec()), b"ID3abc");
    }

    #[test]
    fn cartesia_speaks_in_the_book_s_language_and_lists_its_voices() {
        let (url, server) = serve(&[
            (200, "ID3MP3"),
            (
                200,
                r#"{"data":[{"id":"a1","name":"Hélène","language":"fr"},{"id":"b2","name":"Jack","language":"en"}],"has_more":true}"#,
            ),
            (
                200,
                r#"{"data":[{"id":"c3","name":"Antoine","language":"fr"}],"has_more":false}"#,
            ),
        ]);
        let client = Cartesia::with_base_url("ck", &url);
        let audio = client.synthesize(&request()).unwrap();
        assert_eq!(audio.extension, "mp3");
        let voices = client.voices("fr-FR").unwrap();
        assert_eq!(
            voices.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            ["c3", "a1"]
        );
        let raw = server.join().unwrap();
        assert!(raw[0].starts_with("POST /tts/bytes"));
        assert!(raw[0].contains("Bearer ck"));
        assert!(raw[0]
            .to_lowercase()
            .contains("cartesia-version: 2026-08-14"));
        let body = body_of(&raw[0]);
        assert_eq!(
            (body["model_id"].as_str(), body["language"].as_str()),
            (Some("sonic-3"), Some("fr"))
        );
        assert_eq!(body["voice"]["id"], "v1");
        assert!(raw[2].contains("starting_after=b2"));
    }

    #[test]
    fn openrouter_speaks_with_its_free_model_and_lists_only_speech_models() {
        let (url, server) = serve(&[
            (200, "MP3"),
            (
                200,
                r#"{"data":[{"id":"openai/gpt-5","name":"GPT-5","architecture":{"output_modalities":["text"]}},
                            {"id":"fish-audio/s2.1-pro","name":"S2.1 Pro","architecture":{"output_modalities":["audio"]}},
                            {"id":"fish-audio/s2.1-pro-free:free","name":"S2.1 Pro Free","architecture":{"output_modalities":["audio"]}}]}"#,
            ),
        ]);
        let client = OpenAiSpeech::openrouter_at(&url, "or-key");
        client
            .synthesize(&SpeechRequest {
                voice: "",
                ..request()
            })
            .unwrap();
        let models = client.models().unwrap();
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["fish-audio/s2.1-pro-free:free", "fish-audio/s2.1-pro"]
        );
        let raw = server.join().unwrap();
        let body = body_of(&raw[0]);
        assert_eq!(body["model"], openai::OPENROUTER_DEFAULT_MODEL);
        // No voice chosen: none is sent, and the model's default speaks.
        assert!(body.get("voice").is_none());
        assert!(raw[0].contains("Bearer or-key"));
    }

    /// Counts how often it is asked.
    struct Counting(Cell<u32>);

    impl VoiceProvider for Counting {
        fn name(&self) -> &'static str {
            "counting"
        }
        fn synthesize(&self, request: &SpeechRequest) -> Result<Audio, SpeechError> {
            self.0.set(self.0.get() + 1);
            Ok(Audio {
                bytes: request.text.as_bytes().to_vec(),
                extension: "mp3",
            })
        }
        fn voices(&self, _language: &str) -> Result<Vec<VoiceInfo>, SpeechError> {
            Ok(Vec::new())
        }
        fn check_key(&self) -> Result<(), SpeechError> {
            Ok(())
        }
    }

    #[test]
    fn a_sentence_is_fetched_once_and_then_played_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let provider = Counting(Cell::new(0));
        let first = speak_cached(&provider, dir.path(), &request()).unwrap();
        let again = speak_cached(&provider, dir.path(), &request()).unwrap();
        assert_eq!(first, again);
        assert_eq!(provider.0.get(), 1);
        assert_eq!(std::fs::read(&first).unwrap(), b"Le chat dort.");
        // Another voice is another file.
        let other = SpeechRequest {
            voice: "v2",
            ..request()
        };
        assert_ne!(speak_cached(&provider, dir.path(), &other).unwrap(), first);
        assert_eq!(provider.0.get(), 2);
        // The same text in another language ("pain", "chat") is another file too.
        let english = SpeechRequest {
            language: "en",
            ..request()
        };
        assert_ne!(
            speak_cached(&provider, dir.path(), &english).unwrap(),
            first
        );
        assert_eq!(provider.0.get(), 3);
    }
}
