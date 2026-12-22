//! `App`'s calls for translating with `DeepL`, through the cache.

use allreads_core::db::translation_cache::CacheKey;
use allreads_core::translate::deepl::DeepL;
use allreads_core::translate::{TranslateError, TranslationRequest, Translator};

use crate::app::App;
use crate::error::AllreadsError;
use crate::records::{DeepLKeyStatus, Translation};

impl App {
    /// Translates through any service, using and filling the cache. The
    /// database lock is never held during the network call.
    fn translate_with(
        &self,
        translator: &dyn Translator,
        text: &str,
        context: Option<&str>,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<Translation, AllreadsError> {
        let key = CacheKey::new(text, context, source_lang, target_lang, translator.name());
        if key.text.is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "nothing to translate".into(),
            });
        }
        if let Some(cached) = self.db()?.cached_translation(&key)? {
            return Ok(Translation {
                text: cached,
                from_cache: true,
            });
        }
        let translated = translator.translate(&TranslationRequest {
            text: &key.text,
            context: key.context(),
            source: &key.source_lang,
            target: &key.target_lang,
        })?;
        self.db()?.save_translation(&key, &translated)?;
        Ok(Translation {
            text: translated,
            from_cache: false,
        })
    }
}

// UniFFI exported methods must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
impl App {
    /// Translates a word or sentence with DeepL. Repeats come from the cache.
    /// For a tapped word, pass its sentence as `context`: DeepL uses it to pick
    /// the right sense ("lit" as "reads" or "bed") and does not bill it.
    /// `deepl_api_key` comes from the Android Keystore for each call; it is
    /// never stored or logged.
    ///
    /// # Errors
    /// Returns `InvalidInput` for empty text or key, `TranslationUnavailable`
    /// when offline, `TranslationKeyRejected`, `TranslationQuotaExceeded`,
    /// `TranslationRateLimited`, or `TranslationFailed`.
    pub fn translate(
        &self,
        text: String,
        context: Option<String>,
        source_lang: String,
        target_lang: String,
        deepl_api_key: String,
    ) -> Result<Translation, AllreadsError> {
        if deepl_api_key.trim().is_empty() {
            return Err(AllreadsError::InvalidInput {
                reason: "a DeepL API key is needed".into(),
            });
        }
        let deepl = DeepL::new(&deepl_api_key);
        self.translate_with(
            &deepl,
            &text,
            context.as_deref(),
            &source_lang,
            &target_lang,
        )
    }
}

/// Checks a DeepL key right after the user enters it. It first reads the
/// key's usage, which costs no quota. A scoped key may be allowed to translate
/// but not to read usage, so if DeepL refuses that, it translates "ok" (two
/// characters of quota) and the key counts as working if that succeeds.
///
/// # Errors
/// Returns `TranslationKeyRejected` if DeepL refuses both, `TranslationUnavailable`
/// when offline, and `InvalidInput` for an empty key.
// UniFFI exported functions must take owned arguments, so `String` stays by value.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn check_deepl_key(api_key: String) -> Result<DeepLKeyStatus, AllreadsError> {
    if api_key.trim().is_empty() {
        return Err(AllreadsError::InvalidInput {
            reason: "the DeepL API key is empty".into(),
        });
    }
    check_with(&DeepL::new(&api_key))
}

