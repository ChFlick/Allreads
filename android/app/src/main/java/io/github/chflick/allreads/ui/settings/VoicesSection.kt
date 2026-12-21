package io.github.chflick.allreads.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.data.SpeechEngine
import io.github.chflick.allreads.speech.CloudSpeech
import io.github.chflick.allreads.speech.SpeechLists
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.describe
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.VoiceService

/**
 * Settings → Read aloud: who reads. The phone's voices (with a choice of its
 * installed engines, e.g. Maise), an online service with its key and model,
 * or a speech server on the reader's network.
 */
@Composable
internal fun VoiceEngineSettings(services: Services) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val engine = settings.speechEngine
    SettingsDropdown(
        label = stringResource(R.string.voices_from),
        selected = engine.label,
        options = SpeechEngine.entries.map { it.label to it },
        onSelect = { choice -> services.settings.update { it.copy(speechEngine = choice) } },
    )
    when (engine) {
        SpeechEngine.Phone -> PhoneEngineChoice(services)
        SpeechEngine.Local -> {
            LocalServerFields(services)
            VoiceKeyFields(services, engine, optional = true)
        }
        else -> VoiceKeyFields(services, engine, optional = false)
    }
    if (engine != SpeechEngine.Phone) {
        ModelChoice(services, engine)
        Text(stringResource(R.string.voice_privacy), style = MaterialTheme.typography.bodySmall)
        // Online voices cost per character; a whole book is a lot of characters.
        SwitchSetting(
            title = stringResource(R.string.listen_with_phone_voice),
            description = stringResource(R.string.listen_with_phone_voice_summary),
            checked = settings.listenWithPhone,
            onCheckedChange = { on -> services.settings.update { it.copy(listenWithPhone = on) } },
        )
    }
}

/**
 * The model: chosen from the service's list (with what each is good at) when
 * it has one, else typed. Empty uses the service's usual model.
 */
@Composable
private fun ModelChoice(services: Services, engine: SpeechEngine) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val hints by services.apiKeys.voiceKeyHints.collectAsStateWithLifecycle()
    val chosen = settings.speechModels[engine.name].orEmpty()
    // The list saved last time shows at once; a fresh one replaces it when it arrives.
    val lists = remember { SpeechLists(services.cacheDir) }
    val listKey = "models:${engine.name}:${settings.localSpeechUrl}:${hints[engine]}"
    var loading by remember(listKey) { mutableStateOf(true) }
    val models by produceState(
        lists.read(listKey).orEmpty().filter { it.size >= 3 }.map { uniffi.allreads_ffi.VoiceModelOption(it[0], it[1], it[2], emptyList()) },
        listKey,
    ) {
        try {
            val service = CloudSpeech.serviceFor(engine, settings.localSpeechUrl) ?: return@produceState
            val key = withContext(Dispatchers.IO) {
                services.apiKeys.voiceKey(engine)
                    ?: if (engine == SpeechEngine.OpenRouter) services.apiKeys.aiKey(io.github.chflick.allreads.data.AiProviderChoice.OpenRouter) else null
            } ?: if (engine == SpeechEngine.Local) "" else return@produceState
            val fresh = runCatching { services.repository.voiceModels(service, key) }.getOrNull() ?: return@produceState
            value = fresh
            withContext(Dispatchers.IO) { lists.write(listKey, fresh.map { listOf(it.id, it.name, it.description) }) }
        } finally {
            loading = false
        }
    }
    val usual = AppText.get(R.string.voice_model_usual, engine.defaultModel.ifBlank { AppText.get(R.string.voice_model_default) })
    if (models.isNotEmpty()) {
        SettingsDropdown(
            label = stringResource(R.string.voice_model),
            selected = models.firstOrNull { it.id == chosen }?.name ?: chosen.ifBlank { usual },
            options = listOf(usual to "") + models.map { it.name.ifBlank { it.id } to it.id },
            onSelect = { id -> services.settings.update { it.copy(speechModels = it.speechModels + (engine.name to id)) } },
        )
        models.firstOrNull { it.id == chosen.ifBlank { engine.defaultModel } }?.description?.takeIf { it.isNotBlank() }?.let {
            Text(it, style = MaterialTheme.typography.bodySmall)
        }
    } else if (loading) {
        // Not a text field while the list is on its way: it would be replaced in a moment.
        SettingsDropdown(
            label = stringResource(R.string.voice_model),
            selected = chosen.ifBlank { usual },
            options = listOf(AppText.get(R.string.voice_models_loading) to chosen),
            onSelect = {},
        )
    } else {
        var typed by remember(engine) { mutableStateOf(chosen) }
        OutlinedTextField(
            value = typed,
            onValueChange = { text ->
                typed = text
                services.settings.update { it.copy(speechModels = it.speechModels + (engine.name to text.trim())) }
            },
            label = { Text(stringResource(R.string.voice_model)) },
            placeholder = { Text(engine.defaultModel.ifBlank { AppText.get(R.string.voice_model_default) }) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
    }
    // A second model for single words, where the service has one that suits them better.
    engine.defaultWordModel?.let { usualWord ->
        val chosenWord = settings.speechWordModels[engine.name].orEmpty()
        val usualLabel = AppText.get(R.string.voice_model_usual, models.firstOrNull { it.id == usualWord }?.name ?: usualWord)
        if (models.isNotEmpty()) {
            SettingsDropdown(
                label = stringResource(R.string.voice_word_model),
                selected = models.firstOrNull { it.id == chosenWord }?.name ?: chosenWord.ifBlank { usualLabel },
                options = listOf(usualLabel to "") + models.map { it.name.ifBlank { it.id } to it.id },
                onSelect = { id -> services.settings.update { it.copy(speechWordModels = it.speechWordModels + (engine.name to id)) } },
            )
        }
        Text(stringResource(R.string.voice_word_model_hint), style = MaterialTheme.typography.bodySmall)
    }
    modelsHint(engine)?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall) }
}

