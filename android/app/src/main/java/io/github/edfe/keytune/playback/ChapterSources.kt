package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import io.github.edfe.keytune.core.ChapterReader
import io.github.edfe.keytune.net.Http
import java.io.Closeable
import java.io.FileInputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer

/**
 * De onde o [ChapterReader] lê os pedaços do arquivo: um arquivo do aparelho (`content://`
 * ou `file://`) ou um endereço da internet (um episódio de podcast), pedido aos pedaços com
 * `Range`, sem baixar o episódio inteiro.
 */
internal object ChapterSources {
    fun open(context: Context, uri: Uri): ChapterSource? = when (uri.scheme?.lowercase()) {
        "content", "file" -> FileSource.open(context, uri)
        "http", "https" -> HttpSource(uri.toString())
        else -> null
    }
}

internal interface ChapterSource : ChapterReader.Source, Closeable

private class FileSource(private val input: FileInputStream, private val descriptor: Closeable) : ChapterSource {
    private val channel = input.channel
    override val size: Long = channel.size()

    override fun read(offset: Long, length: Int): ByteArray {
        if (offset >= size || length <= 0) return ByteArray(0)
        val buffer = ByteBuffer.allocate(minOf(length.toLong(), size - offset).toInt())
        var position = offset
        while (buffer.hasRemaining()) {
            val read = channel.read(buffer, position)
            if (read <= 0) break
            position += read
        }
        return buffer.array().copyOf(buffer.position())
    }

    override fun close() {
        input.close()
        descriptor.close()
    }

    companion object {
        fun open(context: Context, uri: Uri): FileSource? {
            val descriptor = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
            return FileSource(FileInputStream(descriptor.fileDescriptor), descriptor)
        }
    }
}

/**
 * Um arquivo da internet lido aos pedaços de [BLOCK] bytes, guardados para não pedir o
 * mesmo pedaço duas vezes. Um servidor que não aceita `Range` faz a leitura parar no
 * primeiro pedaço: o leitor de capítulos só recebe o começo e desiste sozinho.
 */
private class HttpSource(private val url: String) : ChapterSource {
    private val blocks = HashMap<Long, ByteArray>()
    private var total: Long = -1
    private var requests = 0

    override val size: Long
        get() {
            if (total < 0) block(0)
            return total.coerceAtLeast(0)
        }

    override fun read(offset: Long, length: Int): ByteArray {
        val result = java.io.ByteArrayOutputStream()
        var position = offset
        val end = offset + length
        while (position < end) {
            val start = position / BLOCK * BLOCK
            val bytes = block(start) ?: break
            val from = (position - start).toInt()
            if (from >= bytes.size) break
            val count = minOf(bytes.size - from, (end - position).toInt())
            result.write(bytes, from, count)
            position += count
            if (bytes.size < BLOCK) break
        }
        return result.toByteArray()
    }

    private fun block(start: Long): ByteArray? {
        blocks[start]?.let { return it }
        if (total in 0..start) return null
        if (++requests > MAX_REQUESTS) throw IOException("too many range requests")
        val bytes = fetch(start) ?: return null
        blocks[start] = bytes
        return bytes
    }

    private fun fetch(start: Long): ByteArray? {
        var current = URL(url)
        repeat(MAX_REDIRECTS + 1) {
            if (current.protocol != "http" && current.protocol != "https") throw IOException("unsupported protocol")
            val connection = current.openConnection() as HttpURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.connectTimeout = TIMEOUT_MS
                connection.readTimeout = TIMEOUT_MS
                connection.setRequestProperty("User-Agent", Http.USER_AGENT)
                connection.setRequestProperty("Range", "bytes=$start-${start + BLOCK - 1}")
                val code = connection.responseCode
                if (code in 300..399) {
                    current = URL(current, connection.getHeaderField("Location") ?: throw IOException("redirect without location"))
                    return@repeat
                }
                when (code) {
                    206 -> {
                        total = connection.getHeaderField("Content-Range")?.substringAfterLast('/')?.toLongOrNull() ?: total
                    }
                    200 -> {
                        // Sem Range: o servidor manda o arquivo todo. Fica só com o começo.
                        if (start > 0) return null
                        total = BLOCK.toLong()
                    }
                    else -> throw IOException("HTTP $code")
                }
                return connection.inputStream.use { input ->
                    val buffer = ByteArray(BLOCK)
                    var filled = 0
                    while (filled < BLOCK) {
                        val read = input.read(buffer, filled, BLOCK - filled)
                        if (read < 0) break
                        filled += read
                    }
                    buffer.copyOf(filled)
                }
            } finally {
                connection.disconnect()
            }
        }
        throw IOException("too many redirects")
    }

    override fun close() = blocks.clear()

    companion object {
        const val BLOCK = 64 * 1024
        const val MAX_REQUESTS = 64
        const val MAX_REDIRECTS = 5
        const val TIMEOUT_MS = 15_000
    }
}
