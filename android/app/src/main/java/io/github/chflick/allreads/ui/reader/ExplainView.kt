package io.github.chflick.allreads.ui.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.dp
import io.github.chflick.allreads.R
import io.github.chflick.allreads.ui.AppText
import uniffi.allreads_ffi.Explanation
import uniffi.allreads_ffi.explanationNotes

/** An "Explain" request and its answer. */
sealed interface ExplainState {
    data object Loading : ExplainState
    /** The answer so far, while it is written. */
    data class Streaming(val partial: Explanation) : ExplainState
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

/** The answer as plain text, for a word's notes (and so its Anki card): the core writes it, without the word marks. */
fun Explanation.asNotes(): String = explanationNotes(
    this,
    listOf(R.string.explain_literal, R.string.explain_natural, R.string.explain_why, R.string.explain_grammar, R.string.explain_expression)
        .map { AppText.get(it) },
)

/** A section's lines: points ("• ...") apart from plain text; a point's text without its bullet. */
internal fun sectionLines(text: String): List<Pair<Boolean, String>> =
    text.lines().map { it.trim() }.filter { it.isNotEmpty() }.map { line ->
        if (line.startsWith("• ") || line.startsWith("- ")) true to line.drop(2).trim() else false to line
    }

/** [text] with the book-language words the model marked as `*...*` in italics and [color]. */
internal fun markedWords(text: String, color: Color): AnnotatedString = buildAnnotatedString {
    // An odd asterisk at the end is shown as it is.
    val parts = text.split('*')
    parts.forEachIndexed { index, part ->
        val marked = index % 2 == 1 && index < parts.lastIndex
        when {
            marked -> withStyle(SpanStyle(fontStyle = FontStyle.Italic, color = color)) { append(part) }
            index % 2 == 1 -> append("*$part")
            else -> append(part)
        }
    }
}

/** One section's body: plain lines as paragraphs, points as a list with a hanging indent. */
@Composable
private fun SectionBody(text: String) {
    val style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 22.sp)
    val wordColor = MaterialTheme.colorScheme.tertiary
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        sectionLines(text).forEach { (point, line) ->
            if (point) {
                Row {
                    Text("•", style = style, modifier = Modifier.width(16.dp))
                    Text(markedWords(line, wordColor), style = style, modifier = Modifier.weight(1f))
                }
            } else {
                Text(markedWords(line, wordColor), style = style)
            }
        }
    }
}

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
            is ExplainState.Streaming -> {
                ExplanationCard(state.partial, writing = true)
            }
            is ExplainState.Shown -> {
                ExplanationCard(state.explanation, writing = false)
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

/** The answer in its sections; while [writing], with a small indicator that more is coming. */
@Composable
private fun ExplanationCard(explanation: Explanation, writing: Boolean) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            explanation.sections().forEach { (title, text) ->
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (title.isNotEmpty()) {
                        Text(title, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                    }
                    SectionBody(text)
                }
            }
            if (writing) {
                CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
            }
        }
    }
}
