package io.github.chflick.allreads.data

import io.github.chflick.allreads.BuildConfig
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AiProviderKind
import uniffi.allreads_ffi.ExplainInput
import uniffi.allreads_ffi.ExplainListener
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

    /**
     * Explains [text]. With "Stream answers" on, [onPartial] gets the answer
     * while it is written, on a background thread; the result is the
     * finished answer either way.
     */
    suspend fun explain(
        kind: ExplainKind,
        text: String,
        sentence: String,
        context: String,
        languageCode: String,
        fresh: Boolean = false,
        onPartial: ((Explanation) -> Unit)? = null,
    ): Result<Explanation> = try {
        Result.success(ask(kind, text, sentence, context, languageCode, fresh, onPartial))
    } catch (cancelled: CancellationException) {
        // A closed screen stops the request; that is not a failure to show.
        throw cancelled
    } catch (error: Exception) {
        // A streamed answer stopped because this request was cancelled comes back as an
        // error from the core: rethrow the cancellation rather than show it as a failure.
        currentCoroutineContext().ensureActive()
        Result.failure(error)
    }

    private suspend fun ask(
        kind: ExplainKind,
        text: String,
        sentence: String,
        context: String,
        languageCode: String,
        fresh: Boolean,
        onPartial: ((Explanation) -> Unit)?,
    ): Explanation {
        val current = settings.settings.value
        // Decrypting goes through the Android Keystore, so keep it off the main thread.
        val key = withContext(Dispatchers.IO) { apiKeys.aiKey(current.aiProvider) }
            ?: throw ExplainNotReady(AppText.get(R.string.ai_needs_a_key))
        if (current.aiModel.isBlank()) throw ExplainNotReady(AppText.get(R.string.ai_needs_a_model))
        val answerLanguage = if (current.explainInBookLanguage) languageCode else current.nativeLanguage
        val input = ExplainInput(kind, text, sentence, context, languageCode, answerLanguage)
        val provider = current.aiProvider.aiProviderKind()
        val started = System.nanoTime()
        if (!current.streamExplain || onPartial == null) {
            return repository.explain(input, provider, current.aiModelsToAsk, key, fresh)
                .also { logTiming("whole", started, null) }
        }
        // The Rust side keeps writing until the listener says stop: stop once this request is cancelled.
        val job = currentCoroutineContext()[Job]
        var firstShown: Long? = null
        val listener = object : ExplainListener {
            override fun onPartial(partial: Explanation): Boolean {
                if (job?.isActive == false) return false
                if (firstShown == null && !partial.isEmpty) firstShown = System.nanoTime()
                onPartial(partial)
                return true
            }
        }
        return repository.explainStreaming(input, provider, current.aiModelsToAsk, key, fresh, listener)
            .also { logTiming("streamed", started, firstShown) }
    }

    /** Debug builds log how long an answer took, to compare the two ways; never the text or the key. */
    private fun logTiming(way: String, started: Long, firstShown: Long?) {
        if (!BuildConfig.DEBUG) return
        val ms = { at: Long -> (at - started) / 1_000_000 }
        val first = firstShown?.let { " first=${ms(it)}ms" }.orEmpty()
        runCatching { android.util.Log.d("Explain", "$way$first total=${ms(System.nanoTime())}ms") }
    }
}

/** True when the answer has nothing to show. */
val Explanation.isEmpty: Boolean
    get() = listOf(literal, natural, why, grammar, expression, plain).all { it.isBlank() }
