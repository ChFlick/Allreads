package io.github.chflick.allreads.ui.reader

import io.github.chflick.allreads.ui.AppText
import androidx.compose.ui.res.stringResource
import io.github.chflick.allreads.R
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.material3.rememberStandardBottomSheetState
import androidx.compose.material3.rememberBottomSheetScaffoldState
import androidx.compose.material3.SheetValue
import androidx.compose.material3.BottomSheetScaffold
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.Surface
import io.github.chflick.allreads.ui.library.difficultyColour
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.material3.TextButton
import androidx.compose.runtime.DisposableEffect
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.derivedStateOf
import androidx.compose.foundation.layout.height
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.ui.text.style.TextOverflow
import android.provider.Settings
import android.content.Intent
import android.content.Context
import android.content.ActivityNotFoundException
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.lazy.LazyColumn
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.chflick.allreads.ui.HeadphonesIcon
import io.github.chflick.allreads.ui.PauseIcon
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.chflick.allreads.data.AppSettings
import io.github.chflick.allreads.data.ButtonPlace
import io.github.chflick.allreads.ui.StopIcon
import io.github.chflick.allreads.ui.library.newPercentText
import io.github.chflick.allreads.ui.theme.longLabel
import io.github.chflick.allreads.reader.ReaderRow
import io.github.chflick.allreads.reader.firstRowOf
import io.github.chflick.allreads.ui.theme.LocalDarkTheme
import io.github.chflick.allreads.ui.theme.highlight
import io.github.chflick.allreads.ui.theme.family
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import uniffi.allreads_ffi.WordStatus
import uniffi.allreads_ffi.ChapterSummary
import uniffi.allreads_ffi.chapterSummary
import uniffi.allreads_ffi.DifficultyBand
import uniffi.allreads_ffi.difficultyBand

