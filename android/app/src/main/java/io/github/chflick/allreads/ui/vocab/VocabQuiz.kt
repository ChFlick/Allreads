package io.github.chflick.allreads.ui.vocab

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.allreads_ffi.VocabAnswer
import uniffi.allreads_ffi.VocabCheckSession
import uniffi.allreads_ffi.VocabMeaningAnswer
import uniffi.allreads_ffi.VocabMeaningQuestion
import uniffi.allreads_ffi.VocabResult
import uniffi.allreads_ffi.VocabWord

/**
 * Asks a vocabulary check one word at a time. The core hands out a band of
 * words at once; this keeps them in order and sends the band's answers back
 * in one call before asking for the next band. Once the yes/no words are
 * done, it asks the meaning questions `meaningQuestions` gives (from the
 * dictionary). Plain Kotlin, so JVM tests can run a whole check against the
 * real core.
 */
class VocabQuiz(
    private val session: VocabCheckSession,
    private val meaningQuestions: suspend (VocabCheckSession) -> List<VocabMeaningQuestion> = { emptyList() },
) {
    private val waiting = ArrayDeque<VocabWord>()
    private val answers = mutableListOf<VocabAnswer>()
    /** Meaning questions still to ask; null until the yes/no words are done. */
    private var meanings: ArrayDeque<VocabMeaningQuestion>? = null
    private val meaningAnswers = mutableListOf<VocabMeaningAnswer>()

    /** Words answered so far. */
    var answered: Int = 0
        private set

    /** The word to ask now, or null when the yes/no words are over. */
    suspend fun current(): VocabWord? {
        if (meanings != null) return null
        if (waiting.isEmpty()) {
            send()
            waiting.addAll(withContext(Dispatchers.IO) { session.nextWords() })
        }
        return waiting.firstOrNull()
    }

    /**
     * The meaning question to ask now, once [current] is null; null when the
     * check is over. The meaning step is optional: if its questions cannot be
     * made, the check goes straight to the result instead of failing.
     */
    suspend fun currentMeaning(): VocabMeaningQuestion? {
        val asking = meanings ?: run {
            send()
            val questions = try {
                meaningQuestions(session)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                emptyList()
            }
            ArrayDeque(questions).also { meanings = it }
        }
        return asking.firstOrNull()
    }

    /** Answers the current meaning question with the index of a choice, or null for "I don't know". */
    fun answerMeaning(choice: Int?) {
        val question = meanings?.removeFirstOrNull() ?: return
        meaningAnswers += VocabMeaningAnswer(question.rank, choice == question.right.toInt())
        answered++
    }

    /** True when the last answer can be taken back (a yes/no word still in this band). */
    val canGoBack: Boolean get() = answers.isNotEmpty() && meanings == null

    /** Takes back the last answer, so its word is asked again (a mis-tap). */
    fun goBack() {
        val last = answers.removeLastOrNull() ?: return
        waiting.addFirst(last.word)
        answered--
    }

    /** Answers the current word; the band's answers go to the core together. */
    fun answer(yes: Boolean) {
        val word = waiting.removeFirstOrNull() ?: return
        answers += VocabAnswer(word, yes)
        answered++
    }

    suspend fun result(): VocabResult {
        send()
        if (meaningAnswers.isNotEmpty()) {
            val batch = meaningAnswers.toList()
            meaningAnswers.clear()
            withContext(Dispatchers.IO) { session.answerMeanings(batch) }
        }
        return withContext(Dispatchers.IO) { session.result() }
    }

    /** Sends the answers given since the last call. */
    private suspend fun send() {
        if (answers.isEmpty()) return
        val batch = answers.toList()
        answers.clear()
        withContext(Dispatchers.IO) { session.answerAll(batch) }
    }

    companion object {
        /** About how many words a check asks, meaning questions included, for the progress bar. */
        const val TYPICAL_LENGTH = 71
    }
}

/** The source the core gives words a vocabulary check marked (`db::vocab_check::VOCABULARY_CHECK_SOURCE`). */
const val VOCABULARY_CHECK_SOURCE = "Vocabulary check"
