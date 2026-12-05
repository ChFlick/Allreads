package io.github.chflick.allreads.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.data.SpeechEngine
import io.github.chflick.allreads.ui.AppText
import kotlinx.coroutines.launch

/**
 * Settings → AnkiDroid → Card audio: sentence recordings on cards, the voice
 * that records them, what happens when it cannot, the cards waiting for
 * audio, and recreating every card Allreads made.
 */
@Composable
internal fun CardAudioSection(services: Services) {
    val settings by services.settings.settings.collectAsStateWithLifecycle()
    val waitingAnki by services.ankiSync.waiting.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var refresh by remember { mutableIntStateOf(0) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 12.dp)) {
        SwitchSetting(
            title = stringResource(R.string.noun_articles_on_cards),
            description = stringResource(R.string.noun_articles_on_cards_summary),
            checked = settings.ankiNounArticles,
            onCheckedChange = { on -> services.settings.update { it.copy(ankiNounArticles = on) } },
        )
        Text(stringResource(R.string.card_audio), style = MaterialTheme.typography.titleMedium)
        SwitchSetting(
            title = stringResource(R.string.sentence_audio_on_cards),
            description = stringResource(R.string.sentence_audio_on_cards_summary),
            checked = settings.ankiAudio,
            onCheckedChange = { on -> services.settings.update { it.copy(ankiAudio = on) } },
        )
        if (settings.ankiAudio) {
            val same = AppText.get(R.string.card_voice_same, settings.speechEngine.label)
            SettingsDropdown(
                label = stringResource(R.string.card_voice),
                selected = SpeechEngine.entries.firstOrNull { it.name == settings.ankiAudioEngine }?.label ?: same,
                options = listOf(same to "") + SpeechEngine.entries.map { it.label to it.name },
                onSelect = { name -> services.settings.update { it.copy(ankiAudioEngine = name) } },
            )
            Text(stringResource(R.string.card_voice_hint), style = MaterialTheme.typography.bodySmall)
            val fallbacks = listOf(
                AppText.get(R.string.card_audio_fallback_phone) to "Phone",
                AppText.get(R.string.card_audio_fallback_wait) to "Wait",
            )
            SettingsDropdown(
                label = stringResource(R.string.card_audio_fallback),
                selected = fallbacks.firstOrNull { it.second == settings.ankiAudioFallback }?.first ?: fallbacks.first().first,
                options = fallbacks,
                onSelect = { choice -> services.settings.update { it.copy(ankiAudioFallback = choice) } },
            )
            val waiting by produceState(0, waitingAnki, refresh, settings.ankiAudioFallback) {
                value = runCatching { services.repository.cardsWaitingForAudio() }.getOrDefault(0)
            }
            if (waiting > 0 && settings.ankiAudioFallback == "Wait") {
                Text(
                    AppText.plural(R.plurals.cards_waiting_for_audio, waiting, waiting),
                    style = MaterialTheme.typography.bodyMedium,
                )
                TextButton(onClick = {
                    scope.launch {
                        runCatching { services.repository.sendWaitingWithoutAudio() }
                        refresh++
                        services.syncAnki()
                    }
                }) { Text(stringResource(R.string.send_them_without_audio)) }
            }
        }
        RecreateCards(services)
    }
}

/** "Recreate all cards…", with a dialog that says what it does and how many notes. */
@Composable
private fun RecreateCards(services: Services) {
    val scope = rememberCoroutineScope()
    var asking by remember { mutableStateOf<Int?>(null) }
    var result by remember { mutableStateOf<String?>(null) }
    OutlinedButton(onClick = {
        scope.launch { asking = runCatching { services.repository.ankiNoteCount() }.getOrDefault(0) }
    }) { Text(stringResource(R.string.recreate_all_cards)) }
    result?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    asking?.let { count ->
        AlertDialog(
            onDismissRequest = { asking = null },
            title = { Text(stringResource(R.string.recreate_all_cards_title)) },
            text = { Text(AppText.plural(R.plurals.recreate_all_cards_text, count, count)) },
            confirmButton = {
                TextButton(enabled = count > 0, onClick = {
                    asking = null
                    scope.launch {
                        val deleted = runCatching { services.ankiSync.recreate() }.getOrNull()
                        result = if (deleted == null) {
                            AppText.get(R.string.recreate_not_ready)
                        } else {
                            AppText.plural(R.plurals.recreated_cards, deleted, deleted)
                        }
                    }
                }) { Text(stringResource(R.string.recreate)) }
            },
            dismissButton = { TextButton(onClick = { asking = null }) { Text(stringResource(android.R.string.cancel)) } },
        )
    }
}