/** Step 12: a chapter, one sentence per row, each with its own translate button. */
@OptIn(ExperimentalMaterial3Api::class, FlowPreview::class)
@Composable
fun ReaderScreen(
    viewModel: ReaderViewModel,
    settings: AppSettings,
    onBack: () -> Unit,
    textSettings: (@Composable () -> Unit)? = null,
) {
    var showTextSettings by rememberSaveable { mutableStateOf(false) }
    var showContents by rememberSaveable { mutableStateOf(false) }
    var showListening by rememberSaveable { mutableStateOf(false) }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val speaking by viewModel.speaking.collectAsStateWithLifecycle()
    val listening by viewModel.listening.collectAsStateWithLifecycle()
    val downloads by viewModel.dictionaryDownloads.collectAsStateWithLifecycle()
    val explainAvailable by viewModel.explainAvailable.collectAsStateWithLifecycle()
    val context = LocalContext.current
    // Speech stops when the reader closes.
    DisposableEffect(Unit) {
        onDispose {
            viewModel.saveEdits()
            viewModel.stopListening()
            viewModel.stopSpeaking()
        }
    }
    // Listening needs the screen: it pauses when the app goes to the background. The app
    // may not come back from there, so a word being edited is saved too.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        viewModel.pauseListening()
        viewModel.saveEdits()
    }
    // Headphones unplugged, a call, another app playing: listening pauses, and goes on after a short interruption.
    ListeningAudioFocus(
        active = listening?.playing == true,
        onPause = viewModel::pauseListening,
        onResume = viewModel::resumeListening,
    )
    // The screen stays on while a book is open.
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
    val snackbar = remember { SnackbarHostState() }
    // A fresh list state per chapter, starting at the saved block.
    val listState = remember(state.chapterIndex, state.rows.isEmpty()) {
        LazyListState(firstVisibleItemIndex = state.rows.firstRowOf(state.startBlock))
    }
    // Leaving the book closes the word, so its edits are saved.
    val leave = {
        viewModel.closeWord()
        onBack()
    }
    BackHandler(onBack = leave)

    LaunchedEffect(state.message) {
        state.message?.let {
            snackbar.showSnackbar(it)
            viewModel.messageShown()
        }
    }
    LaunchedEffect(state.markedKnown) {
        val marked = state.markedKnown ?: return@LaunchedEffect
        viewModel.markedKnownShown()
        snackbar.offerUndo(AppText.plural(R.plurals.marked_words_as_known, marked.termIds.size, marked.termIds.size), SnackbarDuration.Long) {
            viewModel.undoMarkKnown(marked)
        }
    }
    LaunchedEffect(state.levelChange) {
        val change = state.levelChange ?: return@LaunchedEffect
        viewModel.levelChangeShown()
        snackbar.offerUndo(AppText.get(R.string.word_level_change, change.text, change.to.longLabel().lowercase()), SnackbarDuration.Short) {
            viewModel.undoLevelChange(change)
        }
    }
    LaunchedEffect(state.forgotten) {
        val text = state.forgotten ?: return@LaunchedEffect
        viewModel.forgottenShown()
        snackbar.offerUndo(AppText.get(R.string.word_forgotten, text), SnackbarDuration.Short) {
            viewModel.undoForget(text)
        }
    }
    LaunchedEffect(state.noVoice) {
        if (!state.noVoice) return@LaunchedEffect
        viewModel.noVoiceShown()
        val result = snackbar.showSnackbar(
            AppText.get(R.string.no_voice_for_this_language),
            actionLabel = AppText.get(R.string.get_a_voice_2),
            withDismissAction = true,
        )
        if (result == SnackbarResult.ActionPerformed) openTtsSettings(context)
    }
    LaunchedEffect(listState, state.chapterIndex) {
        // Before the chapter has loaded the list is empty; saving then would
        // overwrite the real position with block 0.
        if (state.rows.isEmpty()) return@LaunchedEffect
        snapshotFlow { listState.firstVisibleItemIndex }
            .distinctUntilChanged()
            .debounce(500)
            .collect { index -> state.rows.getOrNull(index)?.let { viewModel.savePosition(it.blockIndex) } }
    }

    // The word drawer: a standard sheet, so the page stays scrollable and tappable
    // while it is open. It opens low, with the word, its meaning and its level.
    val selected = state.selected
    val sheetState = rememberStandardBottomSheetState(initialValue = SheetValue.Hidden, skipHiddenState = false)
    val scaffoldState = rememberBottomSheetScaffoldState(bottomSheetState = sheetState)
    val peek = minOf(260.dp, (LocalConfiguration.current.screenHeightDp * 0.45f).dp)
    val peekPx = with(LocalDensity.current) { peek.toPx() }
    // The last word stays in the sheet while it slides away after closing.
    val held = remember { arrayOfNulls<Pair<SelectedWord, WordDraft>>(1) }
    val draft = state.draft
    val shownWord = if (selected != null && draft != null) (selected to draft).also { held[0] = it } else held[0]
    LaunchedEffect(selected?.id) {
        if (selected == null) {
            sheetState.hide()
            return@LaunchedEffect
        }
        sheetState.partialExpand()
        // Keep the tapped sentence above the drawer.
        val item = listState.layoutInfo.visibleItemsInfo.firstOrNull { it.key == selected.rowKey } ?: return@LaunchedEffect
        val limit = listState.layoutInfo.viewportEndOffset - peekPx
        val bottom = item.offset + item.size
        if (bottom > limit) listState.animateScrollBy(bottom - limit)
    }
    // Swiped away: close the word as a tap outside the old drawer did.
    LaunchedEffect(sheetState) {
        snapshotFlow { sheetState.currentValue }.collect { value ->
            if (value == SheetValue.Hidden && viewModel.state.value.selected != null) viewModel.closeWord()
        }
    }
    BackHandler(enabled = selected != null) { viewModel.closeWord() }

    BottomSheetScaffold(
        scaffoldState = scaffoldState,
        sheetPeekHeight = peek,
        sheetContent = {
            // A standard sheet, unlike a modal one, leaves the navigation bar to its content.
            // Keyed by the opening, so the next word starts at the top with nothing left from this one.
            shownWord?.let { (word, wordDraft) -> key(word.id) { Box(Modifier.navigationBarsPadding()) {
                WordSheetContent(
                    word = word,
                    onTranslate = viewModel::translateSelected,
                    speakingWord = speaking == WORD_UTTERANCE,
                    onSpeak = viewModel::speakWord,
                    onDownloadDictionary = viewModel::downloadDictionary,
                    dictionaryDownload = word.dictionaryOffer?.let { downloads[it.pair] },
                    onChoosePhrase = viewModel::choosePhrase,
                    onSave = viewModel::saveWord,
                    draft = wordDraft,
                    hideTranslations = settings.hideTranslations,
                    showPhraseHint = !settings.phraseHintSeen && !word.isPhrase,
                    onPhraseHintSeen = viewModel::phraseHintSeen,
                    explainAvailable = explainAvailable,
                    onExplain = viewModel::explainSelected,
                    onAddCard = viewModel::addSentenceCard,
                    onSaveCard = viewModel::saveCardMeaning,
                    onSaveFamily = viewModel::saveFamilyLevel,
                    onSaveCardNotes = viewModel::saveCardNotes,
                )
            } } }
        },
    ) {
        ReaderContent(
            state = state,
            settings = settings,
            speaking = speaking,
            listening = listening,
            listState = listState,
            snackbar = snackbar,
            explainAvailable = explainAvailable,
            bottomInset = if (selected != null) peek else 0.dp,
            actions = ReaderActions(
                onBack = leave,
                onMarkRestKnown = viewModel::markRestKnown,
                onTextSettings = if (textSettings != null) { { showTextSettings = true } } else null,
                onContents = { showContents = true },
                onWord = viewModel::select,
                onRaise = viewModel::raiseLevel,
                onSelectRange = viewModel::selectRange,
                onTranslate = viewModel::toggleTranslation,
                onRetryTranslation = viewModel::retryTranslation,
                onExplainSentence = viewModel::explainSentence,
                onSpeak = viewModel::toggleSpeaking,
                onPreviousChapter = viewModel::previousChapter,
                onNextChapter = viewModel::nextChapter,
                onListen = viewModel::listenFrom,
                onPauseListening = viewModel::pauseListening,
                onResumeListening = viewModel::resumeListening,
                onSkipListening = viewModel::skipListening,
                onStopListening = viewModel::stopListening,
                onStopAtChapterEnd = viewModel::setStopAtChapterEnd,
                onSpeed = viewModel::setSpeechRate,
                onRepeat = viewModel::repeatSentence,
                onListeningOptions = { showListening = true },
                onListenTwice = viewModel::setListenTwice,
                listeningRate = viewModel::listeningRate,
            ),
        )
    }

    if (showContents) {
        ContentsSheet(
            titles = state.chapterTitles,
            current = state.chapterIndex.toInt(),
            onOpen = { index ->
                showContents = false
                if (index != state.chapterIndex.toInt()) viewModel.openChapter(index.toUInt())
            },
            onDismiss = { showContents = false },
        )
    }
    if (showListening) {
        ModalBottomSheet(onDismissRequest = { showListening = false }) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp).verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.listening), style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(bottom = 12.dp))
                ListeningOptions(
                    settings = settings,
                    rate = viewModel.listeningRate(settings),
                    actions = ReaderActions(
                        onSpeed = viewModel::setSpeechRate,
                        onStopAtChapterEnd = viewModel::setStopAtChapterEnd,
                        onListenTwice = viewModel::setListenTwice,
                    ),
                    onPause = viewModel::setListenPause,
                    onListenWithPhone = viewModel::setListenWithPhone,
                )
            }
        }
    }
    if (showTextSettings && textSettings != null) {
        ModalBottomSheet(onDismissRequest = { showTextSettings = false }) {
            Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 32.dp).verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.text_and_page), style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(bottom = 12.dp))
                textSettings()
            }
        }
    }
}

