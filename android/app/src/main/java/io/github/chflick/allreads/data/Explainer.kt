package io.github.chflick.allreads.data

import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AiProviderKind
import uniffi.allreads_ffi.ExplainInput
import uniffi.allreads_ffi.ExplainKind
import uniffi.allreads_ffi.Explanation

/** The core's provider for a choice in Settings. */
fun AiProviderChoice.aiProviderKind(): AiProviderKind = when (this) {
    AiProviderChoice.OpenRouter -> AiProviderKind.OpenRouter
    AiProviderChoice.Google -> AiProviderKind.Google
}

/** Why Explain cannot run yet: no key, or no model chosen. */
class ExplainNotReady(message: String) : IllegalStateException(message)

/**
 * "Explain" with the provider, model and answer language from Settings and
 * the key from the Keystore. Fails with [ExplainNotReady] until both are set.
 */
class Explainer(
    private val repository: Repository,
    private val settings: SettingsStore,
    private val apiKeys: ApiKeyStore,
    scope: CoroutineScope,
) {
    /** True when the chosen provider has a key, so the Explain buttons are offered. */
    val available: StateFlow<Boolean> = combine(settings.settings, apiKeys.aiKeyHints) { current, hints ->
        current.aiProvider in hints
    }.stateIn(scope, SharingStarted.Eagerly, settings.settings.value.aiProvider in apiKeys.aiKeyHints.value)

    suspend fun explain(
        kind: ExplainKind,
        text: String,
        sentence: String,
        context: String,
        languageCode: String,
        fresh: Boolean = false,
    ): Result<Explanation> = try {
        Result.success(ask(kind, text, sentence, context, languageCode, fresh))
    } catch (cancelled: CancellationException) {
        // A closed screen stops the request; that is not a failure to show.
        throw cancelled
    } catch (error: Exception) {
        Result.failure(error)
    }

    private suspend fun ask(
        kind: ExplainKind,
        text: String,
        sentence: String,
        context: String,
        languageCode: String,
        fresh: Boolean,
    ): Explanation {
        val current = settings.settings.value
        // Decrypting goes through the Android Keystore, so keep it off the main thread.
        val key = withContext(Dispatchers.IO) { apiKeys.aiKey(current.aiProvider) }
            ?: throw ExplainNotReady(AppText.get(R.string.ai_needs_a_key))
        if (current.aiModel.isBlank()) throw ExplainNotReady(AppText.get(R.string.ai_needs_a_model))
        val answerLanguage = if (current.explainInBookLanguage) languageCode else current.nativeLanguage
        return repository.explain(
            ExplainInput(kind, text, sentence, context, languageCode, answerLanguage),
            current.aiProvider.aiProviderKind(),
            current.aiModelsToAsk,
            key,
            fresh,
        )
    }
}

/** True when the answer has nothing to show. */
val Explanation.isEmpty: Boolean
    get() = listOf(literal, natural, why, grammar, expression, plain).all { it.isBlank() }
