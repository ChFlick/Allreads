//! `AllreadsError`: every error Kotlin can see, and how core errors map to it.

use std::sync::{Mutex, MutexGuard};

use allreads_core::book::BookError;
use allreads_core::db::DbError;
use allreads_core::dictionary::DictionaryError;
use allreads_core::library::ImportError;
use allreads_core::translate::TranslateError;

use crate::records::saturate_u32;

/// Errors that cross into Kotlin as typed exceptions.
///
/// No field may be called `message`: it would clash with Kotlin's
/// `Exception.message`, and the generated bindings would not compile.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum AllreadsError {
    #[error("file not found: {path}")]
    NotFound { path: String },
    #[error("could not read the book: {reason}")]
    InvalidBook { reason: String },
    #[error("unsupported file type: {reason}")]
    UnsupportedFile { reason: String },
    #[error("chapter {index} is out of range; the book has {count} chapters")]
    ChapterOutOfRange { index: u32, count: u32 },
    #[error("data folder not found: {path}")]
    DataFolderMissing { path: String },
    /// A book, language or other row that does not exist.
    #[error("{what} not found")]
    Missing { what: String },
    #[error("could not write a file: {reason}")]
    Storage { reason: String },
    /// The translation service could not be reached; try again when online.
    #[error("translation is unavailable: {reason}")]
    TranslationUnavailable { reason: String },
    #[error("the translation service rejected the API key")]
    TranslationKeyRejected,
    #[error("the translation quota is used up")]
    TranslationQuotaExceeded,
    /// DeepL is busy even after retrying; try again in a moment.
    #[error("the translation service is busy; try again in a moment")]
    TranslationRateLimited,
    #[error("translation failed: {reason}")]
    TranslationFailed { reason: String },
    /// A value the caller passed in was not valid, e.g. an empty word.
    #[error("invalid input: {reason}")]
    InvalidInput { reason: String },
    #[error("database error: {reason}")]
    Database { reason: String },
    /// The downloaded dictionary does not match its checksum; download it again.
    #[error("the dictionary download is damaged")]
    DictionaryDamaged,
    /// A dictionary file that cannot be used (wrong format, pair, or broken).
    #[error("the dictionary cannot be used: {reason}")]
    DictionaryInvalid { reason: String },
    /// A book catalog that cannot be used (wrong format or language, or broken).
    #[error("the book catalog cannot be used: {reason}")]
    CatalogInvalid { reason: String },
    /// A file that is not an Allreads backup, or a damaged one.
    #[error("not an Allreads backup: {reason}")]
    BackupInvalid { reason: String },
    /// The AI service could not be reached.
    #[error("the AI service cannot be reached: {reason}")]
    AiUnavailable { reason: String },
    /// The AI service rejected the API key.
    #[error("the AI service rejected the API key")]
    AiKeyRejected,
    /// The chosen model needs credits the account does not have.
    #[error("the AI service needs credits for this model")]
    AiNoCredits,
    /// Too many requests; free models allow few.
    #[error("the AI service is busy; try again in a moment")]
    AiRateLimited,
    /// Any other failure of the AI service.
    #[error("the AI service failed: {reason}")]
    AiFailed { reason: String },
    /// A backup from a newer version of the app.
    #[error("this backup was made by a newer version of Allreads")]
    BackupTooNew,
    /// The voice service could not be reached.
    #[error("the voice service cannot be reached: {reason}")]
    VoiceUnavailable { reason: String },
    /// The voice service rejected the API key.
    #[error("the voice service rejected the API key")]
    VoiceKeyRejected,
    /// The voice service's characters or credits are used up.
    #[error("the voice service has no credits left")]
    VoiceNoCredits,
    /// Too many requests to the voice service.
    #[error("the voice service is busy; try again in a moment")]
    VoiceRateLimited,
    /// The key works but lacks a permission (named in `reason`).
    #[error("the voice service key lacks a permission: {reason}")]
    VoiceMissingPermission { reason: String },
    /// Any other failure of the voice service.
    #[error("the voice service failed: {reason}")]
    VoiceFailed { reason: String },
    /// The data could not be opened again after a restore; restart the app.
    #[error("restart Allreads to open its data again")]
    RestartNeeded,
}

impl From<allreads_core::backup::BackupError> for AllreadsError {
    fn from(error: allreads_core::backup::BackupError) -> Self {
        use allreads_core::backup::BackupError;
        match error {
            BackupError::TooNew => AllreadsError::BackupTooNew,
            BackupError::NotABackup(reason) => AllreadsError::BackupInvalid { reason },
            BackupError::Db(error) => error.into(),
            other => AllreadsError::Storage {
                reason: other.to_string(),
            },
        }
    }
}