/** The reading font: serif, sized and spaced from Settings. */
@Composable
private fun readerTextStyle(settings: AppSettings): TextStyle {
    val size = 19.sp * settings.fontScale
    return MaterialTheme.typography.bodyLarge.copy(
        fontFamily = settings.readingFont.family(),
        fontSize = size,
        lineHeight = (settings.lineSpacing).em,
    )
}

@Composable
private fun SentenceRow(
    row: ReaderRow,
    style: TextStyle,
    translation: SentenceTranslation?,
    explanation: ExplainState?,
    explainAvailable: Boolean,
    onExplain: (fresh: Boolean) -> Unit,
    playing: Boolean,
    onWord: (Int) -> Unit,
    /** For the sentence being listened to: true while it plays, false while paused; null otherwise. */
    listenPlaying: Boolean? = null,
    /** Said together with the sentence above / below: the tint joins theirs instead of overlapping. */
    joinedAbove: Boolean = false,
    joinedBelow: Boolean = false,
    onRaise: (Int) -> Unit,
    doubleTapRaises: Boolean,
    onSelectRange: (IntRange) -> Unit,
    onTranslate: () -> Unit,
    onRetryTranslation: () -> Unit,
    onSpeak: () -> Unit,
    speakPlace: ButtonPlace = ButtonPlace.Left,
    translatePlace: ButtonPlace = ButtonPlace.Right,
) {
    // A short buzz confirms the gestures that act without opening anything.
    val haptics = LocalHapticFeedback.current
    val dark = LocalDarkTheme.current
    val text = remember(row) { styledText(row) }
    // Words inside a saved phrase take the phrase's colour, so they get no underline.
    // Names get no underline either: they are not words to learn.
    val newWords = remember(row) { row.content.ranges { it.status == WordStatus.New && it.phrase == null && !it.name } }
    // The words being selected by a long-press and drag, as token indexes.
    var selection by remember(row) { mutableStateOf<IntRange?>(null) }
    val selectionColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.25f)
    // The gesture loops below outlive recompositions, so they call the newest callbacks.
    val openWord by rememberUpdatedState(onWord)
    val raiseWord by rememberUpdatedState(onRaise)
    val selectWords by rememberUpdatedState(onSelectRange)
    // A tapped word flashes briefly, so the tap shows before the drawer opens.
    var flashed by remember(row) { mutableStateOf<Int?>(null) }
    val flash = remember(row) { Animatable(0f) }
    val flashColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.30f)
    val scope = rememberCoroutineScope()
    fun flashWord(token: Int) {
        flashed = token
        scope.launch {
            flash.snapTo(1f)
            flash.animateTo(0f, tween(durationMillis = 450))
        }
    }
    val underline = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.45f)
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val rowStyle = when (row.headingLevel) {
        null -> style
        1 -> style.copy(fontSize = style.fontSize * 1.5f, fontWeight = FontWeight.SemiBold)
        2 -> style.copy(fontSize = style.fontSize * 1.3f, fontWeight = FontWeight.SemiBold)
        else -> style.copy(fontSize = style.fontSize * 1.15f, fontWeight = FontWeight.SemiBold)
    }
    // The sentence being read aloud: an amber bar in the margin and a faint wash behind
    // the text only (not the buttons), quiet enough that the words' level colours stay
    // readable; both fade from one sentence to the next.
    val shown by animateFloatAsState(if (playing) 1f else 0f, animationSpec = tween(250), label = "sentence highlight")
    val wash = MaterialTheme.colorScheme.onSurface.copy(alpha = if (dark) 0.07f else 0.045f)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(top = if (row.startsBlock) 22.dp else 0.dp),
        verticalAlignment = Alignment.Top,
    ) {
        // An open translation keeps its button, so it can be closed even with the button turned off.
        val translateAt = if (translatePlace == ButtonPlace.Off && translation != null) ButtonPlace.Right else translatePlace
        val speakButton = @Composable { SpeakButton(playing = playing, listenPlaying = listenPlaying, onClick = onSpeak) }
        val translateButton = @Composable { TranslateButton(shown = translation != null, onClick = onTranslate) }
        val anyLeft = speakPlace == ButtonPlace.Left || translateAt == ButtonPlace.Left
        val anyRight = speakPlace == ButtonPlace.Right || translateAt == ButtonPlace.Right
        if (speakPlace == ButtonPlace.Left) speakButton()
        if (translateAt == ButtonPlace.Left) translateButton()
        Spacer(Modifier.width(if (anyLeft) 6.dp else SideMargin))
        Column(Modifier.weight(1f)) {
            Text(
                text = text,
                style = rowStyle,
                onTextLayout = { layout = it },
                modifier = Modifier
                    // The words are places in one text, which a screen reader cannot tap: they are actions there.
                    .semantics {
                        customActions = row.content.wordIndexes.distinctBy { row.content.tokens[it].termKey }.map { index ->
                            CustomAccessibilityAction(AppText.get(R.string.look_up_word, row.content.tokens[index].text)) {
                                openWord(index)
                                true
                            }
                        }
                    }
                    // Drawn outside the text's bounds, so the highlight has room without moving it.
                    .drawBehind {
                        if (shown == 0f) return@drawBehind
                        // Narrow: the play button sits just left of the text.
                        val padX = 4.dp.toPx()
                        val top = if (joinedAbove) 0f else 3.dp.toPx()
                        val bottom = if (joinedBelow) 0f else 3.dp.toPx()
                        drawRoundRect(
                            color = wash.copy(alpha = wash.alpha * shown),
                            topLeft = androidx.compose.ui.geometry.Offset(-padX, -top),
                            size = androidx.compose.ui.geometry.Size(size.width + 2 * padX, size.height + top + bottom),
                            cornerRadius = androidx.compose.ui.geometry.CornerRadius(8.dp.toPx()),
                        )
                        val bar = 3.dp.toPx()
                        drawRoundRect(
                            color = ListeningTint.copy(alpha = shown),
                            topLeft = androidx.compose.ui.geometry.Offset(-padX - bar, -top),
                            size = androidx.compose.ui.geometry.Size(bar, size.height + top + bottom),
                            cornerRadius = androidx.compose.ui.geometry.CornerRadius(bar / 2),
                        )
                    }
                    .drawBehind {
                        layout?.let { textLayout ->
                            flashed?.let { token ->
                                val strength = flash.value
                                if (strength > 0f) {
                                    val chars = row.content.charRange(token..token)
                                    drawPath(
                                        textLayout.getPathForRange(chars.first, chars.last + 1),
                                        flashColor.copy(alpha = flashColor.alpha * strength),
                                    )
                                }
                            }
                            selection?.let { tokens ->
                                val chars = row.content.charRange(tokens)
                                drawPath(textLayout.getPathForRange(chars.first, chars.last + 1), selectionColor)
                            }
                            drawHighlights(textLayout, row.content.marks, dark, rowStyle.fontSize.toPx())
                            drawFaintUnderlines(textLayout, newWords, underline)
                        }
                    }
                    .pointerInput(row, doubleTapRaises) {
                        fun wordAt(position: Offset): Int? =
                            layout?.getOffsetForPosition(position)?.let { row.content.wordAt(it) }
                        fun open(word: Int) {
                            flashWord(word)
                            openWord(word)
                        }
                        // A tap opens the word at once, unless a double tap would raise it: then
                        // it waits a moment for a possible second tap.
                        awaitEachGesture {
                            val down = awaitFirstDown()
                            // A scroll, or the long-press selection below, took the gesture over.
                            val up = waitForUpOrCancellation() ?: return@awaitEachGesture
                            if (up.uptimeMillis - down.uptimeMillis >= viewConfiguration.longPressTimeoutMillis) return@awaitEachGesture
                            val word = wordAt(down.position) ?: return@awaitEachGesture
                            up.consume()
                            if (!doubleTapRaises || !canRaise(row, word)) {
                                open(word)
                                return@awaitEachGesture
                            }
                            val second = withTimeoutOrNull(viewConfiguration.doubleTapTimeoutMillis) { awaitFirstDown() }
                            if (second == null) {
                                open(word)
                                return@awaitEachGesture
                            }
                            val secondWord = wordAt(second.position)
                            val secondUp = waitForUpOrCancellation()
                            when {
                                // The second touch became a scroll: the first tap still counts.
                                secondUp == null -> open(word)
                                secondWord == word -> {
                                    secondUp.consume()
                                    flashWord(word)
                                    haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                                    raiseWord(word)
                                }
                                // A quick tap on another word opens that one.
                                else -> {
                                    secondUp.consume()
                                    open(secondWord ?: word)
                                }
                            }
                        }
                    }
                    // Step 24: long-press a word and drag to select a phrase.
                    .pointerInput(row) {
                        var anchor: Int? = null
                        fun wordUnder(position: Offset): Int? =
                            layout?.getOffsetForPosition(position)?.let { row.content.wordAt(it) }
                        detectDragGesturesAfterLongPress(
                            onDragStart = { position ->
                                anchor = wordUnder(position)
                                selection = anchor?.let { it..it }
                                if (anchor != null) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            },
                            onDrag = { change, _ ->
                                val start = anchor
                                val current = wordUnder(change.position)
                                if (start != null && current != null) {
                                    selection = minOf(start, current)..maxOf(start, current)
                                }
                            },
                            onDragEnd = {
                                selection?.let { selectWords(it) }
                                selection = null
                                anchor = null
                            },
                            onDragCancel = {
                                selection = null
                                anchor = null
                            },
                        )
                    },
            )
            when (translation) {
                null -> Unit
                SentenceTranslation.Loading -> CircularProgressIndicator(Modifier.padding(6.dp).size(18.dp), strokeWidth = 2.dp)
                is SentenceTranslation.Shown -> {
                    // Sans-serif, smaller, with a line on its left like a quote, so it
                    // doesn't blend into the next sentence.
                    val bar = MaterialTheme.colorScheme.secondary
                    Text(
                        translation.text,
                        style = MaterialTheme.typography.bodyMedium.copy(fontSize = style.fontSize * 0.8f),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .padding(top = 4.dp, bottom = 6.dp)
                            .drawBehind {
                                drawLine(bar, Offset(0f, 0f), Offset(0f, size.height), strokeWidth = 2.dp.toPx())
                            }
                            .padding(start = 10.dp),
                    )
                    // The whole sentence explained, under its translation.
                    if (explainAvailable || explanation != null) {
                        ExplainBlock(explanation, onExplain, modifier = Modifier.padding(bottom = 6.dp))
                    }
                }
                is SentenceTranslation.Failed -> Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        translation.message,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = onRetryTranslation) { Text(stringResource(R.string.retry)) }
                }
            }
            // Explain works without DeepL too: offered once the panel is open, whatever the translation did.
            if (translation is SentenceTranslation.Failed && (explainAvailable || explanation != null)) {
                ExplainBlock(explanation, onExplain, modifier = Modifier.padding(bottom = 6.dp))
            }
        }
        if (speakPlace == ButtonPlace.Right) speakButton()
        if (translateAt == ButtonPlace.Right) translateButton()
        if (!anyRight) Spacer(Modifier.width(SideMargin))
    }
}

