package io.github.chflick.allreads.ui.words

import kotlinx.coroutines.Job
import io.github.chflick.allreads.ui.describe
import io.github.chflick.allreads.ui.reader.ExplainState
import uniffi.allreads_ffi.ExplainKind
import io.github.chflick.allreads.ui.SortChip
import io.github.chflick.allreads.data.WordSort
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.AnimatedVisibility
import io.github.chflick.allreads.ui.AppText
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.res.pluralStringResource
import io.github.chflick.allreads.R
import androidx.compose.material3.TextButton
import androidx.compose.material3.AlertDialog
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.material3.SwipeToDismissBoxState
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.withStyle
import io.github.chflick.allreads.ui.theme.Literata
import io.github.chflick.allreads.ui.theme.LocalDarkTheme
import io.github.chflick.allreads.ui.theme.highlight
import androidx.compose.foundation.layout.Box
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import uniffi.allreads_ffi.ImportSourceCount
import uniffi.allreads_ffi.FormCheck
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import uniffi.allreads_ffi.DictionaryLookup
import io.github.chflick.allreads.ui.reader.SelectedWord
import io.github.chflick.allreads.ui.reader.WordSheet
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.RadioButton
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.chflick.allreads.data.Services
import io.github.chflick.allreads.ui.SourceBadge
import androidx.compose.runtime.mutableIntStateOf
import io.github.chflick.allreads.ui.languageName
import io.github.chflick.allreads.ui.SearchPill
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.height
import androidx.compose.material3.VerticalDivider
import io.github.chflick.allreads.ui.theme.LevelBar
import io.github.chflick.allreads.ui.theme.StatusPill

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.material3.HorizontalDivider
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.layout.Spacer
import androidx.compose.material3.Tab
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.chflick.allreads.ui.theme.label
import io.github.chflick.allreads.ui.theme.wordStatusChoices
import uniffi.allreads_ffi.SavedTerm
import io.github.chflick.allreads.data.CardLayout
import uniffi.allreads_ffi.SavedCard
import uniffi.allreads_ffi.WordStatus

