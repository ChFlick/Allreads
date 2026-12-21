package io.github.chflick.allreads.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.AiProviderChoice
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.describe
import io.github.chflick.allreads.data.aiProviderKind
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.AiModel

/** The model list as last loaded: loading, loaded, or why it failed. */
private sealed interface ModelList {
    data object Loading : ModelList
    data class Loaded(val models: List<AiModel>) : ModelList
    data class Failed(val message: String) : ModelList
}

/**
 * Settings → AI: the provider and key for "Explain", the model, and the
 * answer language. Nothing is sent anywhere until a key is saved and the
 * reader taps Explain.
 */
@Composable
internal fun AiSettings(services: Services) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val hints by services.apiKeys.aiKeyHints.collectAsStateWithLifecycle()
    val hint = hints[settings.aiProvider]
    val hasKey = hint != null
    // Not saveable: Android writes saved state to disk, where a key does not belong.
    var input by remember { mutableStateOf("") }
    var models by remember { mutableStateOf<ModelList?>(null) }
    var showPaid by rememberSaveable { mutableStateOf(false) }
    var confirmRemove by remember { mutableStateOf(false) }
    val uri = LocalUriHandler.current
    val scope = rememberCoroutineScope()

    /** Loads the models with [key]; keeps a free model chosen. */
    suspend fun load(key: String): ModelList =
        runCatching { services.repository.aiModels(settings.aiProvider.aiProviderKind(), key) }.fold(
            { list ->
                // Start with a free model, so Explain works at once.
                if (settings.aiModel.isBlank() || list.none { it.id == settings.aiModel }) {
                    list.firstOrNull { it.free }?.let { first -> services.settings.update { it.withAiModel(first.id) } }
                }
                ModelList.Loaded(list)
            },
            { ModelList.Failed(describe(it)) },
        )

    // The saved key's models, when the page opens or the provider changes.
    LaunchedEffect(settings.aiProvider) {
        models = null
        if (settings.aiProvider !in services.apiKeys.aiKeyHints.value) return@LaunchedEffect
        models = ModelList.Loading
        val key = withContext(Dispatchers.IO) { services.apiKeys.aiKey(settings.aiProvider) }
        models = key?.let { load(it) }
    }

    /** Checks a new key with the provider, then loads the models; saves it only if both work. */
    fun save(newKey: String) {
        models = ModelList.Loading
        val provider = settings.aiProvider
        scope.launch {
            val accepted = runCatching { services.repository.checkAiKey(provider.aiProviderKind(), newKey) }
            val checked = accepted.fold({ load(newKey) }, { ModelList.Failed(describe(it)) })
            models = checked
            if (checked is ModelList.Loaded) {
                runCatching { withContext(Dispatchers.IO) { services.apiKeys.saveAiKey(provider, newKey) } }
                    .onSuccess { input = "" }
                    .onFailure { models = ModelList.Failed(AppText.get(R.string.key_not_saved)) }
            }
        }
    }

    Text(stringResource(R.string.ai_description), style = MaterialTheme.typography.bodyMedium)
    Text(stringResource(R.string.ai_privacy), style = MaterialTheme.typography.bodySmall)
    SettingsDropdown(
        label = stringResource(R.string.ai_provider),
        selected = settings.aiProvider.label,
        options = AiProviderChoice.entries.map { it.label to it },
        onSelect = { choice -> services.settings.update { it.copy(aiProvider = choice) } },
    )
    Text(
        hint?.let { AppText.get(R.string.ai_key_saved, it) } ?: AppText.get(R.string.ai_no_key),
        style = MaterialTheme.typography.bodyMedium,
    )
    if (hint == null) {
        TextButton(onClick = { uri.openUri(settings.aiProvider.keyUrl) }) {
            Text(stringResource(R.string.ai_get_a_key, settings.aiProvider.label))
        }
    }
    OutlinedTextField(
        value = input,
        onValueChange = { input = it },
        label = { Text(stringResource(if (hasKey) R.string.ai_replace_key else R.string.ai_key)) },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(enabled = input.isNotBlank() && models != ModelList.Loading, onClick = { save(input.trim()) }) {
            Text(stringResource(R.string.ai_save_key))
        }
        if (hasKey) TextButton(onClick = { confirmRemove = true }) { Text(stringResource(R.string.remove)) }
    }
    if (confirmRemove) {
        AlertDialog(
            onDismissRequest = { confirmRemove = false },
            title = { Text(stringResource(R.string.ai_remove_key)) },
            text = { Text(stringResource(R.string.ai_remove_key_message)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmRemove = false
                    services.apiKeys.clearAiKey(settings.aiProvider)
                    models = null
                }) { Text(stringResource(R.string.remove)) }
            },
            dismissButton = { TextButton(onClick = { confirmRemove = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }

    when (val list = models) {
        null -> Unit
        ModelList.Loading -> Text(stringResource(R.string.ai_loading_models), style = MaterialTheme.typography.bodySmall)
        is ModelList.Failed -> Text(list.message, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
        is ModelList.Loaded -> {
            val shown = list.models.filter { it.free || showPaid || it.id == settings.aiModel }
            val chosen = list.models.firstOrNull { it.id == settings.aiModel }
            SettingsDropdown(
                label = stringResource(R.string.ai_model),
                selected = chosen?.let(::modelLabel) ?: settings.aiModel,
                options = shown.map { modelLabel(it) to it.id },
                onSelect = { id -> services.settings.update { it.withAiModel(id) } },
            )
            // Asked in order when the chosen model is busy or down.
            repeat(AppSettings.MAX_FALLBACKS) { index ->
                // A second fallback only once there is a first.
                if (index > settings.aiFallbackModels.size) return@repeat
                val current = settings.aiFallbackModels.getOrNull(index)
                val others = shown.filter { it.id != settings.aiModel && (it.id == current || it.id !in settings.aiFallbackModels) }
                SettingsDropdown(
                    label = stringResource(R.string.ai_fallback, index + 1),
                    selected = current?.let { id -> list.models.firstOrNull { it.id == id }?.let(::modelLabel) ?: id }
                        ?: stringResource(R.string.ai_fallback_none),
                    options = listOf(AppText.get(R.string.ai_fallback_none) to null) + others.map { modelLabel(it) to it.id },
                    onSelect = { id: String? -> services.settings.update { it.withAiFallback(index, id) } },
                )
            }
            Text(stringResource(R.string.ai_fallback_description), style = MaterialTheme.typography.bodySmall)
            if (list.models.none { it.free }) {
                Text(stringResource(R.string.ai_no_free_models), style = MaterialTheme.typography.bodySmall)
            }
            SwitchSetting(
                title = stringResource(R.string.ai_show_paid),
                description = stringResource(R.string.ai_show_paid_description),
                checked = showPaid,
                onCheckedChange = { showPaid = it },
            )
        }
    }
    SwitchSetting(
        title = stringResource(R.string.ai_answer_in_book_language),
        description = stringResource(R.string.ai_answer_in_book_language_description),
        checked = settings.explainInBookLanguage,
        onCheckedChange = { on -> services.settings.update { it.copy(explainInBookLanguage = on) } },
    )
    SwitchSetting(
        title = stringResource(R.string.ai_stream),
        description = stringResource(R.string.ai_stream_description),
        checked = settings.streamExplain,
        onCheckedChange = { on -> services.settings.update { it.copy(streamExplain = on) } },
    )
}

private fun modelLabel(model: AiModel): String =
    if (model.free) AppText.get(R.string.ai_model_free, model.name) else model.name