/** The space beside the text on a side without buttons (plus the list's own 4 dp). */
private val SideMargin = 16.dp

/** A sentence's button slot: narrow in the layout, its touch area still full size. */
private val ButtonSlot = Modifier.size(width = 32.dp, height = 40.dp)

/** Reads the sentence aloud, or pauses / stops it while it is being read. */
@Composable
private fun SpeakButton(playing: Boolean, listenPlaying: Boolean?, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = ButtonSlot) {
        Icon(
            when (listenPlaying) {
                true -> PauseIcon
                false -> Icons.Default.PlayArrow
                null -> if (playing) StopIcon else Icons.Default.PlayArrow
            },
            contentDescription = when (listenPlaying) {
                true -> AppText.get(R.string.pause)
                false -> AppText.get(R.string.play)
                null -> if (playing) AppText.get(R.string.stop_reading) else AppText.get(R.string.read_the_sentence_aloud)
            },
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(20.dp),
        )
    }
}

@Composable
private fun TranslateButton(shown: Boolean, onClick: () -> Unit) {
    if (shown) {
        IconButton(onClick = onClick, modifier = ButtonSlot) {
            Icon(
                Icons.Default.KeyboardArrowUp,
                contentDescription = stringResource(R.string.hide_the_translation),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(20.dp),
            )
        }
    } else {
        // A bare button, like the read-aloud one.
        IconButton(onClick = onClick, modifier = ButtonSlot) {
            Text(
                "文A",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.semantics { contentDescription = AppText.get(R.string.translate_the_sentence) },
            )
        }
    }
}