/** The Words tab: every saved word in a language. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WordsScreen(viewModel: WordsViewModel, services: Services? = null) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    var importing by rememberSaveable { mutableStateOf(false) }
    // Each opening gets a fresh import screen.
    var importOpens by rememberSaveable { mutableIntStateOf(0) }
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { viewModel.refresh() }
    LaunchedEffect(state.undo) {
        val undo = state.undo ?: return@LaunchedEffect
        viewModel.undoShown()
        val result = snackbar.showSnackbar(undo.message, actionLabel = AppText.get(R.string.undo), duration = SnackbarDuration.Short)
        if (result == SnackbarResult.ActionPerformed) viewModel.undo(undo)
    }
    LaunchedEffect(state.message) {
        state.message?.let {
            snackbar.showSnackbar(it)
            viewModel.messageShown()
        }
    }

    WordsContent(
        state = state,
        snackbar = snackbar,
        onLanguage = viewModel::chooseLanguage,
        onSearch = viewModel::search,
        onFilter = viewModel::filter,
        onSort = viewModel::sort,
        onAnki = viewModel::showAnki,
        onSource = viewModel::chooseSource,
        onClearFilters = viewModel::clearFilters,
        onEdit = viewModel::edit,
        onRaise = viewModel::raise,
        onForget = viewModel::forget,
        onImport = services?.let {
            {
                importOpens += 1
                importing = true
            }
        },
        onRemoveImported = viewModel::showImportSources,
        onToggleCheckingForms = viewModel::toggleCheckingForms,
        onUseDictionaryForm = viewModel::useDictionaryForm,
    )

    state.importSources?.let { sources ->
        RemoveImportedDialog(sources, onRemove = viewModel::removeImported, onDismiss = viewModel::closeImportSources)
    }

    // The import screen rises over the list and sinks back when done.
    AnimatedVisibility(
        visible = importing && services != null,
        enter = slideInVertically(tween(300)) { it / 8 } + fadeIn(tween(200)),
        exit = slideOutVertically(tween(250)) { it / 8 } + fadeOut(tween(200)),
    ) {
        if (services == null) return@AnimatedVisibility
        val context = LocalContext.current
        val importer = viewModel(key = "anki-import-$importOpens") {
            AnkiImportViewModel(
                services.repository,
                services.anki,
                state.language,
                context.cacheDir,
                formsFollow = services.settings.settings.value.formsFollowWord,
            )
        }
        AnkiImportScreen(importer, onClose = {
            importing = false
            // The new words in the list now.
            viewModel.refresh()
        })
    }

    state.editing?.let { term ->
        // The same drawer as in the reader: dictionary, dictionary-form choice,
        // the sentence it was saved from, read aloud.
        var lookup by remember(term.id) { mutableStateOf<DictionaryLookup?>(null) }
        LaunchedEffect(term.id) {
            lookup = services?.let { runCatching { it.repository.lookupWord(term.languageCode, term.termKey) }.getOrNull() }
        }
        // The word's cards: the drawer shows the first card's sentence and notes.
        var cards by remember(term.id) { mutableStateOf<List<SavedCard>>(emptyList()) }
        LaunchedEffect(term.id) {
            cards = services?.let { runCatching { it.repository.cardsForTerm(term.id) }.getOrNull() }.orEmpty()
        }
        val sentence = cards.firstOrNull()?.sentence.orEmpty()
        val scope = rememberCoroutineScope()
        // "Explain" with the sentence the word was saved from.
        var explanation by remember(term.id) { mutableStateOf<ExplainState?>(null) }
        var explainJob by remember(term.id) { mutableStateOf<Job?>(null) }
        val explainAvailable = services?.explainer?.available?.collectAsStateWithLifecycle()?.value ?: false
        WordSheet(
            word = SelectedWord(
                text = term.displayText,
                sentence = sentence,
                rowKey = "",
                cards = cards,
                status = term.status,
                saved = term,
                dictionary = lookup,
                isPhrase = term.termKey.contains(' '),
                explanation = explanation,
            ),
            explainAvailable = explainAvailable,
            editCards = true,
            cardLayout = services?.settings?.settings?.collectAsStateWithLifecycle()?.value?.cardLayout ?: CardLayout.Regular,
            onUpdateCard = { card, meaning, notes ->
                val services = services ?: return@WordSheet
                scope.launch {
                    runCatching {
                        services.repository.updateCard(card.id, with(services.repository) { card.asInput(meaning = meaning, notes = notes) })
                    }
                    cards = runCatching { services.repository.cardsForTerm(term.id) }.getOrDefault(cards)
                    viewModel.refresh()
                    services.syncAnki { cards = runCatching { services.repository.cardsForTerm(term.id) }.getOrDefault(cards) }
                }
            },
            onDeleteCard = { card ->
                val services = services ?: return@WordSheet
                scope.launch {
                    runCatching { services.repository.deleteCard(card.id) }
                    cards = runCatching { services.repository.cardsForTerm(term.id) }.getOrDefault(cards)
                    viewModel.refresh()
                    services.syncAnki { cards = runCatching { services.repository.cardsForTerm(term.id) }.getOrDefault(cards) }
                }
            },
            onExplain = { fresh ->
                val services = services ?: return@WordSheet
                explanation = ExplainState.Loading
                explainJob?.cancel()
                explainJob = scope.launch {
                    val kind = if (term.termKey.contains(' ')) ExplainKind.PHRASE else ExplainKind.WORD
                    explanation = services.explainer
                        .explain(kind, term.displayText, sentence, sentence, term.languageCode, fresh) { partial ->
                            explanation = ExplainState.Streaming(partial)
                        }
                        .fold({ ExplainState.Shown(it) }, { ExplainState.Failed(describe(it)) })
                }
            },
            onTranslate = {},
            speakingWord = false,
            onSpeak = {
                val services = services ?: return@WordSheet
                scope.launch {
                    val language = runCatching { services.repository.languageInfo(term.languageCode) }.getOrNull()
                    val settings = services.settings.settings.value
                    services.speech.speak(
                        text = term.displayText,
                        localeTag = language?.ttsLocale?.ifBlank { null } ?: term.languageCode,
                        voiceName = settings.voices[term.languageCode],
                        rate = settings.speechRate,
                        id = "words-${term.id}",
                        context = cards.firstOrNull()?.sentence.orEmpty(),
                    )
                }
            },
            onDownloadDictionary = {},
            dictionaryDownload = null,
            onChoosePhrase = {},
            onSave = { fields, close -> viewModel.saveFields(term, fields, close) },
            onDismiss = { viewModel.edit(null) },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TermRow(
    term: SavedTerm,
    forms: Int,
    onClick: () -> Unit,
    check: FormCheck? = null,
    onUseDictionaryForm: (FormCheck) -> Unit = {},
) {
    val dark = LocalDarkTheme.current
    val edge = term.status.highlight(dark) ?: MaterialTheme.colorScheme.outlineVariant
    // The same padding on every row, and a level bar as tall as the row's text.
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .height(IntrinsicSize.Min)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // The level's colour down the left edge: scanning the list shows its shape.
        Box(Modifier.width(4.dp).fillMaxHeight().background(edge, MaterialTheme.shapes.extraSmall))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            // The word and its level on one line, so the pill sits by the word on every row.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    term.displayText,
                    style = MaterialTheme.typography.titleMedium.copy(fontFamily = Literata, fontWeight = FontWeight.Normal),
                    modifier = Modifier.weight(1f),
                )
                StatusPill(term.status, short = true)
            }
            // "believe · croire": a form says which word it belongs to.
            val lemma = term.lemma?.takeIf { it.isNotBlank() && it != term.termKey }
            // The word's own meaning, then the meanings of its cards: "bed; reads".
            val meanings = (listOf(term.translation) + term.cardMeanings).filter { it.isNotBlank() }.distinct()
            val cardsLabel = if (term.cardCount > 1u) stringResource(R.string.cards_count, term.cardCount.toInt()) else null
            if (meanings.isNotEmpty() || lemma != null || cardsLabel != null) {
                Text(
                    buildAnnotatedString {
                        append(meanings.joinToString("; "))
                        if (lemma != null) {
                            if (meanings.isNotEmpty()) append(" · ")
                            withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(lemma) }
                        }
                        if (cardsLabel != null) {
                            if (meanings.isNotEmpty() || lemma != null) append(" · ")
                            append(cardsLabel)
                        }
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            // "Check forms": what the dictionary says instead, with one tap to take it.
            check?.let { found ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        found.suggested?.let { stringResource(R.string.dictionary_says, it) }
                            ?: stringResource(R.string.dictionary_says_its_own_word),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = { onUseDictionaryForm(found) }) {
                        Text(if (found.suggested != null) stringResource(R.string.use_it) else stringResource(R.string.clear_it))
                    }
                }
            }
            // Badges and notes share one line, so they add one line at most.
            val waiting = term.waitingForAnki
            if (term.importedFrom.isNotBlank() || forms > 0 || waiting) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    SourceBadge(term.importedFrom)
                    if (waiting) SourceBadge(AppText.get(R.string.not_in_ankidroid_yet))
                    // The forms the vocabulary check marked with this word, listed under it.
                    if (forms > 0) {
                        Text(
                            pluralStringResource(R.plurals.and_forms, forms, forms),
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}

/**
 * A word row that swipes: to the left raises its level, to the right forgets
 * it. Both leave the row in place; the list updates, and Undo is offered.
 */
