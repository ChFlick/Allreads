//! The audio cache: one file per provider, model, voice, language and text, named by
//! their hash, so a sentence is fetched once. Kept under a size limit, the
//! oldest files going first.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{SpeechError, SpeechRequest, VoiceProvider};

/// The cache keeps at most this many bytes.
pub const CACHE_LIMIT: u64 = 200 * 1024 * 1024;

/// The cache's file name for a request, without its extension.
fn key(provider: &str, request: &SpeechRequest) -> String {
    let mut hash = Sha256::new();
    for part in [
        provider,
        request.model.trim(),
        request.voice.trim(),
        &request.language.trim().to_lowercase(),
        request.text.trim(),
    ] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The cached audio for a request, if any.
#[must_use]
pub fn cached_audio(dir: &Path, provider: &str, request: &SpeechRequest) -> Option<PathBuf> {
    let name = key(provider, request);
    ["mp3", "wav"]
        .iter()
        .map(|extension| dir.join(format!("{name}.{extension}")))
        .find(|path| path.is_file())
}

/// The audio for a request: from the cache, or spoken by `provider` and
/// kept. Returns the audio file's path.
///
/// # Errors
/// Returns the provider's `SpeechError`, or `Storage` if the file cannot be written.
pub fn speak_cached(
    provider: &dyn VoiceProvider,
    dir: &Path,
    request: &SpeechRequest,
) -> Result<PathBuf, SpeechError> {
    let name = provider.cache_name();
    if let Some(path) = cached_audio(dir, &name, request) {
        return Ok(path);
    }
    let audio = provider.synthesize(request)?;
    fs::create_dir_all(dir).map_err(|e| SpeechError::Storage(e.to_string()))?;
    let path = dir.join(format!("{}.{}", key(&name, request), audio.extension));
    // Written beside it, then renamed: a half-written file is never played.
    let partial = path.with_extension("partial");
    fs::write(&partial, &audio.bytes).map_err(|e| SpeechError::Storage(e.to_string()))?;
    fs::rename(&partial, &path).map_err(|e| SpeechError::Storage(e.to_string()))?;
    prune(dir, CACHE_LIMIT, &path);
    Ok(path)
}

/// Removes the oldest files until the cache fits `limit`, never `keep`.
fn prune(dir: &Path, limit: u64, keep: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    files.sort_by_key(|(modified, _, _)| *modified);
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if path != keep && fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}