/** A sentence's tokens with italic and bold; [drawHighlights] and [drawFaintUnderlines] add the marks. */
private fun styledText(row: ReaderRow): AnnotatedString = buildAnnotatedString {
    row.content.tokens.forEach { token ->
        val style = SpanStyle(
            fontStyle = if (token.italic) FontStyle.Italic else null,
            fontWeight = if (token.bold) FontWeight.Bold else null,
        )
        withStyle(style) { append(token.text) }
    }
}

/**
 * Learning words as rounded marker shapes, one per text line a range covers,
 * sized to the letters rather than the line, so neighbouring words and lines
 * stay apart.
 */
private fun DrawScope.drawHighlights(layout: TextLayoutResult, marks: List<Pair<IntRange, WordStatus>>, dark: Boolean, fontSize: Float) {
    val radius = CornerRadius(4.dp.toPx())
    // Less than half a space, so two marked words side by side stay apart.
    val pad = 1.dp.toPx()
    for ((range, status) in marks) {
        val colour = status.highlight(dark) ?: continue
        val firstLine = layout.getLineForOffset(range.first)
        val lastLine = layout.getLineForOffset(range.last)
        for (line in firstLine..lastLine) {
            val start = if (line == firstLine) layout.getBoundingBox(range.first).left else layout.getLineLeft(line)
            val end = if (line == lastLine) layout.getBoundingBox(range.last).right else layout.getLineRight(line)
            val baseline = layout.getLineBaseline(line)
            val top = baseline - fontSize * 0.92f
            val bottom = baseline + fontSize * 0.3f
            drawRoundRect(colour, Offset(minOf(start, end) - pad, top), Size(kotlin.math.abs(end - start) + 2 * pad, bottom - top), radius)
        }
    }
}

