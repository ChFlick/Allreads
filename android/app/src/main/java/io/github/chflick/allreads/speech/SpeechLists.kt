package io.github.chflick.allreads.speech

import java.io.File

/**
 * Lists fetched from voice services (models, voices), kept in the app's cache
 * directory so Settings shows them at once next time, while a fresh copy is
 * fetched. Rows of text fields, one row per line; the key holds no secret
 * (only a hash of the API key).
 */
class SpeechLists(cacheDir: File) {
    private val dir = File(cacheDir, "speech-lists")

    private fun file(key: String) = File(dir, "${key.hashCode().toUInt()}.tsv")

    /** The rows stored under [key], or null when none are, or they are older than [maxAgeMillis]. */
    fun read(key: String, maxAgeMillis: Long = Long.MAX_VALUE): List<List<String>>? {
        val file = file(key)
        if (!file.isFile || System.currentTimeMillis() - file.lastModified() > maxAgeMillis) return null
        return runCatching {
            file.readLines().filter { it.isNotEmpty() }.map { line -> line.split('\t').map(::unescape) }
        }.getOrNull()
    }

    fun write(key: String, rows: List<List<String>>) {
        runCatching {
            dir.mkdirs()
            file(key).writeText(rows.joinToString("\n") { row -> row.joinToString("\t", transform = ::escape) })
        }
    }

    private fun escape(text: String) = text.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")

    private fun unescape(text: String): String {
        val out = StringBuilder()
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c == '\\' && i + 1 < text.length) {
                when (text[i + 1]) {
                    't' -> out.append('\t')
                    'n' -> out.append('\n')
                    else -> out.append(text[i + 1])
                }
                i += 2
            } else {
                out.append(c)
                i++
            }
        }
        return out.toString()
    }

    companion object {
        const val DAY_MILLIS = 24L * 60 * 60 * 1000
    }
}