/// The key check against any DeepL endpoint, so tests can use a local server.
fn check_with(deepl: &DeepL) -> Result<DeepLKeyStatus, AllreadsError> {
    match deepl.usage() {
        Ok(usage) => Ok(DeepLKeyStatus {
            characters_used: Some(usage.character_count),
            character_limit: Some(usage.character_limit),
        }),
        Err(TranslateError::Unauthorized) => {
            deepl.translate(&TranslationRequest {
                text: "ok",
                context: None,
                source: "en",
                target: "de",
            })?;
            Ok(DeepLKeyStatus {
                characters_used: None,
                character_limit: None,
            })
        }
        Err(other) => Err(other.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    /// Step 14's check on the Rust side: the second lookup is instant (cached).
    #[test]
    fn a_second_translation_comes_from_the_cache_without_a_request() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"The man reads."}]}"#);
        let first = app
            .translate_with(&deepl, "L'homme  lit.", None, "fr", "en")
            .unwrap();
        assert_eq!(
            first,
            Translation {
                text: "The man reads.".into(),
                from_cache: false
            }
        );
        server.join().unwrap();
        // The mock server is gone: this only works if no request is made.
        let second = app
            .translate_with(&deepl, "L'homme lit.", None, "fr", "en")
            .unwrap();
        assert_eq!(
            second,
            Translation {
                text: "The man reads.".into(),
                from_cache: true
            }
        );
    }

    #[test]
    fn a_word_is_cached_per_sentence_it_was_translated_in() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"reads"}]}"#);
        app.translate_with(&deepl, "lit", Some("Il lit."), "fr", "en")
            .unwrap();
        server.join().unwrap();
        let (deepl, server) = mock_deepl(200, r#"{"translations":[{"text":"bed"}]}"#);
        let bed = app
            .translate_with(&deepl, "lit", Some("Le lit."), "fr", "en")
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            bed,
            Translation {
                text: "bed".into(),
                from_cache: false
            }
        );
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        let reads = app
            .translate_with(&offline, "lit", Some("Il lit."), "fr", "en")
            .unwrap();
        assert_eq!(
            reads,
            Translation {
                text: "reads".into(),
                from_cache: true
            }
        );
    }

    #[test]
    fn translation_errors_are_typed_and_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let (deepl, server) = mock_deepl(456, "{}");
        assert!(matches!(
            app.translate_with(&deepl, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationQuotaExceeded)
        ));
        server.join().unwrap();
        let (deepl, server) = mock_deepl(403, "{}");
        assert!(matches!(
            app.translate_with(&deepl, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationKeyRejected)
        ));
        server.join().unwrap();
    }

    #[test]
    fn being_offline_is_translation_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        assert!(matches!(
            app.translate_with(&offline, "chat", None, "fr", "en"),
            Err(AllreadsError::TranslationUnavailable { .. })
        ));
    }

    #[test]
    fn empty_text_or_key_is_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        let app = new_app(&dir);
        assert!(matches!(
            app.translate("chat".into(), None, "fr".into(), "en".into(), "  ".into()),
            Err(AllreadsError::InvalidInput { .. })
        ));
        let offline = DeepL::with_base_url("k", "http://127.0.0.1:9");
        assert!(matches!(
            app.translate_with(&offline, "   ", None, "fr", "en"),
            Err(AllreadsError::InvalidInput { .. })
        ));
    }

    #[test]
    fn a_key_that_reads_usage_reports_it() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[(
            200,
            r#"{"character_count":12,"character_limit":500000}"#,
        )]);
        let status = check_with(&DeepL::with_base_url("k", &url)).unwrap();
        assert_eq!(status.characters_used, Some(12));
        assert_eq!(server.join().unwrap().len(), 1);
    }

    #[test]
    fn a_scoped_key_that_can_only_translate_still_works() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[
            (403, r#"{"message":"Forbidden"}"#),
            (200, r#"{"translations":[{"text":"ok"}]}"#),
        ]);
        let status = check_with(&DeepL::with_base_url("k", &url)).unwrap();
        assert_eq!(
            status,
            DeepLKeyStatus {
                characters_used: None,
                character_limit: None
            }
        );
        let requests = server.join().unwrap();
        assert!(requests[1].starts_with("POST /v2/translate "));
    }

    #[test]
    fn a_key_refused_for_both_is_rejected() {
        let (url, server) = allreads_core::translate::mock_server::serve(&[
            (403, r#"{"message":"Forbidden"}"#),
            (403, r#"{"message":"Forbidden"}"#),
        ]);
        assert!(matches!(
            check_with(&DeepL::with_base_url("k", &url)),
            Err(AllreadsError::TranslationKeyRejected)
        ));
        server.join().unwrap();
    }

    #[test]
    fn an_empty_deepl_key_is_invalid_input() {
        assert!(matches!(
            check_deepl_key("  ".into()),
            Err(AllreadsError::InvalidInput { .. })
        ));
    }
}
