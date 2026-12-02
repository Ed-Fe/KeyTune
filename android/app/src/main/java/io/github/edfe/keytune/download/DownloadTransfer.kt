package io.github.edfe.keytune.download

import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.net.Http
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL

/** Quem conta o que chegou de um download; [add] lança uma exceção para parar quando ele é cancelado. */
internal interface TransferProgress {
    var total: Long?
    fun add(bytes: Int)
}

/**
 * A transferência de um download: acha o endereço do que baixar (o áudio de um vídeo do
 * YouTube ou um endereço direto) e copia para o arquivo, contando o que chega.
 */
internal class DownloadTransfer(private val session: () -> String?) {
    /** De onde vem o arquivo; o áudio do YouTube vem em pedaços ([inPieces]). */
    class Source(val url: String, val headers: Map<String, String>, val mime: String?, val inPieces: Boolean)

    fun source(request: MediaDownloads.Request): Source {
        val videoId = request.videoId
        if (videoId != null) {
            val audio = KeyTubeExtractor.resolveAudio(videoId, session())
            if (audio.isLive) throw KeyTubeException(KeyTubeException.Reason.LIVE)
            return Source(audio.url, audio.headers, DownloadNames.youTubeMime(audio.url), inPieces = true)
        }
        val url = request.url ?: throw IOException("nothing to download")
        return Source(url, mapOf("User-Agent" to Http.USER_AGENT), request.mime, inPieces = false)
    }

    /**
     * Copia o áudio. O do YouTube vem em pedaços (`Range`), como o player pede: um pedido
     * só costuma ser freado. O resto vem de uma vez.
     */
    fun copy(source: Source, output: OutputStream, progress: TransferProgress) {
        if (!source.inPieces) {
            request(source, null).use { (connection, input) ->
                if (connection.responseCode !in 200..299) throw IOException("HTTP ${connection.responseCode}")
                progress.total = connection.contentLengthLong.takeIf { it > 0 }
                pump(input, output, progress)
            }
            return
        }
        var start = 0L
        var total: Long? = null
        while (total == null || start < total) {
            val end = start + PIECE - 1
            request(source, "bytes=$start-$end").use { (connection, input) ->
                when (connection.responseCode) {
                    206 -> {
                        total = DownloadNames.totalFromContentRange(connection.getHeaderField("Content-Range"))
                            ?: throw IOException("missing Content-Range")
                        progress.total = total
                        val copied = pump(input, output, progress)
                        if (copied <= 0) throw IOException("empty piece")
                        start += copied
                    }
                    in 200..299 -> {
                        // O servidor mandou tudo de uma vez.
                        progress.total = connection.contentLengthLong.takeIf { it > 0 }
                        pump(input, output, progress)
                        return
                    }
                    416 -> return
                    else -> throw IOException("HTTP ${connection.responseCode}")
                }
            }
        }
    }

    /** Copia com a contagem e a checagem do cancelar a cada bloco. */
    private fun pump(input: InputStream, output: OutputStream, progress: TransferProgress): Long {
        val buffer = ByteArray(BUFFER)
        var copied = 0L
        while (true) {
            val read = input.read(buffer)
            if (read < 0) return copied
            output.write(buffer, 0, read)
            copied += read
            progress.add(read)
        }
    }

    private class Open(val connection: HttpURLConnection, val input: InputStream) : AutoCloseable {
        operator fun component1() = connection
        operator fun component2() = input
        override fun close() {
            runCatching { input.close() }
            connection.disconnect()
        }
    }

    private fun request(source: Source, range: String?): Open {
        val connection = URL(source.url).openConnection() as HttpURLConnection
        connection.connectTimeout = TIMEOUT_MS
        connection.readTimeout = TIMEOUT_MS
        source.headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
        if (range != null) connection.setRequestProperty("Range", range)
        val code = connection.responseCode
        val input = (if (code >= 400) connection.errorStream else connection.inputStream) ?: java.io.ByteArrayInputStream(ByteArray(0))
        return Open(connection, input)
    }

    private companion object {
        const val PIECE = 4L * 1024 * 1024
        const val BUFFER = 64 * 1024
        const val TIMEOUT_MS = 30_000
    }
}