/**
 * A dotted line under each range, one segment per text line. Compose's own
 * underline is solid and has the text's colour, which is too loud when most
 * words on a page are new.
 */
private fun DrawScope.drawFaintUnderlines(layout: TextLayoutResult, ranges: List<IntRange>, color: Color) {
    val stroke = 1.5.dp.toPx()
    val gap = 2.5.dp.toPx()
    // Round caps on near-zero dashes draw dots, 3 dp apart.
    val dots = PathEffect.dashPathEffect(floatArrayOf(0.01f, 3.dp.toPx()))
    for (range in ranges) {
        val firstLine = layout.getLineForOffset(range.first)
        val lastLine = layout.getLineForOffset(range.last)
        for (line in firstLine..lastLine) {
            val start = if (line == firstLine) layout.getBoundingBox(range.first).left else layout.getLineLeft(line)
            val end = if (line == lastLine) layout.getBoundingBox(range.last).right else layout.getLineRight(line)
            val y = layout.getLineBaseline(line) + gap
            drawLine(
                color, Offset(minOf(start, end), y), Offset(maxOf(start, end), y),
                strokeWidth = stroke, cap = StrokeCap.Round, pathEffect = dots,
            )
        }
    }
}


/** The end of a chapter: what was learned, "mark the rest known" where it is needed, and the next chapter. */
@Composable
private fun ChapterEnd(
    chapterNumber: Int,
    summary: ChapterSummary,
    canGoBack: Boolean,
    canGoOn: Boolean,
    onMarkKnown: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = MaterialTheme.shapes.large,
        modifier = Modifier.fillMaxWidth().padding(top = 28.dp, end = 12.dp),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.end_of_chapter, chapterNumber), style = MaterialTheme.typography.titleMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                ChapterStat(summary.saved.toInt(), AppText.get(R.string.words_saved))
                ChapterStat(summary.raised.toInt(), AppText.get(R.string.levels_raised))
                ChapterStat(summary.stillNew.toInt(), AppText.get(R.string.still_new))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (summary.stillNew > 0u) {
                    OutlinedButton(onClick = onMarkKnown) { Text(stringResource(R.string.mark_as_known, summary.stillNew.toInt())) }
                }
                Spacer(Modifier.weight(1f))
                Button(onClick = onNext, enabled = canGoOn) { Text(if (canGoOn) AppText.get(R.string.next_chapter) else AppText.get(R.string.last_chapter)) }
            }
            if (canGoBack) {
                TextButton(onClick = onPrevious, contentPadding = PaddingValues(0.dp)) { Text(stringResource(R.string.previous_chapter)) }
            }
        }
    }
}

