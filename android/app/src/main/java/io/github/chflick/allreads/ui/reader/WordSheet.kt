package io.github.chflick.allreads.ui.reader

import io.github.chflick.allreads.ui.vocab.VOCABULARY_CHECK_SOURCE
import io.github.chflick.allreads.ui.AppText
import androidx.compose.ui.res.stringResource
import io.github.chflick.allreads.R
import androidx.compose.foundation.BorderStroke
import androidx.compose.runtime.SideEffect
import androidx.compose.material3.Switch
import io.github.chflick.allreads.data.CardLayout
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp
import io.github.chflick.allreads.ui.StopIcon
import io.github.chflick.allreads.ui.theme.LevelBar
import io.github.chflick.allreads.ui.theme.Literata
import io.github.chflick.allreads.ui.theme.LocalDarkTheme
import io.github.chflick.allreads.ui.theme.highlight
import androidx.compose.material3.FilledTonalButton
import io.github.chflick.allreads.ui.settings.onMobileData
import androidx.compose.material3.AlertDialog
import io.github.chflick.allreads.data.DownloadState
import io.github.chflick.allreads.ui.megabytes
import io.github.chflick.allreads.ui.SourceBadge
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.foundation.layout.PaddingValues
import uniffi.allreads_ffi.Definition
import uniffi.allreads_ffi.DictionaryEntry
import androidx.compose.material3.IconButton
import androidx.compose.material3.Icon
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.input.ImeAction
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.Surface
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.unit.dp
import io.github.chflick.allreads.ui.theme.StatusChip
import io.github.chflick.allreads.ui.theme.longLabel
import io.github.chflick.allreads.ui.theme.wordStatusChoices
import uniffi.allreads_ffi.CardAnkiState
import uniffi.allreads_ffi.SavedCard
import uniffi.allreads_ffi.meaningChoices as coreMeaningChoices
import uniffi.allreads_ffi.MeaningOrigin
import uniffi.allreads_ffi.TextSpan
import uniffi.allreads_ffi.WordStatus

/** What the drawer would save: the status and the three text fields. */
data class WordFields(val status: WordStatus, val translation: String, val notes: String, val lemma: String)

/** The notes of the card the drawer shows: the one the core picked for this sentence. */
private fun notesShown(word: SelectedWord): String = word.cards.firstOrNull { it.notesHere }?.notes.orEmpty()

/**
 * The drawer's editable state. A status chip saves at once; text typed after
 * that is saved when the drawer closes, so nothing typed is lost.
 */
class WordDraft(word: SelectedWord) {
    // A first tap on a new word suggests level 1, the usual choice.
    var status by mutableStateOf(if (word.status == WordStatus.New) WordStatus.Learning(1u) else word.status)
    var translation by mutableStateOf(word.saved?.translation ?: "")
    var notes by mutableStateOf(notesShown(word))
    var lemma by mutableStateOf(word.saved?.lemma ?: "")
    /** What was last saved, or null while the word is unsaved. */
    var lastSaved: WordFields? by mutableStateOf(word.saved?.let { WordFields(word.status, it.translation, notesShown(word), it.lemma ?: "") })
    /** True once the user has typed in a field (not when DeepL or the dictionary filled it). */
    var typed by mutableStateOf(false)
    /**
     * True while the drawer shows a form as part of its family ("lisait" of "lire"):
     * its changes go to the family at once, so closing saves nothing for the form.
     */
    var inFamily by mutableStateOf(false)

    val fields get() = WordFields(status, translation, notes, lemma)

    /** What to save when the drawer closes: changes to a saved word, or a word the user typed into. */
    fun toSaveOnClose(): WordFields? {
        val saved = lastSaved
        if (inFamily && saved == null) return null
        return when {
            saved != null -> fields.takeIf { it != saved && it.status != WordStatus.New }
            typed -> fields.takeIf { it.status != WordStatus.New }
            else -> null
        }
    }

    /** Notes that [fields] were saved, so they are not saved again. */
    fun saved(fields: WordFields) {
        lastSaved = fields.takeIf { it.status != WordStatus.New }
        typed = false
    }

    /** The word's level was changed on the page: a double tap, or its undo. */
    fun levelChanged(to: WordStatus) {
        status = to
        lastSaved = lastSaved?.copy(status = to)
    }
}