@Composable
private fun SwipeableTermRow(
    term: SavedTerm,
    forms: Int,
    onClick: () -> Unit,
    onRaise: () -> Unit,
    onForget: () -> Unit,
    check: FormCheck? = null,
    onUseDictionaryForm: (FormCheck) -> Unit = {},
) {
    val canRaise = term.status is WordStatus.Learning
    // The row's width, so a quick flick that has not travelled far is ignored:
    // Material acts on a fast fling whatever its distance.
    var width by remember { mutableFloatStateOf(0f) }
    var stateRef: SwipeToDismissBoxState? = null
    val state = rememberSwipeToDismissBoxState(
        confirmValueChange = { value ->
            val travelled = runCatching { kotlin.math.abs(stateRef?.requireOffset() ?: 0f) }.getOrDefault(0f)
            // Forgetting needs 60 % of the row, a level up 40 %, flick or not.
            val needed = width * if (value == SwipeToDismissBoxValue.StartToEnd) 0.6f else 0.4f
            if (value != SwipeToDismissBoxValue.Settled && width > 0f && travelled < needed) return@rememberSwipeToDismissBoxState false
            when (value) {
                SwipeToDismissBoxValue.EndToStart -> if (canRaise) onRaise()
                SwipeToDismissBoxValue.StartToEnd -> onForget()
                SwipeToDismissBoxValue.Settled -> Unit
            }
            // Snap back: the action happened, the row stays until the list updates.
            false
        },
        // Past this point letting go acts (the tick below).
        positionalThreshold = { full -> full * 0.5f },
    )
    stateRef = state
    // A tick when the swipe passes the point where letting go acts.
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(state.targetValue) {
        if (state.targetValue != SwipeToDismissBoxValue.Settled) haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
    }
    SwipeToDismissBox(
        state = state,
        modifier = Modifier.onSizeChanged { width = it.width.toFloat() },
        enableDismissFromEndToStart = canRaise,
        backgroundContent = {
            val forgetting = state.dismissDirection == SwipeToDismissBoxValue.StartToEnd
            val raising = state.dismissDirection == SwipeToDismissBoxValue.EndToStart
            Box(
                Modifier.fillMaxSize().background(
                    when {
                        forgetting -> MaterialTheme.colorScheme.error
                        raising -> Color(0xFF4F8A3B)
                        else -> Color.Transparent
                    },
                ).padding(horizontal = 24.dp),
                contentAlignment = if (forgetting) Alignment.CenterStart else Alignment.CenterEnd,
            ) {
                if (forgetting) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(Icons.Default.Delete, contentDescription = null, tint = MaterialTheme.colorScheme.onError)
                        Text(stringResource(R.string.forget), color = MaterialTheme.colorScheme.onError, style = MaterialTheme.typography.labelLarge)
                    }
                } else if (raising) {
                    Text(
                        if ((term.status as? WordStatus.Learning)?.level == 5.toUByte()) AppText.get(R.string.known) else AppText.get(R.string.level_up),
                        color = Color.White,
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }
        },
    ) {
        Surface(color = MaterialTheme.colorScheme.surface) { TermRow(term, forms, onClick, check, onUseDictionaryForm) }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)

/** The ⋮ menu next to the search: import, and taking an import back. */
@Composable
private fun WordsMenu(onImport: () -> Unit, onRemoveImported: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.padding(end = 8.dp)) {
        IconButton(onClick = { open = true }) { Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.more_2)) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.import_from_anki)) }, onClick = {
                open = false
                onImport()
            })
            DropdownMenuItem(text = { Text(stringResource(R.string.remove_imported_words)) }, onClick = {
                open = false
                onRemoveImported()
            })
        }
    }
}

