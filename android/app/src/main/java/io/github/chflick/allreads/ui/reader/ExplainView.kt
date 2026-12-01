package io.github.chflick.allreads.ui.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import uniffi.allreads_ffi.Explanation

/** An "Explain" request and its answer. */
sealed interface ExplainState {
    data object Loading : ExplainState
    data class Shown(val explanation: Explanation) : ExplainState
    data class Failed(val message: String) : ExplainState
}

/** The answer's sections with their headings, empty ones left out. */
fun Explanation.sections(): List<Pair<String, String>> = listOf(
    AppText.get(R.string.explain_literal) to literal,
    AppText.get(R.string.explain_natural) to natural,
    AppText.get(R.string.explain_why) to why,
    AppText.get(R.string.explain_grammar) to grammar,
    AppText.get(R.string.explain_expression) to expression,
).filter { it.second.isNotBlank() }.ifEmpty { listOf("" to plain) }.filter { it.second.isNotBlank() }

/** The answer as plain text, for a word's notes (and so its Anki card). */
fun Explanation.asNotes(): String =
    sections().joinToString("\n") { (title, text) -> if (title.isEmpty()) text else "$title: $text" }

/**
 * "Explain" and its answer: a button until asked, then the answer in short
 * sections, with "Ask again" and, where given, "Save to notes".
 */
@Composable
fun ExplainBlock(
    state: ExplainState?,
    onExplain: (fresh: Boolean) -> Unit,
    modifier: Modifier = Modifier,
    onSaveToNotes: ((String) -> Unit)? = null,
) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        when (state) {
            null -> OutlinedButton(onClick = { onExplain(false) }) { Text(stringResource(R.string.explain)) }
            ExplainState.Loading -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                Text(stringResource(R.string.explaining), style = MaterialTheme.typography.bodySmall)
            }
            is ExplainState.Failed -> Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    state.message,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = { onExplain(true) }) { Text(stringResource(R.string.retry)) }
            }
            is ExplainState.Shown -> {
                Surface(
                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        state.explanation.sections().forEach { (title, text) ->
                            Column {
                                if (title.isNotEmpty()) {
                                    Text(title, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                                }
                                Text(text, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
                Row {
                    TextButton(onClick = { onExplain(true) }) { Text(stringResource(R.string.explain_again)) }
                    if (onSaveToNotes != null) {
                        TextButton(onClick = { onSaveToNotes(state.explanation.asNotes()) }) {
                            Text(stringResource(R.string.explain_save_to_notes))
                        }
                    }
                }
            }
        }
    }
}