/**
 * Step 13: the word drawer. It opens half-height with the essentials (word,
 * translation in context, status, save); pull it up for the sentence, notes
 * and a web dictionary.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun WordSheet(
    word: SelectedWord,
    onTranslate: () -> Unit,
    speakingWord: Boolean,
    onSpeak: () -> Unit,
    onDownloadDictionary: () -> Unit,
    dictionaryDownload: DownloadState?,
    onChoosePhrase: (PhraseChoice) -> Unit,
    onSave: (WordFields, close: Boolean) -> Unit,
    onDismiss: () -> Unit,
    hideTranslations: Boolean = false,
    showPhraseHint: Boolean = false,
    onPhraseHintSeen: () -> Unit = {},
    explainAvailable: Boolean = false,
    onExplain: (fresh: Boolean) -> Unit = {},
    onAddCard: (meaning: String) -> Unit = {},
    onSaveCard: (card: SavedCard, meaning: String) -> Unit = { _, _ -> },
    onSaveFamily: (WordStatus) -> Unit = {},
    onSaveCardNotes: (card: SavedCard, notes: String) -> Unit = { _, _ -> },
    editCards: Boolean = false,
    onUpdateCard: (card: SavedCard, meaning: String, notes: String) -> Unit = { _, _, _ -> },
    onDeleteCard: (card: SavedCard) -> Unit = {},
    cardLayout: CardLayout = CardLayout.Regular,
) {
    val draft = remember(word.text) { WordDraft(word) }
    val close = { draft.toSaveOnClose()?.let { onSave(it, true) } ?: onDismiss() }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState()) {
        WordSheetContent(
            word = word,
            onTranslate = onTranslate,
            speakingWord = speakingWord,
            onSpeak = onSpeak,
            onDownloadDictionary = onDownloadDictionary,
            dictionaryDownload = dictionaryDownload,
            onChoosePhrase = onChoosePhrase,
            onSave = { onSave(it, false) },
            draft = draft,
            hideTranslations = hideTranslations,
            showPhraseHint = showPhraseHint,
            onPhraseHintSeen = onPhraseHintSeen,
            explainAvailable = explainAvailable,
            onExplain = onExplain,
            onAddCard = onAddCard,
            onSaveCard = onSaveCard,
            onSaveFamily = onSaveFamily,
            onSaveCardNotes = onSaveCardNotes,
            editCards = editCards,
            onUpdateCard = onUpdateCard,
            onDeleteCard = onDeleteCard,
            cardLayout = cardLayout,
        )
    }
}

/** The drawer's contents, without the sheet around it, for previews and screenshots. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun WordSheetContent(
    word: SelectedWord,
    onTranslate: () -> Unit,
    speakingWord: Boolean,
    onSpeak: () -> Unit,
    onDownloadDictionary: () -> Unit,
    dictionaryDownload: DownloadState?,
    onChoosePhrase: (PhraseChoice) -> Unit,
    onSave: (WordFields) -> Unit,
    draft: WordDraft = remember(word.text) { WordDraft(word) },
    hideTranslations: Boolean = false,
    showPhraseHint: Boolean = false,
    onPhraseHintSeen: () -> Unit = {},
    explainAvailable: Boolean = false,
    onExplain: (fresh: Boolean) -> Unit = {},
    onAddCard: (meaning: String) -> Unit = {},
    onSaveCard: (card: SavedCard, meaning: String) -> Unit = { _, _ -> },
    onSaveFamily: (WordStatus) -> Unit = {},
    onSaveCardNotes: (card: SavedCard, notes: String) -> Unit = { _, _ -> },
    editCards: Boolean = false,
    onUpdateCard: (card: SavedCard, meaning: String, notes: String) -> Unit = { _, _, _ -> },
    onDeleteCard: (card: SavedCard) -> Unit = {},
    cardLayout: CardLayout = CardLayout.Regular,
) {
    // With "meanings in the book's language" on, translations wait for a tap on Reveal.
    var revealed by rememberSaveable(word.text) { mutableStateOf(!hideTranslations) }
    // Prefilled from the dictionary's suggestion, once it arrives, unless the word already has one.
    LaunchedEffect(word.dictionary?.suggestedLemma) {
        val suggested = word.dictionary?.suggestedLemma
        if (suggested != null && draft.lemma.isBlank() && word.saved?.lemma == null) draft.lemma = suggested
    }
    // Fill an empty translation field with DeepL's answer when it arrives.
    LaunchedEffect(word.machineTranslation) {
        val machine = word.machineTranslation
        if (machine != null && draft.translation.isBlank()) draft.translation = machine
    }
    val translation = draft.translation
    val context = LocalContext.current

    Column(
        Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // --- What the half-open drawer shows: the word, its meaning, its level ---
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                word.saved?.displayText ?: word.text,
                style = MaterialTheme.typography.headlineMedium,
                modifier = Modifier.weight(1f, fill = false),
            )
            // Pronunciation and part of speech, from the dictionary's first entry.
            word.dictionary?.entries?.firstOrNull()?.let { entry ->
                Text(
                    listOf(entry.ipa, entry.partOfSpeech).filter { it.isNotBlank() }.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }
            Spacer(Modifier.weight(1f))
            FilledTonalIconButton(onClick = onSpeak) {
                Icon(
                    if (speakingWord) StopIcon else Icons.Default.PlayArrow,
                    contentDescription = if (speakingWord) AppText.get(R.string.stop) else AppText.get(R.string.say_the_word),
                )
            }
        }
        // Where an imported word came from, e.g. "Anki · French vocabulary".
        word.saved?.importedFrom?.let { SourceBadge(it) }

        // The meaning comes first: it is what the drawer is opened for.
        var editing by rememberSaveable(word.text) { mutableStateOf(false) }
        if (!revealed) {
            FilledTonalButton(onClick = { revealed = true }, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.reveal_translation))
            }
        } else if (editing) {
            val focus = remember { FocusRequester() }
            LaunchedEffect(Unit) { focus.requestFocus() }
            OutlinedTextField(
                value = translation,
                onValueChange = {
                    draft.translation = it
                    draft.typed = true
                },
                label = { Text(stringResource(R.string.translation)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { editing = false }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus),
            )
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    translation.ifBlank { if (word.translating) AppText.get(R.string.translating) else AppText.get(R.string.no_translation_yet) },
                    style = MaterialTheme.typography.titleLarge.copy(fontFamily = FontFamily.Default, fontWeight = FontWeight.Normal, fontSize = 19.sp),
                    color = if (translation.isBlank()) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = { editing = true }) {
                    Icon(Icons.Default.Edit, contentDescription = stringResource(R.string.edit_the_translation), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
        if (revealed) when {
            word.translationError != null -> Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    word.translationError,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = onTranslate) { Text(stringResource(R.string.retry)) }
            }
            word.machineTranslation != null && word.machineTranslation != translation && translation.isNotBlank() -> Text(
                stringResource(R.string.deepl, word.machineTranslation),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        // One row of levels; a tap saves straight away, "New" forgets a saved word.
        // The line under it confirms what a tap just did.
        var justSaved by remember(word.text) { mutableStateOf<WordStatus?>(null) }
        // "New" on a form coloured through its word cannot be saved (new is not
        // stored): it explains where the level comes from instead.
        var followsHint by remember(word.text) { mutableStateOf(false) }
        // A form of a saved word ("lisait" of "lire"): the levels change the family,
        // unless "Only this form" is on.
        var onlyThisForm by remember(word.text) { mutableStateOf(false) }
        val familyMode = word.family != null && word.saved == null && !onlyThisForm && draft.lastSaved == null
        SideEffect { draft.inFamily = familyMode }
        val selectLevel: (WordStatus) -> Unit = selectLevel@{ choice ->
            if (familyMode) {
                // "New" would forget the whole family: it explains instead.
                followsHint = choice == WordStatus.New
                // The level shows once the view model has saved it (word.status).
                if (choice != WordStatus.New) onSaveFamily(choice)
                return@selectLevel
            }
            followsHint = choice == WordStatus.New && draft.lastSaved == null && word.follows != null
            draft.status = choice
            if (choice != WordStatus.New || draft.lastSaved != null) {
                justSaved = choice
                onSave(draft.fields)
                draft.saved(draft.fields)
            }
        }
        // Marked known by the vocabulary check, yet looked up: maybe the mark was
        // wrong. One tap sets it back (and the check learns how it held up).
        if (word.saved?.importedFrom == VOCABULARY_CHECK_SOURCE && draft.status == WordStatus.WellKnown && justSaved == null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.marked_known_by_the_check),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = { selectLevel(WordStatus.New) }) { Text(stringResource(R.string.set_back_to_new)) }
            }
        }
        // Not saved, but coloured through its word ("lisait" through "lire"): say so;
        // a level picked below gives it its own.
        val family = word.family?.takeIf { word.saved == null }
        if (family != null) {
            Surface(color = MaterialTheme.colorScheme.secondaryContainer, shape = MaterialTheme.shapes.small) {
                Text(
                    buildAnnotatedString {
                        append(stringResource(R.string.form_of) + " ")
                        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(family.displayText) }
                        family.translation.takeIf { it.isNotBlank() }?.let { append(" · $it") }
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                )
            }
        } else {
            word.follows?.takeIf { word.saved == null && justSaved == null }?.let { lemma ->
                Text(
                    stringResource(R.string.level_through, word.status.longLabel(), lemma),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (familyMode && family != null) {
            Text(
                stringResource(R.string.level_of_family, family.displayText),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        LevelBar(
            // A level taken from its word shows as that level; tapping one saves it as the form's own.
            selected = if (familyMode) word.status
            else draft.status.takeIf { draft.lastSaved != null }
                ?: word.status.takeIf { word.follows != null && justSaved == null },
            onSelect = selectLevel,
        )
        if (family != null && draft.lastSaved == null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.only_this_form), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                Switch(checked = onlyThisForm, onCheckedChange = { onlyThisForm = it })
            }
        }
        word.follows?.takeIf { followsHint }?.let { lemma ->
            Text(
                stringResource(R.string.follows_hint, lemma),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        justSaved?.let { saved ->
            Text(
                if (saved == WordStatus.New) AppText.get(R.string.forgotten) else AppText.get(R.string.saved_as, saved.longLabel().lowercase()),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        // Shown until dismissed, or until a phrase is selected by dragging.
        if (showPhraseHint) {
            Surface(
                color = MaterialTheme.colorScheme.secondaryContainer,
                shape = MaterialTheme.shapes.medium,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
                    Text(
                        stringResource(R.string.tip_to_save_a_phrase),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSecondaryContainer,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = onPhraseHintSeen) { Text(stringResource(R.string.got_it)) }
                }
            }
        }
        // Dictionary phrases around the word, as quiet rows: visible, but not louder than the word.
        word.phraseSuggestions.forEach { choice -> PhraseRow(choice, showGloss = revealed, onClick = { onChoosePhrase(choice) }) }
        OfflineDictionary(word, dictionaryDownload, onDownloadDictionary, revealed)
        // Offered only with a key saved for "Explain".
        if (explainAvailable || word.explanation != null) {
            ExplainBlock(
                state = word.explanation,
                onExplain = onExplain,
                onSaveToNotes = familyNotesTarget(word, familyMode).let { target ->
                    // In Words the cards are edited one by one: the notes go to the first.
                    val listed = word.cards.firstOrNull().takeIf { editCards }
                    when {
                        listed != null -> { text: String ->
                            onUpdateCard(listed, listed.meaning, if (listed.notes.isBlank()) text else listed.notes.trimEnd() + "\n\n" + text)
                        }
                        // A form in its family: the notes go to the family's card for this
                        // sentence, else its first card; with no card there is nowhere to put them.
                        familyMode && target == null -> null
                        target != null -> { text: String ->
                            onSaveCardNotes(target, if (target.notes.isBlank()) text else target.notes.trimEnd() + "\n\n" + text)
                        }
                        else -> { text: String ->
                            draft.notes = if (draft.notes.isBlank()) text else draft.notes.trimEnd() + "\n\n" + text
                            draft.typed = true
                        }
                    }
                },
            )
        }

        // --- Pull the drawer up for more context ---
        // A word saved without a sentence (an import) has none to show.
        val dark = LocalDarkTheme.current
        // A form of a saved word shows in its family's level, as in the reader.
        val mark = (draft.status.takeIf { draft.lastSaved != null } ?: word.status.takeIf { familyMode } ?: WordStatus.New).highlight(dark)
            ?: MaterialTheme.colorScheme.surfaceContainerHighest
        // In Words the cards below are the sentences, so the sentence is not shown on its own.
        val sentenceText = word.sentence.takeIf { it.isNotBlank() && !editCards }?.let { sentenceWithWord(it, word.marks, mark) }
        // A saved word met in a sentence: the sentence is its card (or the card it could have).
        val asCard = !editCards && (word.saved != null || familyMode) && sentenceText != null
        if (sentenceText != null) {
            Text(stringResource(R.string.in_this_sentence), style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(top = 4.dp))
        }
        if (asCard && sentenceText != null) {
            SentenceCard(
                word = word,
                sentence = sentenceText,
                notes = draft.notes,
                onNotes = {
                    draft.notes = it
                    draft.typed = true
                },
                // A family's card shown on a form: its notes are the card's, saved at once.
                onCardNotes = if (familyMode) onSaveCardNotes else null,
                meanings = meaningChoices(word, translation),
                onAddCard = onAddCard,
                onSaveCard = onSaveCard,
            )
        } else if (sentenceText != null) {
            Surface(color = MaterialTheme.colorScheme.surface, shape = MaterialTheme.shapes.medium) {
                Text(
                    sentenceText,
                    style = MaterialTheme.typography.bodyLarge.copy(fontFamily = Literata, lineHeight = 24.sp),
                    modifier = Modifier.fillMaxWidth().padding(12.dp),
                )
            }
        }
        if (editCards) {
            CardsEditor(word.cards, word.text, mark, cardLayout, onUpdate = onUpdateCard, onDelete = onDeleteCard)
        }
        Column {
            // Notes belong to a card: inside the card above for a saved word, here while the
            // word is new (its first save makes the card with them).
            if (!editCards && !asCard) {
                EditableRow(AppText.get(R.string.notes), draft.notes, placeholder = AppText.get(R.string.add_a_note), singleLine = false) {
                    draft.notes = it
                    draft.typed = true
                }
            }
            // The family names the dictionary form, so a form of it has nothing to set here.
            if (!familyMode) {
                EditableRow(AppText.get(R.string.dictionary_form), draft.lemma, placeholder = AppText.get(R.string.add_one)) {
                    draft.lemma = it
                    draft.typed = true
                }
                // The dictionary's candidates, likeliest first ("suis": être, suivre): one tap
                // picks one. Phrases and the word itself are left out.
                // Compared as the dictionary keys words: any case, either apostrophe.
                fun keyOf(text: String) = text.trim().lowercase().replace('’', '\'')
                val own = keyOf(word.saved?.termKey ?: word.text)
                val candidates = word.dictionary?.forms.orEmpty().map { it.lemma }
                    .filter { it.isNotBlank() && ' ' !in it && keyOf(it) != own }
                    .distinctBy(::keyOf)
                    .take(4)
                val chosen = keyOf(draft.lemma)
                if (candidates.isNotEmpty() && (candidates.size > 1 || keyOf(candidates.first()) != chosen)) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(bottom = 6.dp)) {
                        candidates.forEach { candidate ->
                            FilterChip(
                                selected = keyOf(candidate) == chosen,
                                onClick = {
                                    draft.lemma = candidate
                                    draft.typed = true
                                },
                                label = { Text(candidate) },
                            )
                        }
                    }
                }
            }
        }
        // Shown only when an app can open the link (a phone without a browser has none).
        val preview = LocalInspectionMode.current
        val webLookup = word.dictionaryUrl?.let { url -> Intent(Intent.ACTION_VIEW, Uri.parse(url)) }
            ?.takeIf { intent -> preview || remember(intent.data) { intent.resolveActivity(context.packageManager) != null } }
        webLookup?.let { intent ->
            OutlinedButton(
                onClick = {
                    // The browser could have been removed since the drawer opened.
                    runCatching { context.startActivity(intent) }
                },
                modifier = Modifier.fillMaxWidth().padding(bottom = 24.dp),
            ) { Text(stringResource(R.string.look_up_in_the_web)) }
        }
    }
}

/** Where a card stands with AnkiDroid, as one short line. */
@Composable
private fun AnkiState(state: CardAnkiState, modifier: Modifier = Modifier) {
    val (text, colour) = when (state) {
        CardAnkiState.SENT -> stringResource(R.string.card_in_anki) to MaterialTheme.colorScheme.primary
        CardAnkiState.WAITING -> stringResource(R.string.card_waiting_for_anki) to MaterialTheme.colorScheme.onSurfaceVariant
        CardAnkiState.NOT_SENT -> stringResource(R.string.card_not_sent) to MaterialTheme.colorScheme.onSurfaceVariant
    }
    Text(text, style = MaterialTheme.typography.labelMedium, color = colour, modifier = modifier)
}