/** "Remove imported words…": pick an import source, see how many words it has, remove them. */
@Composable
private fun RemoveImportedDialog(sources: List<ImportSourceCount>, onRemove: (String) -> Unit, onDismiss: () -> Unit) {
    var chosen by remember(sources) { mutableStateOf(sources.firstOrNull()?.source) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.remove_imported_words)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (sources.isEmpty()) {
                    Text(stringResource(R.string.no_imported_words))
                } else {
                    Text(
                        stringResource(R.string.remove_imported_words_text),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                sources.forEach { source ->
                    Row(
                        Modifier.fillMaxWidth().selectable(selected = chosen == source.source, onClick = { chosen = source.source }),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = chosen == source.source, onClick = null)
                        Text(
                            pluralStringResource(R.plurals.source_words, source.words.toInt(), source.source, source.words.toInt()),
                            modifier = Modifier.padding(start = 8.dp, top = 8.dp, bottom = 8.dp),
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = chosen != null, onClick = { chosen?.let(onRemove) }) { Text(stringResource(R.string.remove)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
}

/** The word list without its view model, so it can be shown in previews and screenshots. */
@Composable
fun WordsContent(
    state: WordsState,
    snackbar: SnackbarHostState,
    onLanguage: (String) -> Unit,
    onSearch: (String) -> Unit,
    onFilter: (WordFilter) -> Unit,
    onEdit: (SavedTerm) -> Unit,
    onSort: (WordSort) -> Unit = {},
    onAnki: (AnkiFilter) -> Unit = {},
    onSource: (WordSource) -> Unit = {},
    onClearFilters: () -> Unit = {},
    onImport: (() -> Unit)? = null,
    onRemoveImported: () -> Unit = {},
    onToggleCheckingForms: () -> Unit = {},
    onUseDictionaryForm: (FormCheck) -> Unit = {},
    onRaise: (SavedTerm) -> Unit = {},
    onForget: (SavedTerm) -> Unit = {},
) {
    // A swipe to the right only asks; forgetting happens after "Forget", so a
    // stray swipe while scrolling loses nothing.
    var toForget by remember { mutableStateOf<SavedTerm?>(null) }
    var filtersOpen by remember { mutableStateOf(false) }
    if (filtersOpen) {
        FiltersSheet(
            state = state,
            onLanguage = onLanguage,
            onSource = onSource,
            onAnki = onAnki,
            onClear = onClearFilters,
            onDismiss = { filtersOpen = false },
        )
    }
    toForget?.let { term ->
        AlertDialog(
            onDismissRequest = { toForget = null },
            title = { Text(stringResource(R.string.forget_2, term.displayText)) },
            text = {
                Text(
                    AppText.get(R.string.it_is_removed_from_your),
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    toForget = null
                    onForget(term)
                }) { Text(stringResource(R.string.forget)) }
            },
            dismissButton = { TextButton(onClick = { toForget = null }) { Text(stringResource(R.string.cancel)) } },
        )
    }
    Scaffold(
        // A slim header like the library's: the search, then one row of chips
        // whose labels carry the counts.
        topBar = {
            Column(Modifier.statusBarsPadding().padding(top = 8.dp, bottom = 8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SearchPill(state.query, AppText.get(R.string.search_words_or_translations), onQuery = onSearch, modifier = Modifier.weight(1f))
                    onImport?.let { WordsMenu(it, onRemoveImported) }
                }
                // Status as tabs: the filter people switch most.
                PrimaryScrollableTabRow(
                    selectedTabIndex = WordFilter.entries.indexOf(state.filter),
                    edgePadding = 8.dp,
                    containerColor = Color.Transparent,
                    modifier = Modifier.padding(top = 4.dp),
                ) {
                    WordFilter.entries.forEach { filter ->
                        Tab(
                            selected = filter == state.filter,
                            onClick = { onFilter(filter) },
                            text = { Text(stringResource(R.string.text_6, filter.label, state.count(filter))) },
                        )
                    }
                }
                Row(
                    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(top = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    SortChip(
                        state.sort,
                        WordSort.entries,
                        label = { it.label },
                        description = AppText.get(R.string.sort_words_now_by, state.sort.label.lowercase()),
                        onSort = onSort,
                    )
                    // Everything else in one sheet, so every chip here does one thing.
                    val set = state.sheetFilters
                    FilterChip(
                        selected = set > 0,
                        onClick = { filtersOpen = true },
                        label = { Text(if (set > 0) stringResource(R.string.filters_count, set) else stringResource(R.string.filters)) },
                    )
                    if (state.languages.size > 1) {
                        FilterChip(
                            selected = false,
                            onClick = { filtersOpen = true },
                            label = { Text(state.language?.let { languageName(it) }.orEmpty()) },
                        )
                    }
                }
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        val visible = state.visible
        // The chart sits on top of the full list, not of search results.
        // The status tabs are not a narrowing: each tab keeps the chart.
        val showProgress = state.query.isBlank() && !state.waitingOnly && !state.inAnkiOnly && state.source == WordSource.All &&
            !state.checkingForms && state.progress.days.isNotEmpty()
        if (visible.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                Text(
                    if (state.terms.isEmpty()) AppText.get(R.string.no_saved_words_yet_tap)
                    else AppText.get(R.string.no_words_match),
                    modifier = Modifier.padding(24.dp),
                )
            }
        } else {
            LazyColumn(Modifier.fillMaxSize().padding(padding)) {
                // Checking dictionary forms is a task, not a filter: a note above the list.
                if (state.formChecks.isNotEmpty() || state.checkingForms) {
                    item(key = "check-forms") {
                        CheckFormsNote(state.formChecks.size, state.checkingForms, onToggleCheckingForms)
                    }
                }
                if (showProgress) {
                    item(key = "progress") {
                        ProgressStrip(state.progress, Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
                    }
                }
                itemsIndexed(visible, key = { _, term -> term.id }) { index, term ->
                    // Thin lines between words, starting at the text, as in the library.
                    if (index > 0) {
                        HorizontalDivider(
                            Modifier.padding(start = 32.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
                        )
                    }
                    SwipeableTermRow(
                        term,
                        state.formCounts[term.termKey] ?: 0,
                        check = state.formChecks[term.termKey]?.takeIf { state.checkingForms },
                        onUseDictionaryForm = onUseDictionaryForm,
                        onClick = { onEdit(term) },
                        onRaise = { onRaise(term) },
                        onForget = { toForget = term },
                    )
                }
            }
        }
    }
}

/** The note about words whose dictionary form may be wrong, which opens and closes "Check forms". */
@Composable
private fun CheckFormsNote(count: Int, checking: Boolean, onToggle: () -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.secondaryContainer,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 12.dp)) {
            Text(
                if (checking) stringResource(R.string.checking_forms_note)
                else pluralStringResource(R.plurals.check_forms_note, count, count),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSecondaryContainer,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = onToggle) { Text(stringResource(if (checking) R.string.done else R.string.check)) }
        }
    }
}

/**
 * The Filters sheet: where words come from, AnkiDroid, and the language, each
 * a group of chips where one is chosen. Every change shows at once.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
private fun FiltersSheet(
    state: WordsState,
    onLanguage: (String) -> Unit,
    onSource: (WordSource) -> Unit,
    onAnki: (AnkiFilter) -> Unit,
    onClear: () -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.padding(horizontal = 20.dp).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            @Composable
            fun group(title: String, chips: @Composable () -> Unit) {
                Text(title, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { chips() }
            }
            if (state.languages.size > 1) {
                group(stringResource(R.string.filter_language)) {
                    state.languages.forEach { code ->
                        FilterChip(selected = code == state.language, onClick = { onLanguage(code) }, label = { Text(languageName(code)) })
                    }
                }
            }
            group(stringResource(R.string.filter_source)) {
                FilterChip(selected = state.source == WordSource.All, onClick = { onSource(WordSource.All) }, label = { Text(stringResource(R.string.all)) })
                FilterChip(selected = state.source == WordSource.Mine, onClick = { onSource(WordSource.Mine) }, label = { Text(stringResource(R.string.mine_count, state.mineCount)) })
                FilterChip(selected = state.source == WordSource.Imported, onClick = { onSource(WordSource.Imported) }, label = { Text(stringResource(R.string.imported_count, state.importedCount)) })
            }
            group(stringResource(R.string.ankidroid)) {
                FilterChip(selected = !state.waitingOnly && !state.inAnkiOnly, onClick = { onAnki(AnkiFilter.All) }, label = { Text(stringResource(R.string.all)) })
                FilterChip(selected = state.waitingOnly, onClick = { onAnki(AnkiFilter.Waiting) }, label = { Text(stringResource(R.string.waiting_count, state.waitingCount)) })
                FilterChip(selected = state.inAnkiOnly, onClick = { onAnki(AnkiFilter.InAnki) }, label = { Text(stringResource(R.string.in_anki_count, state.inAnkiCount)) })
            }
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 12.dp)) {
                TextButton(onClick = onClear, enabled = state.sheetFilters > 0) { Text(stringResource(R.string.clear_filters)) }
                Spacer(Modifier.weight(1f))
                Button(onClick = onDismiss) { Text(pluralStringResource(R.plurals.show_words, state.visible.size, state.visible.size)) }
            }
        }
    }
}
