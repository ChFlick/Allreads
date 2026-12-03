package io.github.chflick.allreads.ui.reader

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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import io.github.chflick.allreads.ui.HeadphonesIcon
import io.github.chflick.allreads.ui.PauseIcon
import io.github.chflick.allreads.ui.SkipNextIcon
import io.github.chflick.allreads.ui.SkipPreviousIcon

/** The speeds the bar's speed button steps through. */
private val listeningSpeeds = listOf(0.75f, 1.0f, 1.25f, 1.5f)

/** The next speed after [rate], back to the slowest after the fastest. */
internal fun nextSpeed(rate: Float): Float =
    listeningSpeeds.firstOrNull { it > rate + 0.01f } ?: listeningSpeeds.first()

/**
 * The controls at the bottom of the reader while listening: previous
 * sentence, play/pause, next sentence, speed, a menu, and close. Above them,
 * "Back to the voice" when the page no longer follows the sentence being read.
 */
@Composable
fun ListeningBar(
    listening: ListeningState,
    following: Boolean,
    rate: Float,
    stopAtChapterEnd: Boolean,
    actions: ReaderActions,
    twice: Boolean = false,
    onFollow: () -> Unit,
) {
    var menuOpen by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        if (!following) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                AssistChip(onClick = onFollow, label = { Text(stringResource(R.string.back_to_the_voice)) })
            }
        }
        Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth()) {
            Row(
                Modifier.navigationBarsPadding().padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                TextButton(onClick = { actions.onSpeed(nextSpeed(rate)) }) {
                    Text("${rate.toString().trimEnd('0').trimEnd('.')}×")
                }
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
                    IconButton(onClick = actions.onRepeat) {
                        Icon(Icons.Default.Refresh, contentDescription = stringResource(R.string.repeat_the_sentence))
                    }
                }
                Row {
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

/**
 * The listening options in the reader's ⋮ menu, under a "Listening" heading
 * so they read as audio options; the same as in the listening bar's menu.
 */
@Composable
fun ListeningMenuSection(settings: AppSettings, actions: ReaderActions) {
    HorizontalDivider()
    Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(HeadphonesIcon, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(end = 8.dp))
        Text(stringResource(R.string.listening), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
    }
    DropdownMenuItem(
        text = { Text(stringResource(R.string.stop_at_the_end_of_the_chapter)) },
        trailingIcon = { Checkbox(checked = settings.listenStopAtChapterEnd, onCheckedChange = null) },
        onClick = { actions.onStopAtChapterEnd(!settings.listenStopAtChapterEnd) },
    )
    DropdownMenuItem(
        text = { Text(stringResource(R.string.say_each_sentence_twice)) },
        trailingIcon = { Checkbox(checked = settings.listenTwice, onCheckedChange = null) },
        onClick = { actions.onListenTwice(!settings.listenTwice) },
    )
    HorizontalDivider()
}