impl From<allreads_core::catalog::CatalogError> for AllreadsError {
    fn from(error: allreads_core::catalog::CatalogError) -> Self {
        use allreads_core::catalog::CatalogError;
        match error {
            // The same message as a damaged dictionary: download it again.
            CatalogError::ChecksumMismatch => AllreadsError::DictionaryDamaged,
            CatalogError::Format(reason) => AllreadsError::CatalogInvalid { reason },
            CatalogError::Io(e) => AllreadsError::Storage {
                reason: e.to_string(),
            },
            CatalogError::Sql(e) => AllreadsError::Database {
                reason: e.to_string(),
            },
        }
    }
}

impl From<allreads_core::word_tally::CountError> for AllreadsError {
    fn from(error: allreads_core::word_tally::CountError) -> Self {
        match error {
            allreads_core::word_tally::CountError::Book(e) => e.into(),
            allreads_core::word_tally::CountError::Dictionary(e) => e.into(),
        }
    }
}

impl From<allreads_core::apkg::ApkgError> for AllreadsError {
    fn from(error: allreads_core::apkg::ApkgError) -> Self {
        match error {
            allreads_core::apkg::ApkgError::Io(e) => AllreadsError::Storage {
                reason: e.to_string(),
            },
            other => AllreadsError::InvalidInput {
                reason: other.to_string(),
            },
        }
    }
}

impl From<DictionaryError> for AllreadsError {
    fn from(error: DictionaryError) -> Self {
        match error {
            DictionaryError::ChecksumMismatch => AllreadsError::DictionaryDamaged,
            DictionaryError::Invalid(reason) => AllreadsError::DictionaryInvalid { reason },
            DictionaryError::Io(e) => AllreadsError::Storage {
                reason: e.to_string(),
            },
            DictionaryError::Sqlite(e) => AllreadsError::Database {
                reason: e.to_string(),
            },
        }
    }
}

impl From<DbError> for AllreadsError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::NotFound { what } => AllreadsError::Missing { what },
            DbError::InvalidValue(reason) => AllreadsError::InvalidInput { reason },
            other => AllreadsError::Database {
                reason: other.to_string(),
            },
        }
    }
}

impl From<BookError> for AllreadsError {
    fn from(error: BookError) -> Self {
        match error {
            BookError::NotFound(path) => AllreadsError::NotFound {
                path: path.display().to_string(),
            },
            BookError::Invalid(reason) => AllreadsError::InvalidBook { reason },
            BookError::Unsupported(reason) => AllreadsError::UnsupportedFile { reason },
            BookError::ChapterOutOfRange { index, count } => AllreadsError::ChapterOutOfRange {
                index: saturate_u32(index),
                count: saturate_u32(count),
            },
        }
    }
}

impl From<ImportError> for AllreadsError {
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::Book(error) => error.into(),
            ImportError::Db(error) => error.into(),
            ImportError::Cover(reason) => AllreadsError::Storage { reason },
        }
    }
}

impl From<TranslateError> for AllreadsError {
    fn from(error: TranslateError) -> Self {
        match error {
            TranslateError::Network(reason) => AllreadsError::TranslationUnavailable { reason },
            TranslateError::Unauthorized => AllreadsError::TranslationKeyRejected,
            TranslateError::QuotaExceeded => AllreadsError::TranslationQuotaExceeded,
            TranslateError::RateLimited => AllreadsError::TranslationRateLimited,
            other => AllreadsError::TranslationFailed {
                reason: other.to_string(),
            },
        }
    }
}

impl From<allreads_core::assist::AiError> for AllreadsError {
    fn from(error: allreads_core::assist::AiError) -> Self {
        use allreads_core::assist::AiError;
        match error {
            AiError::Network(reason) => AllreadsError::AiUnavailable { reason },
            AiError::Unauthorized => AllreadsError::AiKeyRejected,
            AiError::NoCredits => AllreadsError::AiNoCredits,
            AiError::RateLimited => AllreadsError::AiRateLimited,
            other => AllreadsError::AiFailed {
                reason: other.to_string(),
            },
        }
    }
}

impl From<allreads_core::speech::SpeechError> for AllreadsError {
    fn from(error: allreads_core::speech::SpeechError) -> Self {
        use allreads_core::speech::SpeechError;
        match error {
            SpeechError::Network(reason) => AllreadsError::VoiceUnavailable { reason },
            SpeechError::Unauthorized => AllreadsError::VoiceKeyRejected,
            SpeechError::NoCredits => AllreadsError::VoiceNoCredits,
            SpeechError::RateLimited => AllreadsError::VoiceRateLimited,
            SpeechError::MissingPermission(reason) => {
                AllreadsError::VoiceMissingPermission { reason }
            }
            other => AllreadsError::VoiceFailed {
                reason: other.to_string(),
            },
        }
    }
}

/// Locks `mutex`, recovering it if an earlier panic poisoned it. A panic
/// rolls back any open database transaction and the other locks only hold
/// caches, so the data behind the lock is still usable.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        mutex.clear_poison();
        poisoned.into_inner()
    })
}
