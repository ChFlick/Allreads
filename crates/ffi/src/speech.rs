//! Read-aloud voices from online services and local speech servers (see
//! `allreads_core::speech`). The phone's own voices stay on the Android side.

use std::path::PathBuf;

use allreads_core::speech::{self as core, ElevenLabs, Gradium, OpenAiSpeech, VoiceProvider};

use crate::app::App;
use crate::error::AllreadsError;

/// Which voice service to use.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum VoiceService {
    ElevenLabs,
    Gradium,
    /// An OpenAI-compatible speech server, e.g. `http://192.168.1.20:8880/v1`.
    Local {
        base_url: String,
    },
}

impl VoiceService {
    fn client(&self, key: &str) -> Box<dyn VoiceProvider> {
        match self {
            VoiceService::ElevenLabs => Box::new(ElevenLabs::new(key)),
            VoiceService::Gradium => Box::new(Gradium::new(key)),
            VoiceService::Local { base_url } => Box::new(OpenAiSpeech::new(base_url, key)),
        }
    }
}

/// A voice a service offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    /// Its language when the service says; multilingual voices have none.
    pub language: Option<String>,
}

/// Checks that a voice service accepts `key` (for a local server: that it
/// answers), before it is saved.
///
/// # Errors
/// `VoiceKeyRejected` for a key it refuses, `VoiceUnavailable` if it cannot be reached.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn check_voice_key(service: VoiceService, key: String) -> Result<(), AllreadsError> {
    Ok(service.client(&key).check_key()?)
}

#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Speaks `text` with a service's voice and returns the audio file's path,
    /// from the cache when this sentence was spoken before with the same voice.
    /// The key is used for this call only, never stored.
    ///
    /// # Errors
    /// `VoiceKeyRejected`, `VoiceNoCredits`, `VoiceRateLimited`,
    /// `VoiceUnavailable` or `VoiceFailed` from the service.
    pub fn speak_to_file(
        &self,
        service: VoiceService,
        key: String,
        voice: String,
        model: String,
        language_code: String,
        text: String,
    ) -> Result<String, AllreadsError> {
        let request = core::SpeechRequest {
            text: text.trim(),
            voice: voice.trim(),
            model: model.trim(),
            language: &language_code,
        };
        let path = core::speak_cached(&*service.client(&key), &self.speech_cache_dir(), &request)?;
        Ok(path.display().to_string())
    }

    /// The voices a service offers for a language, the most fitting first.
    ///
    /// # Errors
    /// As for `speak_to_file`.
    pub fn voice_list(
        &self,
        service: VoiceService,
        key: String,
        language_code: String,
    ) -> Result<Vec<VoiceOption>, AllreadsError> {
        Ok(service
            .client(&key)
            .voices(&language_code)?
            .into_iter()
            .map(|voice| VoiceOption {
                id: voice.id,
                name: voice.name,
                language: voice.language,
            })
            .collect())
    }
}

impl App {
    /// Where spoken sentences are kept.
    fn speech_cache_dir(&self) -> PathBuf {
        self.data_dir.join("speech-cache")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allreads_core::translate::mock_server::serve_once;

    #[test]
    fn a_local_server_speaks_once_and_the_cache_replays_it() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().display().to_string()).unwrap();
        let (url, server) = serve_once(200, "MP3BYTES");
        let service = VoiceService::Local {
            base_url: format!("{url}/v1"),
        };
        let speak = || {
            app.speak_to_file(
                service.clone(),
                String::new(),
                "ff_siwis".into(),
                String::new(),
                "fr".into(),
                "Le chat dort.".into(),
            )
        };
        let path = speak().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"MP3BYTES");
        server.join().unwrap();
        // The server answers only once: the second time comes from the cache.
        assert_eq!(speak().unwrap(), path);
    }
}