/** In family mode, the family card the notes go to (the core picked it for this sentence); null otherwise. */
private fun familyNotesTarget(word: SelectedWord, familyMode: Boolean): SavedCard? =
    word.cards.firstOrNull { it.notesHere }.takeIf { familyMode }

/** A meaning to offer for a new card, and where it came from (shown small before it). */
private data class MeaningChoice(val text: String, val source: String?)

/** The meanings to offer for this sentence's card, as the core orders them; DeepL's and the dictionary's are labelled. */
private fun meaningChoices(word: SelectedWord, translation: String): List<MeaningChoice> =
    coreMeaningChoices(word.machineTranslation, word.dictionary?.forms.orEmpty(), word.cards.map { it.meaning }, translation)
        .map { choice ->
            MeaningChoice(
                choice.text,
                when (val origin = choice.origin) {
                    is MeaningOrigin.Machine -> AppText.get(R.string.source_deepl)
                    is MeaningOrigin.DictionaryForm -> origin.lemma
                    is MeaningOrigin.Saved -> null
                },
            )
        }

/**
 * The sentence as the word's card. With a card for it: a solid card with its
 * meaning (pencil), notes and Anki state. Without: a dashed card with the
 * meanings to choose from and "Make a card". The word's cards from other
 * sentences are listed underneath, small.
 */
