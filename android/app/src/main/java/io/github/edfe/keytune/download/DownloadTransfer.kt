package io.github.edfe.keytune.download

import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.net.Http
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL

/** Quem conta o que chegou; [add] verifica o cancelamento inclusive com zero bytes. */
internal interface TransferProgress {
    var total: Long?
    fun add(bytes: Int)
}

internal class DownloadTransfer(private val session: () -> String?) {
    class Source(
        val url: String,
        val headers: Map<String, String>,
        val mime: String?,
        val inPieces: Boolean,
        val extension: String? = null,
    )

    data class Plan(
        val primary: Source,
        val companionAudio: Source? = null,
        val heightFallback: Boolean = false,
        val actualHeight: Int? = null,
    )

    fun plan(request: MediaDownloads.Request): Plan {
        val videoId = request.videoId
        if (videoId != null) {
            val options = request.options
            val stream = KeyTubeExtractor.resolveDownload(
                videoId, session(), options.kind == DownloadKind.VIDEO,
                options.videoHeight, options.audioQuality == DownloadAudioQuality.M4A,
            )
            fun KeyTubeExtractor.DownloadStream.source() = Source(url, headers, mime, true, extension)
            return Plan(
                stream.primary.source(), stream.companionAudio?.source(),
                options.kind == DownloadKind.VIDEO && options.videoHeight > 0 && stream.height != options.videoHeight,
                stream.height,
            )
        }
        val url = request.url ?: throw IOException("nothing to download")
        val extension = DownloadNames.extensionFor(request.mime, url).takeIf {
            it != "mp3" || request.mime?.substringBefore(';')?.trim()?.lowercase() in setOf("audio/mpeg", "audio/mp3") ||
                url.substringBefore('?').substringBefore('#').endsWith(".mp3", ignoreCase = true)
        }
        return Plan(Source(url, mapOf("User-Agent" to Http.USER_AGENT), request.mime, false, extension))
    }

    /**
     * Ranged requests can resume a short read at the exact written byte. Do not append a full
     * response, and do not mistake unexpected 416 or EOF for a finished download.
     */
    fun copy(source: Source, output: OutputStream, progress: TransferProgress) {
        var start = 0L
        var total: Long? = null
        var etag: String? = null
        var retries = 0
        while (true) {
            progress.add(0)
            val end = if (source.inPieces) start + minOf(PIECE - 1, Long.MAX_VALUE - start) else null
            try {
                withConnection(source, end?.let { "bytes=$start-$it" }, etag) { connection ->
                    val code = network { connection.responseCode }
                    val contentLength = connection.contentLengthLong.takeIf { it >= 0 }
                    val nextEtag = connection.getHeaderField("ETag")?.takeUnless { it.startsWith("W/") }
                    if (etag != null && nextEtag != null && nextEtag != etag) throw IOException("media changed during transfer")
                    if (etag == null) etag = nextEtag
                    val contentEncoding = connection.getHeaderField("Content-Encoding")
                    if (contentEncoding != null && !contentEncoding.equals("identity", ignoreCase = true)) {
                        throw IOException("unexpected Content-Encoding")
                    }
                    when (code) {
                        206 -> {
                            if (end == null) throw IOException("unexpected partial response")
                            val range = MediaByteRange.parse(connection.getHeaderField("Content-Range"), start, end, total)
                            val size = range.last - range.first + 1
                            if (contentLength != null && contentLength != size) throw IOException("incorrect partial Content-Length")
                            total = range.total
                            progress.total = total
                            val copied = network { connection.inputStream }.let {
                                pump(it, output, progress, size) { count -> start += count }
                            }
                            if (copied < size) throw RetryableTransfer(EOFException("short partial response"))
                        }
                        200 -> {
                            if (start != 0L) throw IOException("server ignored the resume range")
                            if (total != null && total != contentLength) throw IOException("media size changed during transfer")
                            progress.total = contentLength
                            val copied = network { connection.inputStream }.let {
                                pump(it, output, progress, contentLength) { count -> start += count }
                            }
                            if (copied == 0L || (contentLength != null && copied != contentLength)) {
                                throw EOFException("empty or short download")
                            }
                            return
                        }
                        416 -> throw IOException("requested range rejected (${connection.getHeaderField("Content-Range")})")
                        408, 429, 500, 502, 503, 504 -> throw RetryableTransfer(IOException("HTTP $code"))
                        else -> throw IOException("HTTP $code")
                    }
                }
                if (start == total) return
                retries = 0
            } catch (failure: RetryableTransfer) {
                progress.add(0)
                if (!source.inPieces || start == total || retries++ >= MAX_RETRIES) throw failure.failure
            }
        }
    }

    private fun pump(
        input: InputStream, output: OutputStream, progress: TransferProgress, expected: Long?, record: (Int) -> Unit,
    ): Long {
        val buffer = ByteArray(BUFFER)
        var copied = 0L
        while (true) {
            progress.add(0)
            val read = network { input.read(buffer) }
            if (read < 0) return copied
            if (read == 0 || (expected != null && read > expected - copied)) throw IOException("invalid media response size")
            output.write(buffer, 0, read)
            copied += read
            record(read)
            progress.add(read)
        }
    }

    private class RetryableTransfer(val failure: IOException) : IOException(failure)
    private inline fun <T> network(block: () -> T): T = try {
        block()
    } catch (failure: IOException) {
        throw RetryableTransfer(failure)
    }

    private inline fun withConnection(
        source: Source, range: String?, etag: String?, work: (HttpURLConnection) -> Unit,
    ) {
        val url = URL(source.url)
        if (url.protocol != "https" && url.protocol != "http") throw IOException("unsupported media URL")
        val connection = url.openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            source.headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
            connection.setRequestProperty("Accept-Encoding", "identity")
            if (range != null) {
                connection.setRequestProperty("Range", range)
                if (etag != null) connection.setRequestProperty("If-Range", etag)
            }
            work(connection)
        } finally {
            connection.disconnect()
        }
    }

    private companion object {
        const val PIECE = 4L * 1024 * 1024
        const val BUFFER = 64 * 1024
        const val TIMEOUT_MS = 30_000
        const val MAX_RETRIES = 3
    }
}

internal data class MediaByteRange(val first: Long, val last: Long, val total: Long) {
    companion object {
        private val PATTERN = Regex("bytes ([0-9]+)-([0-9]+)/([0-9]+)", RegexOption.IGNORE_CASE)

        fun parse(header: String?, start: Long, end: Long, knownTotal: Long?): MediaByteRange {
            val parts = PATTERN.matchEntire(header?.trim().orEmpty())?.groupValues
                ?: throw IOException("invalid Content-Range")
            val first = parts[1].toLongOrNull() ?: throw IOException("invalid range start")
            val last = parts[2].toLongOrNull() ?: throw IOException("invalid range end")
            val total = parts[3].toLongOrNull() ?: throw IOException("invalid media size")
            if (first != start || last < first || last > end || last >= total || (knownTotal != null && knownTotal != total)) {
                throw IOException("unexpected Content-Range")
            }
            return MediaByteRange(first, last, total)
        }
    }
}