@Composable
private fun ChapterStat(value: Int, label: String) {
    Column {
        Text(stringResource(R.string.text, value), style = MaterialTheme.typography.headlineSmall)
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Shows `message` with an Undo button, and runs `onUndo` if it is tapped. */
private suspend fun SnackbarHostState.offerUndo(message: String, duration: SnackbarDuration, onUndo: () -> Unit) {
    if (showSnackbar(message, actionLabel = AppText.get(R.string.undo), duration = duration) == SnackbarResult.ActionPerformed) onUndo()
}

/** Opens Android's text-to-speech settings, where voices are downloaded. */
fun openTtsSettings(context: Context) {
    val intent = Intent("com.android.settings.TTS_SETTINGS").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
        context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
        context.startActivity(Intent(Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}


/** The widest the text gets: about 70 characters at the default size. */
private val ReadingWidth = 640.dp

/** What the reader's rows and bars can ask for. */
data class ReaderActions(
    val onBack: () -> Unit = {},
    val onMarkRestKnown: (block: Int) -> Unit = {},
    /** Opens the "Text and page" sheet; null hides the menu item. */
    val onTextSettings: (() -> Unit)? = null,
    /** Opens the table of contents. */
    val onContents: () -> Unit = {},
    val onWord: (ReaderRow, tokenIndex: Int) -> Unit = { _, _ -> },
    val onRaise: (ReaderRow, tokenIndex: Int) -> Unit = { _, _ -> },
    val onSelectRange: (ReaderRow, IntRange) -> Unit = { _, _ -> },
    val onTranslate: (ReaderRow) -> Unit = {},
    val onRetryTranslation: (ReaderRow) -> Unit = {},
    /** Explains a whole sentence under its translation; `fresh` asks the model again. */
    val onExplainSentence: (ReaderRow, fresh: Boolean) -> Unit = { _, _ -> },
    val onSpeak: (ReaderRow) -> Unit = {},
    val onPreviousChapter: () -> Unit = {},
    val onNextChapter: () -> Unit = {},
    /** Starts listening at a row: the first on screen, or a sentence's play button while listening. */
    val onListen: (ReaderRow) -> Unit = {},
    val onPauseListening: () -> Unit = {},
    val onResumeListening: () -> Unit = {},
    val onSkipListening: (by: Int) -> Unit = {},
    val onStopListening: () -> Unit = {},
    val onStopAtChapterEnd: (Boolean) -> Unit = {},
    val onSpeed: (Float) -> Unit = {},
    val onRepeat: () -> Unit = {},
    /** Opens the listening options sheet. */
    val onListeningOptions: () -> Unit = {},
    val onListenTwice: (Boolean) -> Unit = {},
    /** The book's listening speed. */
    val listeningRate: (AppSettings) -> Float = { it.speechRate },
)

/** The reader without its view model, so it can be shown in previews and screenshots. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReaderContent(
    state: ReaderState,
    settings: AppSettings,
    speaking: String?,
    listState: LazyListState,
    snackbar: SnackbarHostState,
    actions: ReaderActions,
    /** Listening to the book: the sentence being read; null when not listening. */
    listening: ListeningState? = null,
    /** A key for "Explain" is saved: offer it under sentence translations. */
    explainAvailable: Boolean = false,
    /** Room under the last sentence for the word drawer, so it can be scrolled above it. */
    bottomInset: Dp = 0.dp,
) {
    var menuOpen by remember { mutableStateOf(false) }
    val textStyle = readerTextStyle(settings)
    // While listening, the page follows the sentence being read, until the reader scrolls away.
    var following by remember { mutableStateOf(true) }
    val listeningKey = listening?.key
    LaunchedEffect(listening == null) { following = true }
    LaunchedEffect(listState) {
        listState.interactionSource.interactions.collect { if (it is DragInteraction.Start) following = false }
    }
    LaunchedEffect(listeningKey, following, state.rows) {
        if (listeningKey == null || !following) return@LaunchedEffect
        val index = state.rows.indexOfFirst { it.key == listeningKey }
        if (index < 0) return@LaunchedEffect
        val visible = listState.layoutInfo.visibleItemsInfo
        // Keep the sentence in the upper part of the page; scroll when it nears the bottom.
        val shown = visible.firstOrNull { it.index == index }
        val viewport = listState.layoutInfo.viewportEndOffset
        if (shown == null || shown.offset + shown.size > viewport * 3 / 4 || shown.offset < 0) {
            listState.animateScrollToItem(index, scrollOffset = -viewport / 6)
        }
    }
    // The top bar slides away while reading down and comes back on the way up;
    // the thin progress line under it stays.
    val barScroll = TopAppBarDefaults.enterAlwaysScrollBehavior()
    Scaffold(
        modifier = Modifier.nestedScroll(barScroll.nestedScrollConnection),
        topBar = {
            Column {
                TopAppBar(
                    scrollBehavior = barScroll,
                    title = {
                        Column {
                            val number = state.chapterIndex.toInt() + 1
                            Text(state.chapterTitle ?: AppText.get(R.string.chapter, number), maxLines = 1)
                            // The chapter's share of new words, next to the book's title.
                            val newShare = state.chapterDifficulty?.takeIf { difficultyBand(it) != DifficultyBand.UNKNOWN }
                            state.book?.let {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(stringResource(R.string.text_5, it.title, if (newShare != null) " · " else ""), style = MaterialTheme.typography.labelMedium, maxLines = 1)
                                    // The same green, amber or red dot as on the library card.
                                    newShare?.let { d ->
                                        Box(Modifier.padding(end = 4.dp).size(7.dp).background(difficultyColour(difficultyBand(d)), CircleShape))
                                        Text(stringResource(R.string.new_label, newPercentText(d.newPercent)), style = MaterialTheme.typography.labelMedium, maxLines = 1)
                                    }
                                }
                            }
                        }
                    },
                    navigationIcon = {
                        IconButton(onClick = actions.onBack) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back_to_the_library))
                        }
                    },
                    actions = {
                        if (listening == null && state.rows.isNotEmpty()) {
                            IconButton(onClick = {
                                state.rows.getOrNull(listState.firstVisibleItemIndex)?.let(actions.onListen)
                            }) {
                                Icon(HeadphonesIcon, contentDescription = stringResource(R.string.listen_to_the_book))
                            }
                        }
                        IconButton(onClick = { menuOpen = true }) {
                            Icon(Icons.Default.MoreVert, contentDescription = stringResource(R.string.more_2))
                        }
                        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                            if ((state.book?.chapterCount ?: 0u) > 1u) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.contents)) },
                                    onClick = {
                                        menuOpen = false
                                        actions.onContents()
                                    },
                                )
                            }
                            actions.onTextSettings?.let { open ->
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.text_and_page)) },
                                    onClick = {
                                        menuOpen = false
                                        open()
                                    },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.listening)) },
                                onClick = {
                                    menuOpen = false
                                    actions.onListeningOptions()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.mark_the_rest_of_this)) },
                                onClick = {
                                    menuOpen = false
                                    val block = state.rows.getOrNull(listState.firstVisibleItemIndex)?.blockIndex ?: 0
                                    actions.onMarkRestKnown(block)
                                },
                            )
                        }
                    },
                )
                // How much of the chapter has been on screen: the last visible sentence's
                // place, so the bar fills up when the end of the chapter comes into view.
                val progress by remember(state.rows) {
                    derivedStateOf {
                        val last = listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
                        if (state.rows.isEmpty()) 0f else ((last + 1).toFloat() / state.rows.size).coerceIn(0f, 1f)
                    }
                }
                // Inset and with a visible track, so it reads as progress, not as a divider.
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp).height(3.dp),
                    drawStopIndicator = {},
                    gapSize = 0.dp,
                    trackColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.1f),
                )
            }
        },
        // Above the word drawer, so its Undo can be read and tapped.
        snackbarHost = { SnackbarHost(snackbar, Modifier.padding(bottom = bottomInset)) },
        bottomBar = {
            // Which way the voice is from the page, for the arrow on "Back to the voice".
            val voiceAbove by remember(state.rows, listeningKey) {
                derivedStateOf {
                    val index = state.rows.indexOfFirst { it.key == listeningKey }
                    val visible = listState.layoutInfo.visibleItemsInfo
                    when {
                        index < 0 || visible.isEmpty() -> null
                        index < visible.first().index -> true
                        index > visible.last().index -> false
                        else -> null
                    }
                }
            }
            val rate = actions.listeningRate(settings)
            listening?.let { now ->
                ListeningBar(
                    listening = now,
                    following = following,
                    rate = rate,
                    twice = settings.listenTwice,
                    stopAtChapterEnd = settings.listenStopAtChapterEnd,
                    actions = actions,
                    onFollow = { following = true },
                    progress = state.rows.indexOfFirst { it.key == now.key }
                        .let { if (it < 0 || state.rows.isEmpty()) 0f else (it + 1f) / state.rows.size },
                    voiceAbove = voiceAbove,
                )
            }
        },
    ) { padding ->
        // A big chapter takes a moment to open; show that something is coming.
        if (state.rows.isEmpty() && state.book != null) {
            Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            return@Scaffold
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(start = 4.dp, end = 4.dp, top = 8.dp, bottom = 24.dp + bottomInset),
            // On tablets and in landscape, a centred column of about 70
            // characters: longer lines are hard to follow back to their start.
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            items(state.rows, key = { it.key }) { row ->
                Box(Modifier.widthIn(max = ReadingWidth)) {
                    SentenceRow(
                        row = row,
                        style = textStyle,
                        translation = state.translations[row.key],
                        explanation = state.explanations[row.key],
                        explainAvailable = explainAvailable,
                        onExplain = { fresh -> actions.onExplainSentence(row, fresh) },
                        playing = speaking == row.key || listening?.keys?.contains(row.key) == true,
                        listenPlaying = listening?.takeIf { row.key in it.keys }?.playing,
                        joinedAbove = listening?.keys?.let { row.key in it && it.first() != row.key } == true,
                        joinedBelow = listening?.keys?.let { row.key in it && it.last() != row.key } == true,
                        onWord = { tokenIndex -> actions.onWord(row, tokenIndex) },
                        onRaise = { tokenIndex -> actions.onRaise(row, tokenIndex) },
                        doubleTapRaises = settings.doubleTapRaises,
                        onSelectRange = { range -> actions.onSelectRange(row, range) },
                        onTranslate = { actions.onTranslate(row) },
                        onRetryTranslation = { actions.onRetryTranslation(row) },
                        speakPlace = settings.speakButton,
                        translatePlace = settings.translateButton,
                        // While listening, a sentence's play button reads on from there.
                        onSpeak = {
                            when {
                                listening == null -> actions.onSpeak(row)
                                row.key !in listening.keys -> actions.onListen(row)
                                listening.playing -> actions.onPauseListening()
                                else -> actions.onResumeListening()
                            }
                        },
                    )
                }
            }
            item {
                // Lined up with the text, which starts after any buttons on its left.
                val buttonsLeft = settings.speakButton == ButtonPlace.Left || settings.translateButton == ButtonPlace.Left
                Box(Modifier.widthIn(max = ReadingWidth).padding(start = if (buttonsLeft) 38.dp else SideMargin, end = 4.dp)) {
                    ChapterEnd(
                        chapterNumber = state.chapterIndex.toInt() + 1,
                        summary = remember(state.wordStatuses, state.openStatuses) { chapterSummary(state.openStatuses, state.wordStatuses) },
                        canGoBack = state.chapterIndex > 0u,
                        canGoOn = state.book?.let { state.chapterIndex + 1u < it.chapterCount } ?: false,
                        onMarkKnown = { actions.onMarkRestKnown(0) },
                        onPrevious = actions.onPreviousChapter,
                        onNext = actions.onNextChapter,
                    )
                }
            }
        }
    }
}

/**
 * The table of contents: every chapter by title ("Chapter 4" when it has none),
 * the current one marked. It opens scrolled to the current chapter.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ContentsSheet(titles: List<String?>, current: Int, onOpen: (Int) -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Text(
            stringResource(R.string.contents),
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp),
        )
        ContentsList(titles, current, onOpen)
    }
}

/** The chapters of [ContentsSheet], apart so screenshots can show them. */
@Composable
fun ContentsList(titles: List<String?>, current: Int, onOpen: (Int) -> Unit) {
    val list = rememberLazyListState(initialFirstVisibleItemIndex = (current - 2).coerceAtLeast(0))
    LazyColumn(state = list, contentPadding = PaddingValues(bottom = 32.dp)) {
        itemsIndexed(titles) { index, title ->
            val here = index == current
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable { onOpen(index) }
                    .background(if (here) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                    .padding(horizontal = 20.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(
                    "${index + 1}",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.widthIn(min = 24.dp),
                )
                Text(
                    title ?: stringResource(R.string.chapter, index + 1),
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (here) FontWeight.SemiBold else null,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (here) {
                    Text(
                        stringResource(R.string.reading_now),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        }
    }
}