@Composable
private fun SentenceCard(
    word: SelectedWord,
    sentence: AnnotatedString,
    notes: String,
    onNotes: (String) -> Unit,
    onCardNotes: ((SavedCard, String) -> Unit)?,
    meanings: List<MeaningChoice>,
    onAddCard: (String) -> Unit,
    onSaveCard: (SavedCard, String) -> Unit,
) {
    val here = word.sentence.trim()
    val card = word.cards.firstOrNull { here.isNotEmpty() && it.sentence.trim() == here }
    val outline = MaterialTheme.colorScheme.outlineVariant
    val shape = MaterialTheme.shapes.large
    val sentenceText: @Composable () -> Unit = {
        Surface(color = MaterialTheme.colorScheme.surface, modifier = Modifier.fillMaxWidth()) {
            Text(
                sentence,
                style = MaterialTheme.typography.bodyLarge.copy(fontFamily = Literata, lineHeight = 24.sp),
                modifier = Modifier.padding(12.dp),
            )
        }
    }
    if (card != null) {
        Surface(
            color = MaterialTheme.colorScheme.surfaceContainerLow,
            shape = shape,
            border = BorderStroke(1.dp, outline),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column {
                sentenceText()
                Column(Modifier.padding(horizontal = 12.dp, vertical = 6.dp)) {
                    MeaningRow(stringResource(R.string.card_meaning), card.meaning) { onSaveCard(card, it) }
                    if (onCardNotes != null) {
                        MeaningRow(AppText.get(R.string.notes), card.notes, allowBlank = true) { onCardNotes(card, it) }
                    } else {
                        EditableRow(AppText.get(R.string.notes), notes, placeholder = AppText.get(R.string.add_a_note), singleLine = false, onChange = onNotes)
                    }
                }
                HorizontalDivider(color = outline)
                AnkiState(card.anki, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
            }
        }
    } else {
        // Dashed: a card this sentence could have.
        Column(
            Modifier
                .fillMaxWidth()
                .drawBehind {
                    val stroke = Stroke(width = 1.5.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 8f)))
                    drawRoundRect(color = outline, style = stroke, cornerRadius = CornerRadius(16.dp.toPx()))
                }
                .padding(1.dp),
        ) {
            Surface(color = MaterialTheme.colorScheme.surface, shape = shape, modifier = Modifier.fillMaxWidth()) {
                Text(
                    sentence,
                    style = MaterialTheme.typography.bodyLarge.copy(fontFamily = Literata, lineHeight = 24.sp),
                    modifier = Modifier.padding(12.dp),
                )
            }
            Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    stringResource(R.string.here_it_means),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                var chosen by remember(meanings.firstOrNull()?.text) { mutableStateOf(meanings.firstOrNull()?.text.orEmpty()) }
                var typing by remember { mutableStateOf(false) }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    meanings.forEach { choice ->
                        FilterChip(
                            selected = !typing && choice.text == chosen,
                            onClick = {
                                chosen = choice.text
                                typing = false
                            },
                            label = {
                                Text(buildAnnotatedString {
                                    choice.source?.let {
                                        withStyle(SpanStyle(color = MaterialTheme.colorScheme.primary, fontSize = 11.sp)) { append("$it ") }
                                    }
                                    append(choice.text)
                                })
                            },
                        )
                    }
                    FilterChip(selected = typing, onClick = { typing = true }, label = { Text(stringResource(R.string.other_meaning)) })
                }
                if (typing) {
                    MeaningRow(stringResource(R.string.card_meaning), "", startEditing = true) { chosen = it; typing = false }
                }
                FilledTonalButton(
                    onClick = { onAddCard(chosen.trim()) },
                    enabled = chosen.isNotBlank() && !typing,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        if (chosen.isBlank()) stringResource(R.string.add_card_for_this_sentence)
                        else stringResource(R.string.make_card_with, chosen.trim()),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
    // The word's cards from other sentences, small, so this sentence stays the focus.
    val others = word.cards.filter { it.id != card?.id }
    if (others.isNotEmpty()) {
        Column {
            Text(
                stringResource(R.string.other_cards_of_this_word),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            others.forEach { other ->
                HorizontalDivider(color = outline)
                Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        other.sentence.ifBlank { "—" },
                        style = MaterialTheme.typography.bodyMedium.copy(fontFamily = Literata),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Column(horizontalAlignment = Alignment.End) {
                        Text(other.meaning, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        AnkiState(other.anki)
                    }
                }
            }
        }
    }
}

/**
 * Every card of a word, for the Words editor, as tiles (Regular) or rows
 * (Dense). A tile or row opens in place to change its meaning and notes or
 * delete it; deleting asks first.
 */
@Composable
private fun CardsEditor(
    cards: List<SavedCard>,
    word: String,
    mark: Color,
    layout: CardLayout,
    onUpdate: (SavedCard, meaning: String, notes: String) -> Unit,
    onDelete: (SavedCard) -> Unit,
) {
    Text(stringResource(R.string.cards_for_this_word, cards.size), style = MaterialTheme.typography.labelLarge)
    if (cards.isEmpty()) {
        Text(stringResource(R.string.no_cards_yet), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        return
    }
    var open by remember { mutableStateOf<Long?>(null) }
    var deleting by remember { mutableStateOf<SavedCard?>(null) }
    val toggle = { card: SavedCard -> open = if (open == card.id) null else card.id }
    when (layout) {
        CardLayout.Regular -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            cards.forEach { card ->
                CardTile(card, word, mark, isOpen = open == card.id, onToggle = { toggle(card) }, onUpdate = onUpdate, onDelete = { deleting = card })
            }
        }
        CardLayout.Dense -> Surface(
            color = MaterialTheme.colorScheme.surfaceContainerLow,
            shape = MaterialTheme.shapes.large,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column {
                cards.forEachIndexed { index, card ->
                    if (index > 0) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    CardRow(card, word, mark, isOpen = open == card.id, onToggle = { toggle(card) }, onUpdate = onUpdate, onDelete = { deleting = card })
                }
            }
        }
    }
    deleting?.let { card ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.delete_card_title)) },
            text = { Text(stringResource(R.string.delete_card_message)) },
            confirmButton = {
                TextButton(onClick = {
                    deleting = null
                    onDelete(card)
                }) { Text(stringResource(R.string.delete_card)) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** Regular: a tile with the sentence, the meaning and one small line (chapter, AnkiDroid). */
@Composable
private fun CardTile(
    card: SavedCard,
    word: String,
    mark: Color,
    isOpen: Boolean,
    onToggle: () -> Unit,
    onUpdate: (SavedCard, String, String) -> Unit,
    onDelete: () -> Unit,
) {
    Surface(
        onClick = onToggle,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = MaterialTheme.shapes.large,
        border = BorderStroke(if (isOpen) 2.dp else 1.dp, if (isOpen) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) {
            if (card.sentence.isNotBlank()) {
                Text(sentenceWithWord(card.sentence, card.marks, mark), style = MaterialTheme.typography.bodyLarge.copy(fontFamily = Literata, lineHeight = 22.sp))
            }
            if (isOpen) {
                CardEditFields(card, onUpdate, onDelete)
            } else {
                Text(card.meaning.ifBlank { "—" }, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 4.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    card.sourceChapter.takeIf { it.isNotBlank() }?.let {
                        Text("$it ·", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    }
                    AnkiState(card.anki)
                }
            }
        }
    }
}

/** Dense: one row with the meaning, the sentence and a mark for AnkiDroid; tapping opens it. */
@Composable
private fun CardRow(
    card: SavedCard,
    word: String,
    mark: Color,
    isOpen: Boolean,
    onToggle: () -> Unit,
    onUpdate: (SavedCard, String, String) -> Unit,
    onDelete: () -> Unit,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onToggle)
            .padding(horizontal = 12.dp, vertical = 9.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(card.meaning.ifBlank { "—" }, style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium), modifier = Modifier.width(92.dp))
            Text(
                if (card.sentence.isBlank()) AnnotatedString("—") else sentenceWithWord(card.sentence, card.marks, mark),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = Literata),
                maxLines = if (isOpen) Int.MAX_VALUE else 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            val (symbol, colour) = when (card.anki) {
                CardAnkiState.SENT -> "✓" to MaterialTheme.colorScheme.primary
                CardAnkiState.WAITING -> "…" to MaterialTheme.colorScheme.onSurfaceVariant
                CardAnkiState.NOT_SENT -> "–" to MaterialTheme.colorScheme.onSurfaceVariant
            }
            Text(symbol, color = colour, style = MaterialTheme.typography.bodyMedium)
        }
        if (isOpen) CardEditFields(card, onUpdate, onDelete)
    }
}

/** An open card's fields: meaning and notes with pencils, where it came from, its AnkiDroid state, and delete. */
@Composable
private fun CardEditFields(card: SavedCard, onUpdate: (SavedCard, String, String) -> Unit, onDelete: () -> Unit) {
    Column(Modifier.padding(top = 6.dp)) {
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        MeaningRow(stringResource(R.string.card_meaning), card.meaning) { onUpdate(card, it, card.notes) }
        MeaningRow(AppText.get(R.string.notes), card.notes, allowBlank = true) { onUpdate(card, card.meaning, it) }
        val source = listOf(card.sourceBook, card.sourceChapter).filter { it.isNotBlank() }.joinToString(" — ")
        if (source.isNotBlank()) {
            Text(
                stringResource(R.string.card_from) + " " + source,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            AnkiState(card.anki, Modifier.weight(1f))
            TextButton(onClick = onDelete) { Text(stringResource(R.string.delete_card), color = MaterialTheme.colorScheme.error) }
        }
    }
}

/** A card's meaning: shown with a pencil; typing and Done changes it. Blank is ignored unless `allowBlank`. */
@Composable
private fun MeaningRow(label: String, value: String, allowBlank: Boolean = false, startEditing: Boolean = false, onSave: (String) -> Unit) {
    var editing by remember(value) { mutableStateOf(startEditing) }
    var text by remember(value) { mutableStateOf(value) }
    if (editing) {
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            label = { Text(label) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = {
                editing = false
                if ((text.isNotBlank() || allowBlank) && text.trim() != value) onSave(text.trim())
            }),
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
        )
    } else {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(
                    value.ifBlank { "—" },
                    style = MaterialTheme.typography.titleMedium,
                    color = if (value.isBlank()) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                )
            }
            IconButton(onClick = { editing = true }) {
                Icon(Icons.Default.Edit, contentDescription = stringResource(R.string.edit_the_meaning), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** The sentence with the word marked in its level colour where the core found it (as the Anki card bolds it). */
private fun sentenceWithWord(sentence: String, marks: List<TextSpan>, colour: Color): AnnotatedString = buildAnnotatedString {
    append(sentence)
    marks.forEach { mark ->
        val start = mark.start.toInt().coerceIn(0, sentence.length)
        val end = mark.end.toInt().coerceIn(start, sentence.length)
        addStyle(SpanStyle(background = colour), start, end)
    }
}

/** A dictionary phrase around the word: "Part of perle rare · rare gem   Save ›". */
@Composable
private fun PhraseRow(choice: PhraseChoice, showGloss: Boolean, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = MaterialTheme.shapes.small,
        color = MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.35f),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.secondary.copy(alpha = 0.45f)),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(Modifier.padding(horizontal = 12.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                buildAnnotatedString {
                    append(AppText.get(R.string.part_of))
                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(choice.suggestion.text) }
                    if (showGloss && choice.suggestion.gloss.isNotBlank()) append(" · ${choice.suggestion.gloss}")
                },
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 2,
                modifier = Modifier.weight(1f),
            )
            Text(stringResource(R.string.save), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.secondary)
        }
    }
}

