package io.github.chflick.allreads.reader

import java.net.URLEncoder
import uniffi.allreads_ffi.ChapterBlock
import uniffi.allreads_ffi.Token
import uniffi.allreads_ffi.WordStatus

/**
 * A run of tokens with the character offset where each one starts, so a tap
 * on the rendered text maps back to its token. Plain Kotlin, unit-tested.
 */
class TokenText(val tokens: List<Token>) {
    val text: String = tokens.joinToString("") { it.text }

    /** `starts[i]` is the offset of token `i` in [text]. */
    private val starts: IntArray = IntArray(tokens.size).also { starts ->
        var offset = 0
        tokens.forEachIndexed { i, token ->
            starts[i] = offset
            offset += token.text.length
        }
    }

    /** The index of the token that contains character `offset`, or null outside the text. */
    fun tokenAt(offset: Int): Int? {
        if (offset < 0 || offset >= text.length) return null
        var low = 0
        var high = starts.size - 1
        while (low < high) {
            val mid = (low + high + 1) / 2
            if (starts[mid] <= offset) low = mid else high = mid - 1
        }
        return low
    }

    /** The character ranges of the tokens that match, e.g. every new word. */
    fun ranges(matches: (Token) -> Boolean): List<IntRange> =
        tokens.indices
            .filter { matches(tokens[it]) && tokens[it].text.isNotEmpty() }
            .map { starts[it] until starts[it] + tokens[it].text.length }

    /**
     * The character ranges to mark in a level colour, with the level: learning
     * words, and saved phrases as one range (spaces between their words too).
     */
    val marks: List<Pair<IntRange, WordStatus>> by lazy {
        val runs = mutableListOf<Pair<IntRange, WordStatus>>()
        var lastPhrase: UInt? = null
        tokens.forEachIndexed { i, token ->
            val status = token.phrase?.status ?: token.status
            if (status !is WordStatus.Learning || token.text.isEmpty()) {
                lastPhrase = null
                return@forEachIndexed
            }
            val range = starts[i] until starts[i] + token.text.length
            val phrase = token.phrase?.id
            if (phrase != null && phrase == lastPhrase && runs.isNotEmpty()) {
                val (previous, level) = runs.removeAt(runs.lastIndex)
                runs += (previous.first..range.last) to level
            } else {
                runs += range to status
            }
            lastPhrase = phrase
        }
        runs
    }

    /**
     * The tokens of a saved verb split in two that token `index` is part of
     * ("fängt" and "an" of "anfangen"), or null for other tokens.
     */
    fun splitTokens(index: Int): List<Int>? {
        val id = tokens.getOrNull(index)?.phrase?.id ?: return null
        val all = tokens.indices.filter { tokens[it].phrase?.id == id }
        if (all.size < 2) return null
        // A phrase's words sit side by side; a split verb has other words between its parts.
        val apart = (all.first()..all.last()).any { tokens[it].termKey != null && tokens[it].phrase?.id != id }
        return all.takeIf { apart }
    }

    /** The tokens of the saved phrase that token `index` is part of, or null if none. */
    fun phraseRange(index: Int): IntRange? {
        val id = tokens.getOrNull(index)?.phrase?.id ?: return null
        var first = index
        var last = index
        while (first > 0 && tokens[first - 1].phrase?.id == id) first--
        while (last < tokens.lastIndex && tokens[last + 1].phrase?.id == id) last++
        return first..last
    }

    /** The text of tokens `range`, without surrounding spaces, e.g. "Pierre précieuse". */
    fun textOf(range: IntRange): String =
        tokens.subList(range.first, range.last + 1).joinToString("") { it.text }.trim()

    /** The character range covering tokens `range`, for highlighting a selection. */
    fun charRange(range: IntRange): IntRange = starts[range.first] until starts[range.last] + tokens[range.last].text.length

    /** Token indexes of the words, in order. */
    val wordIndexes: List<Int> by lazy { tokens.indices.filter { tokens[it].termKey != null } }

    /**
     * The word token at a tapped offset. A tap on the right half of a word's
     * last letter reports the offset after it, so the token before is tried too.
     */
    fun wordAt(offset: Int): Int? =
        listOf(offset, offset - 1)
            .mapNotNull { tokenAt(it) }
            .firstOrNull { tokens[it].termKey != null }
}

/** One row of the reader: a sentence, or a heading. */
data class ReaderRow(
    val blockIndex: Int,
    val headingLevel: Int?,
    /** True for the first sentence of a block, which starts a new paragraph. */
    val startsBlock: Boolean,
    val content: TokenText,
) {
    /** The sentence's text without the space before it, e.g. for translation. */
    val sentence: String get() = content.text.trim()

    /** A stable key for this row within a chapter. */
    val key: String get() = "$blockIndex:${content.tokens.firstOrNull()?.sentence ?: 0u}"
}

/**
 * Splits a chapter into rows of one sentence each. A sentence's leading
 * space is dropped, since each sentence starts its own line.
 */
fun readerRows(blocks: List<ChapterBlock>): List<ReaderRow> =
    blocks.flatMapIndexed { blockIndex, block ->
        block.tokens
            .groupBy { it.sentence }
            .values
            .mapIndexedNotNull { i, sentence ->
                val trimmed = trimLeadingSpace(sentence)
                if (trimmed.isEmpty()) {
                    null
                } else {
                    ReaderRow(
                        blockIndex = blockIndex,
                        headingLevel = block.headingLevel?.toInt(),
                        startsBlock = i == 0,
                        content = TokenText(trimmed),
                    )
                }
            }
    }

/**
 * Drops the whitespace a sentence starts with: blank tokens, and the leading
 * spaces of the first punctuation token (e.g. " « " before dialogue).
 */
private fun trimLeadingSpace(tokens: List<Token>): List<Token> {
    val rest = tokens.dropWhile { it.termKey == null && it.text.isBlank() }
    val first = rest.firstOrNull() ?: return rest
    if (first.termKey != null || !first.text.first().isWhitespace()) return rest
    return listOf(first.copy(text = first.text.trimStart())) + rest.drop(1)
}

/** The index of the first row in `block` or later, for resuming at a saved block. */
fun List<ReaderRow>.firstRowOf(block: Int): Int = indexOfFirst { it.blockIndex >= block }.coerceAtLeast(0)

/** A web dictionary link: `{term}` in the template replaced by the URL-encoded word. */
fun dictionaryLink(template: String, word: String): String? =
    template.takeIf { it.contains("{term}") }
        ?.replace("{term}", URLEncoder.encode(word, "UTF-8").replace("+", "%20"))

/** True if this token is a word. */
val Token.isWord: Boolean get() = termKey != null
