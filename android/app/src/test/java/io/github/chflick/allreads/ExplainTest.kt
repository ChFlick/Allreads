package io.github.chflick.allreads

import io.github.chflick.allreads.data.Repository
import io.github.chflick.allreads.ui.reader.asNotes
import java.net.ServerSocket
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import uniffi.allreads_ffi.AiProviderKind
import uniffi.allreads_ffi.ExplainInput
import uniffi.allreads_ffi.ExplainKind
import uniffi.allreads_ffi.ExplainListener
import uniffi.allreads_ffi.Explanation

/** "Explain" from Kotlin through the real core, against a local stand-in for the AI service. */
class ExplainTest {
    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun anExplanationIsAskedOnceAndCached() = runBlocking {
        var requests = 0
        val server = ServerSocket(0)
        val reply = """{"choices":[{"message":{"content":"{\"natural\":\"while you're at it\",\"expression\":\"A casual idiom.\"}"}}]}"""
        serve(server, reply, "application/json") { requests++ }
        try {
            val repository = Repository(temp.newFolder("data"))
            val provider = AiProviderKind.OpenAiCompatible("http://127.0.0.1:${server.localPort}")
            val input = ExplainInput(
                ExplainKind.PHRASE,
                "tant que tu y es",
                "Et pourquoi pas, tant que tu y es !",
                "Et pourquoi pas, tant que tu y es ! rigole Geoffroy.",
                "fr",
                "en",
            )
            val first = repository.explain(input, provider, listOf("some/model:free"), "key", fresh = false)
            assertEquals("while you're at it", first.natural)
            assertEquals(first, repository.explain(input, provider, listOf("some/model:free"), "key", fresh = false))
            assertEquals(1, requests)
            val notes = first.asNotes()
            assertTrue(notes, notes.contains("while you're at it") && notes.contains("A casual idiom."))
        } finally {
            server.close()
        }
    }

    @Test
    fun pointsAndMarkedWordsAreReadFromTheText() {
        val lines = io.github.chflick.allreads.ui.reader.sectionLines("Intro.\n• *on* takes *a*\n\n• second")
        assertEquals(listOf(false to "Intro.", true to "*on* takes *a*", true to "second"), lines)
        val marked = io.github.chflick.allreads.ui.reader.markedWords("*on* takes *a", androidx.compose.ui.graphics.Color.Red)
        assertEquals("on takes *a", marked.text)
        assertEquals(1, marked.spanStyles.size)
    }
    /** Answers every request on [server] with [reply], reading the request's head and body first. */
    private fun serve(server: ServerSocket, reply: String, contentType: String, onRequest: () -> Unit) {
        thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    val input = it.getInputStream()
                    // The head, line by line, as bytes: the body's length is in bytes, not characters.
                    fun line(): String {
                        val bytes = java.io.ByteArrayOutputStream()
                        while (true) {
                            val b = input.read()
                            if (b < 0 || b == '\n'.code) break
                            if (b != '\r'.code) bytes.write(b)
                        }
                        return bytes.toString(Charsets.UTF_8)
                    }
                    var length = 0
                    while (true) {
                        val head = line()
                        if (head.isEmpty()) break
                        if (head.lowercase().startsWith("content-length:")) length = head.substringAfter(':').trim().toInt()
                    }
                    input.readNBytes(length)
                    onRequest()
                    val bytes = reply.toByteArray()
                    it.getOutputStream().write(
                        ("HTTP/1.1 200 OK\r\nContent-Type: $contentType\r\nContent-Length: ${bytes.size}\r\n" +
                            "Connection: close\r\n\r\n").toByteArray() + bytes,
                    )
                }
            }
        }
    }

    @Test
    fun aStreamedAnswerArrivesInPieces() = runBlocking {
        val server = ServerSocket(0)
        fun piece(text: String) = "data: {\"choices\":[{\"delta\":{\"content\":\"$text\"}}]}\n\n"
        val events = piece("## natural\\nwhile ") + piece("you're at it") + "data: [DONE]\n\n"
        serve(server, events, "text/event-stream") {}
        try {
            val repository = Repository(temp.newFolder("data"))
            val provider = AiProviderKind.OpenAiCompatible("http://127.0.0.1:${server.localPort}")
            val input = ExplainInput(ExplainKind.WORD, "es", "Tant que tu y es.", "", "fr", "en")
            val seen = mutableListOf<String>()
            val listener = object : ExplainListener {
                override fun onPartial(partial: Explanation): Boolean {
                    synchronized(seen) { seen += partial.natural }
                    return true
                }
            }
            val answer = repository.explainStreaming(input, provider, listOf("m"), "key", false, listener)
            assertEquals("while you're at it", answer.natural)
            assertEquals("while", seen.first())
            assertEquals("while you're at it", seen.last())
        } finally {
            server.close()
        }
    }
}