/** "Notes   Add a note   ✎": a value that opens for editing in place, like the translation. */
@Composable
private fun EditableRow(label: String, value: String, placeholder: String, singleLine: Boolean = true, onChange: (String) -> Unit) {
    var editing by rememberSaveable(label) { mutableStateOf(false) }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f))
    if (editing) {
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        OutlinedTextField(
            value = value,
            onValueChange = onChange,
            label = { Text(label) },
            singleLine = singleLine,
            minLines = if (singleLine) 1 else 2,
            keyboardOptions = KeyboardOptions(imeAction = if (singleLine) ImeAction.Done else ImeAction.Default),
            keyboardActions = KeyboardActions(onDone = { editing = false }),
            modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp).focusRequester(focus),
        )
    } else {
        Row(
            Modifier.fillMaxWidth().clickable { editing = true }.padding(vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.width(118.dp))
            Text(
                value.ifBlank { placeholder },
                style = MaterialTheme.typography.bodyMedium,
                fontStyle = if (value.isBlank()) FontStyle.Italic else null,
                color = if (value.isBlank()) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Icon(Icons.Default.Edit, contentDescription = stringResource(R.string.edit, label), tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(18.dp))
        }
    }
}

/** The offline dictionary's part of the drawer: forms, meanings, or a download offer. */
@Composable
private fun OfflineDictionary(
    word: SelectedWord,
    download: DownloadState?,
    onDownload: () -> Unit,
    revealed: Boolean,
) {
    val lookup = word.dictionary
    if (lookup == null) {
        if (word.lookingForDictionary) {
            // A slow first fetch of the list: say so, rather than showing nothing.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
                Text(
                    stringResource(R.string.looking_for_an_offline_dictionary),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            return
        }
        val offer = word.dictionaryOffer ?: return
        val context = LocalContext.current
        var confirm by remember { mutableStateOf(false) }
        val start = { if (onMobileData(context)) confirm = true else onDownload() }
        if (confirm) {
            AlertDialog(
                onDismissRequest = { confirm = false },
                title = { Text(stringResource(R.string.download_on_mobile_data)) },
                text = { Text(stringResource(R.string.the_dictionary_is_a_download, megabytes(offer.downloadBytes.toLong()))) },
                confirmButton = {
                    TextButton(onClick = {
                        confirm = false
                        onDownload()
                    }) { Text(stringResource(R.string.download)) }
                },
                dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.not_now)) } },
            )
        }
        when (download) {
            is DownloadState.Running -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                LinearProgressIndicator(
                    progress = { (download.bytes.toFloat() / download.total.coerceAtLeast(1)).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    stringResource(R.string.downloading_the_dictionary_of, megabytes(download.bytes), megabytes(download.total)),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            is DownloadState.Failed -> Column {
                Text(download.message, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                TextButton(onClick = start) { Text(stringResource(R.string.try_the_download_again)) }
            }
            null -> TextButton(onClick = start) {
                Text(stringResource(R.string.get_the_offline_dictionary, megabytes(offer.downloadBytes.toLong())))
            }
        }
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        // "das Haus · die Häuser": the article and plural to learn with a noun.
        lookup.entries.firstNotNullOfOrNull { it.nounLine.ifBlank { null } }?.let { line ->
            Text(line, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold)
        }
        // A compound the dictionary does not know: "Bahnhof + Uhr", with their meanings.
        if (lookup.compound.isNotEmpty()) {
            Text(
                buildAnnotatedString {
                    lookup.compound.forEachIndexed { i, part ->
                        if (i > 0) append(" + ")
                        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(part.word) }
                        if (revealed && part.meaning.isNotBlank()) append(" (${part.meaning})")
                    }
                },
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        lookup.forms.forEach { form ->
            // "→ rigoler (verb) to laugh · present indicative & subjunctive, 1st/3rd sg."
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append("→ ${form.lemma}") }
                    append(" (${form.partOfSpeech})")
                    // A meaning is a translation: it waits for Reveal like the others.
                    form.meaning?.takeIf { revealed }?.let { append(": $it") }
                    val readings = form.readings.ifBlank { form.tags }
                    if (readings.isNotBlank()) {
                        withStyle(SpanStyle(color = MaterialTheme.colorScheme.onSurfaceVariant)) { append(" · $readings") }
                    }
                },
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        // With translations hidden, definitions in the book's language come first, open.
        // The open state lives here, so revealing the translation doesn't fold them away.
        val definitionsOpen = remember(lookup) { mutableStateOf(!revealed) }
        if (!revealed) BookLanguageDefinitions(lookup.definitions, definitionsOpen)
        // The first entry's part of speech and pronunciation are in the drawer's header already.
        lookup.entries.forEachIndexed { i, entry -> DictionaryEntryText(entry, revealed, showHeader = i > 0) }
        if (revealed) BookLanguageDefinitions(lookup.definitions, definitionsOpen)
        if (lookup.entries.isEmpty() && lookup.forms.isEmpty() && lookup.compound.isEmpty() && lookup.definitions.isEmpty()) {
            Text(stringResource(R.string.not_in_the_offline_dictionary), style = MaterialTheme.typography.bodySmall)
        } else if (!revealed && lookup.definitions.isEmpty() && lookup.entries.all { it.synonyms.isEmpty() }) {
            Text(stringResource(R.string.no_synonyms_in_the_dictionary), style = MaterialTheme.typography.bodySmall)
        }
    }
}

/**
 * Definitions in the book's language ("lire (verb): Parcourir des yeux ce qui
 * est écrit."), from the separate definitions download. Open from the start
 * when translations are hidden; otherwise one tap below the English meanings.
 * [open] is kept by the caller, so it survives moving below the meanings.
 */
@Composable
private fun BookLanguageDefinitions(definitions: List<Definition>, open: MutableState<Boolean>) {
    if (definitions.isEmpty()) return
    if (!open.value) {
        TextButton(onClick = { open.value = true }, contentPadding = PaddingValues(0.dp)) {
            Text(stringResource(R.string.show_definitions_in_the_book_language))
        }
        return
    }
    definitions.forEach { definition ->
        var all by remember(definition) { mutableStateOf(false) }
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(definition.word) }
                if (definition.partOfSpeech.isNotBlank()) append(" (${definition.partOfSpeech})")
            },
            style = MaterialTheme.typography.labelLarge,
        )
        val shown = if (all) definition.senses else definition.senses.take(2)
        shown.forEachIndexed { index, sense ->
            Text(stringResource(R.string.text_4, index + 1, sense), style = MaterialTheme.typography.bodyMedium)
        }
        if (!all && definition.senses.size > 2) {
            TextButton(onClick = { all = true }, contentPadding = PaddingValues(0.dp)) {
                Text(stringResource(R.string.more, definition.senses.size - 2))
            }
        }
    }
}

/**
 * "noun · /li/", its synonyms, and up to three numbered meanings (tap "more"
 * for the rest). The meanings are English, so they wait for [revealed].
 */
@Composable
private fun DictionaryEntryText(entry: DictionaryEntry, revealed: Boolean, showHeader: Boolean = true) {
    var all by remember(entry) { mutableStateOf(false) }
    if (showHeader) Text(
        listOf(entry.partOfSpeech, entry.ipa).filter { it.isNotBlank() }.joinToString(" · "),
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    if (entry.synonyms.isNotEmpty()) {
        Text(
            stringResource(R.string.text_3, entry.synonyms.joinToString(", ")),
            style = MaterialTheme.typography.bodyMedium,
            fontStyle = FontStyle.Italic,
        )
    }
    if (!revealed) return
    val shown = if (all) entry.senses else entry.senses.take(3)
    shown.forEachIndexed { index, sense ->
        Text(stringResource(R.string.text_4, index + 1, sense), style = MaterialTheme.typography.bodyMedium)
    }
    if (!all && entry.senses.size > 3) {
        TextButton(onClick = { all = true }, contentPadding = PaddingValues(0.dp)) {
            Text(stringResource(R.string.more, entry.senses.size - 3))
        }
    }
}