/** The phone's installed text-to-speech engines; "Phone default" uses Android's own choice. */
@Composable
private fun PhoneEngineChoice(services: Services) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val engines by produceState(emptyList<io.github.chflick.allreads.speech.PhoneEngine>()) {
        value = runCatching { services.speech.phoneEngines() }.getOrDefault(emptyList())
    }
    val default = AppText.get(R.string.phone_default_engine)
    SettingsDropdown(
        label = stringResource(R.string.phone_engine),
        selected = engines.firstOrNull { it.packageName == settings.phoneEngine }?.label ?: default,
        options = listOf(default to "") + engines.map { it.label to it.packageName },
        onSelect = { choice -> services.settings.update { it.copy(phoneEngine = choice) } },
    )
    Text(stringResource(R.string.phone_engine_hint), style = MaterialTheme.typography.bodySmall)
}

/** A local server's address. */
@Composable
private fun LocalServerFields(services: Services) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    var address by remember { mutableStateOf(settings.localSpeechUrl) }
    OutlinedTextField(
        value = address,
        onValueChange = { text ->
            address = text
            services.settings.update { it.copy(localSpeechUrl = text.trim()) }
        },
        label = { Text(stringResource(R.string.local_server_address)) },
        placeholder = { Text("http://192.168.1.20:8880/v1") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    Text(stringResource(R.string.local_server_hint), style = MaterialTheme.typography.bodySmall)
}

/** A service's key: saved only once the service accepts it (a local server: once it answers). */
@Composable
private fun VoiceKeyFields(services: Services, engine: SpeechEngine, optional: Boolean) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val hints by services.apiKeys.voiceKeyHints.collectAsStateWithLifecycle()
    val hint = hints[engine]
    // Not saveable: Android writes saved state to disk, where a key does not belong.
    var input by remember(engine) { mutableStateOf("") }
    var status by remember(engine) { mutableStateOf<String?>(null) }
    var checking by remember(engine) { mutableStateOf(false) }
    val uri = LocalUriHandler.current
    val scope = rememberCoroutineScope()
    val aiHints by services.apiKeys.aiKeyHints.collectAsStateWithLifecycle()
    val sharedHint = aiHints[io.github.chflick.allreads.data.AiProviderChoice.OpenRouter]?.takeIf { engine == SpeechEngine.OpenRouter && hint == null }
    Text(
        hint?.let { AppText.get(R.string.ai_key_saved, it) }
            ?: sharedHint?.let { AppText.get(R.string.voice_uses_explain_key, it) }
            ?: AppText.get(if (optional) R.string.voice_key_optional else R.string.ai_no_key),
        style = MaterialTheme.typography.bodyMedium,
    )
    // How to set up this service's key (permissions, where to get it).
    engine.helpId?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall) }
    engine.keyUrl?.takeIf { hint == null }?.let { url ->
        TextButton(onClick = { uri.openUri(url) }) { Text(stringResource(R.string.voice_get_a_key, engine.label)) }
    }
    OutlinedTextField(
        value = input,
        onValueChange = { input = it },
        label = { Text(stringResource(if (hint != null) R.string.ai_replace_key else R.string.ai_key)) },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val service: VoiceService? = CloudSpeech.serviceFor(engine, settings.localSpeechUrl)
        Button(
            enabled = !checking && service != null && (input.isNotBlank() || optional),
            onClick = {
                val key = input.trim()
                checking = true
                status = AppText.get(R.string.voice_checking)
                scope.launch {
                    val result = runCatching { services.repository.checkVoiceKey(service!!, key) }
                    checking = false
                    status = result.fold({ AppText.get(R.string.voice_check_ok) }, { describe(it) })
                    if (result.isSuccess && key.isNotEmpty()) {
                        runCatching { withContext(Dispatchers.IO) { services.apiKeys.saveVoiceKey(engine, key) } }
                            .onSuccess { input = "" }
                            .onFailure { status = AppText.get(R.string.key_not_saved) }
                    }
                }
            },
        ) { Text(stringResource(if (input.isBlank() && optional) R.string.voice_check else R.string.ai_save_key)) }
        if (hint != null) TextButton(onClick = { services.apiKeys.clearVoiceKey(engine) }) { Text(stringResource(R.string.remove)) }
    }
    status?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
}

/** What to know about a service's models and voices, if anything. */
private fun modelsHint(engine: SpeechEngine): Int? = when (engine) {
    SpeechEngine.ElevenLabs -> R.string.elevenlabs_models_hint
    SpeechEngine.MiniMax -> R.string.minimax_models_hint
    SpeechEngine.Gradium -> R.string.gradium_models_hint
    SpeechEngine.Cartesia -> R.string.cartesia_models_hint
    SpeechEngine.OpenRouter -> R.string.openrouter_voice_models_hint
    else -> null
}
