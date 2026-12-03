package io.github.chflick.allreads.ui.reader

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Slider
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.ui.draw.clip
import kotlin.math.roundToInt
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.chflick.allreads.R
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.SpeechEngine
import io.github.chflick.allreads.ui.AppText
import io.github.chflick.allreads.ui.settings.SettingsDropdown
import io.github.chflick.allreads.ui.settings.SwitchSetting
import io.github.chflick.allreads.ui.PauseIcon
import io.github.chflick.allreads.ui.SkipNextIcon
import io.github.chflick.allreads.ui.SkipPreviousIcon

/**
 * The controls at the bottom of the reader while listening: a thin line for
 * how far the voice is through the chapter; speed and repeat on the left,
 * previous sentence, play/pause and next sentence in the middle, the menu and
 * close on the right. Above them, "Back to the voice" when the page no longer
 * follows the sentence being read, with an arrow towards it.
 */
@Composable
fun ListeningBar(
    listening: ListeningState,
    following: Boolean,
    rate: Float,
    stopAtChapterEnd: Boolean,
    actions: ReaderActions,
    onFollow: () -> Unit,
    twice: Boolean = false,
    /** How far through the chapter the voice is, 0–1. */
    progress: Float = 0f,
    /** Where the voice is when not followed: above the page (true), below it (false), or on it (null). */
    voiceAbove: Boolean? = null,
) {
    var menuOpen by remember { mutableStateOf(false) }
    var speedOpen by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        if (!following) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                AssistChip(
                    onClick = onFollow,
                    label = { Text(stringResource(R.string.back_to_the_voice)) },
                    leadingIcon = voiceAbove?.let { above ->
                        { Icon(if (above) Icons.Default.KeyboardArrowUp else Icons.Default.KeyboardArrowDown, contentDescription = null) }
                    },
                )
            }
        }
        Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.navigationBarsPadding()) {
                val shown by animateFloatAsState(progress.coerceIn(0f, 1f), label = "listening progress")
                LinearProgressIndicator(
                    progress = { shown },
                    modifier = Modifier.fillMaxWidth().height(2.dp),
                    drawStopIndicator = {},
                    gapSize = 0.dp,
                    trackColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f),
                )
                Row(
                    Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // Left: the quieter controls.
                    Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                        Box {
                            Surface(
                                shape = RoundedCornerShape(50),
                                color = MaterialTheme.colorScheme.secondaryContainer,
                                contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(50))
                                    .clickable(onClickLabel = stringResource(R.string.choose_speed)) { speedOpen = true },
                            ) {
                                Text(speedLabel(rate), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
                            }
                            DropdownMenu(expanded = speedOpen, onDismissRequest = { speedOpen = false }) {
                                var chosen by remember { mutableFloatStateOf(rate) }
                                Column(Modifier.width(260.dp).padding(horizontal = 16.dp, vertical = 8.dp)) {
                                    Text(stringResource(R.string.speed_value, speedLabel(chosen)), style = MaterialTheme.typography.labelLarge)
                                    Slider(
                                        value = chosen,
                                        onValueChange = { chosen = (it * 20).roundToInt() / 20f },
                                        onValueChangeFinished = { actions.onSpeed(chosen) },
                                        valueRange = AppSettings.speechRates,
                                        steps = 19,
                                    )
                                }
                            }
                        }
                        IconButton(onClick = actions.onRepeat) {
                            Icon(Icons.Default.Refresh, contentDescription = stringResource(R.string.repeat_the_sentence), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    // Middle: the main controls.
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = { actions.onSkipListening(-1) }) {
                            Icon(SkipPreviousIcon, contentDescription = stringResource(R.string.previous_sentence))
                        }
                        FilledIconButton(onClick = if (listening.playing) actions.onPauseListening else actions.onResumeListening) {
                            Icon(
                                if (listening.playing) PauseIcon else Icons.Default.PlayArrow,
                                contentDescription = stringResource(if (listening.playing) R.string.pause else R.string.play),
                            )
                        }
                        IconButton(onClick = { actions.onSkipListening(1) }) {
                            Icon(SkipNextIcon, contentDescription = stringResource(R.string.next_sentence))
                        }
                    }
                    // Right: options and close.
                    Row(Modifier.weight(1f), horizontalArrangement = Arrangement.End) {
                        Box {
                            IconButton(onClick = { menuOpen = true }) {
                                Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.listening_options))
                            }
                            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.stop_at_the_end_of_the_chapter)) },
                                    trailingIcon = { Checkbox(checked = stopAtChapterEnd, onCheckedChange = null) },
                                    onClick = { actions.onStopAtChapterEnd(!stopAtChapterEnd) },
                                )
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.say_each_sentence_twice)) },
                                    trailingIcon = { Checkbox(checked = twice, onCheckedChange = null) },
                                    onClick = { actions.onListenTwice(!twice) },
                                )
                            }
                        }
                        IconButton(onClick = actions.onStopListening) {
                            Icon(Icons.Default.Close, contentDescription = stringResource(R.string.stop_listening))
                        }
                    }
                }
            }
        }
    }
}

/** A speed as the bar shows it: "1×", "0.75×", "1.25×". */
private fun speedLabel(rate: Float): String = "${((rate * 100).roundToInt() / 100f).toString().trimEnd('0').trimEnd('.')}×"

/**
 * The listening options, in a sheet from the reader's ⋮ menu (like "Text and
 * page"): what happens at a chapter's end, saying sentences twice, the pause
 * between sentences, this book's speed, and the phone's voice for listening.
 */
@Composable
fun ListeningOptions(
    settings: AppSettings,
    rate: Float,
    actions: ReaderActions,
    onPause: (Float) -> Unit,
    onListenWithPhone: (Boolean) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        var chosen by remember(rate) { mutableFloatStateOf(rate) }
        Text(stringResource(R.string.listening_this_book_speed) + " · " + speedLabel(chosen), style = MaterialTheme.typography.labelLarge)
        Slider(
            value = chosen,
            onValueChange = { chosen = (it * 20).roundToInt() / 20f },
            onValueChangeFinished = { actions.onSpeed(chosen) },
            valueRange = AppSettings.speechRates,
            steps = 19,
        )
        val pauses = listOf(0f to R.string.listen_pause_none, 0.3f to R.string.listen_pause_short, 0.6f to R.string.listen_pause_medium, 1f to R.string.listen_pause_long)
        SettingsDropdown(
            label = stringResource(R.string.listen_pause),
            selected = stringResource(pauses.minBy { kotlin.math.abs(it.first - settings.listenPause) }.second),
            options = pauses.map { AppText.get(it.second) to it.first },
            onSelect = onPause,
        )
        SwitchSetting(
            title = stringResource(R.string.stop_at_the_end_of_the_chapter),
            checked = settings.listenStopAtChapterEnd,
            onCheckedChange = actions.onStopAtChapterEnd,
        )
        SwitchSetting(
            title = stringResource(R.string.say_each_sentence_twice),
            checked = settings.listenTwice,
            onCheckedChange = actions.onListenTwice,
        )
        if (settings.speechEngine != SpeechEngine.Phone) {
            SwitchSetting(
                title = stringResource(R.string.listen_with_phone_voice),
                description = stringResource(R.string.listen_with_phone_voice_summary),
                checked = settings.listenWithPhone,
                onCheckedChange = onListenWithPhone,
            )
        }
    }
}
