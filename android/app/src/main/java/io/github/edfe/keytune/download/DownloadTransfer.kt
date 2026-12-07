package io.github.edfe.keytune.download

import android.content.Context
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.net.YtDlpResolver
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.net.Http
import java.io.BufferedInputStream
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.ProtocolException
import javax.net.ssl.SSLException

/** Quem conta o que chegou; [add] verifica o cancelamento inclusive com zero bytes. */
internal interface TransferProgress {
    var total: Long?
    fun add(bytes: Int)
}

internal class DownloadHttpFailure(val status: Int, val fromYouTubeCdn: Boolean = false) : IOException("HTTP $status")
internal class UnsupportedDownloadStream : IOException("Adaptive manifest downloads are not supported")

/** Failures from the native extractor/transfer only, not from local processing or saving. */
internal fun shouldRetryNativeDownload(failure: Exception): Boolean {
    if (generateSequence<Throwable>(failure) { it.cause }.take(8).any {
        it is SSLException || it is ProtocolException || it is SecurityException
    }) return false
    val reason = KeyTubeException.reasonOf(failure)
    if (reason != null) return reason in setOf(
        KeyTubeException.Reason.NETWORK, KeyTubeException.Reason.NO_AUDIO, KeyTubeException.Reason.FAILED,
        KeyTubeException.Reason.DOWNLOAD_FORMAT,
    )
    return when (failure) {
        is DownloadHttpFailure -> failure.status in setOf(408, 416, 429, 500, 502, 503, 504) ||
            (failure.status == 403 && failure.fromYouTubeCdn)
        is UnsupportedDownloadStream -> false
        else -> failure is IOException
    }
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
        val primaryHasVideo: Boolean = false,
        val resolvedTitle: String? = null,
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
        val directVideo = request.videoAllowed && !request.resolvePage
        val rawExtension = MediaTypes.extensionOf(url.substringBefore('?').substringBefore('#').substringAfterLast('/'))
        val extension = if (directVideo) {
            rawExtension.takeIf { it in MediaTypes.VIDEO_EXTENSIONS } ?: when (request.mime) {
                "video/mp4" -> "mp4"
                "video/webm" -> "webm"
                "video/x-matroska" -> "mkv"
                "video/quicktime" -> "mov"
                "video/mp2t" -> "ts"
                else -> null
            }
        } else DownloadNames.extensionFor(request.mime, url).takeIf {
            it != "mp3" || request.mime?.substringBefore(';')?.trim()?.lowercase() in setOf("audio/mpeg", "audio/mp3") ||
                url.substringBefore('?').substringBefore('#').endsWith(".mp3", ignoreCase = true)
        }
        if (isDownloadManifest(url, request.mime)) throw UnsupportedDownloadStream()
        return Plan(Source(url, mapOf("User-Agent" to Http.USER_AGENT), request.mime, false, extension),
            primaryHasVideo = directVideo)
    }

    suspend fun resolvedPlan(context: Context, request: MediaDownloads.Request): Plan {
        val url = request.videoId?.let(YouTubeLinks::extractorUrl) ?: request.url
            ?: throw IOException("nothing to download")
        val options = request.options
        val video = options.kind == DownloadKind.VIDEO
        val result = YtDlpResolver.resolve(
            context, url, if (video) YtDlpResolver.Mode.DOWNLOAD_VIDEO else YtDlpResolver.Mode.DOWNLOAD_AUDIO,
            options.videoHeight.takeIf { video } ?: 0, options.audioQuality == DownloadAudioQuality.M4A,
        )
        fun YtDlpResolver.Stream.source(): Source {
            if (isHls || isDownloadManifest(url, mime)) throw UnsupportedDownloadStream()
            return Source(url, headers, mime, inPieces = false, extension = extension)
        }
        return Plan(
            result.primary.source(), result.companionAudio?.source(),
            heightFallback = video && options.videoHeight > 0 && result.height != options.videoHeight,
            actualHeight = result.height,
            primaryHasVideo = result.primary.hasVideo,
            resolvedTitle = result.title?.takeIf { request.resolvePage && it.isNotBlank() },
        )
    }

    private fun isDownloadManifest(url: String, mime: String?): Boolean {
        val path = url.substringBefore('?').substringBefore('#').lowercase()
        val type = mime?.substringBefore(';')?.trim()?.lowercase()
        return path.endsWith(".m3u8") || path.endsWith(".m3u") || path.endsWith(".mpd") ||
            type?.contains("mpegurl") == true || type == "application/dash+xml"
    }

    /**
     * Ranged requests can resume a short read at the exact written byte. Do not append a full
     * response, and do not mistake unexpected 416 or EOF for a finished download.
     */
    fun copy(source: Source, output: OutputStream, progress: TransferProgress) {
        var start = 0L
        var total: Long? = null
        var validator: Validator? = null
        var responseUrl: String? = null
        var retries = 0
        while (true) {
            progress.add(0)
            val end = if (source.inPieces) start + minOf(PIECE - 1, Long.MAX_VALUE - start) else null
            try {
                withConnection(source, end?.let { "bytes=$start-$it" }, validator, progress) { connection, code ->
                    if (code in 200..299) {
                        val currentUrl = connection.url.toExternalForm()
                        if (start != 0L && responseUrl != currentUrl) throw IOException("media address changed during transfer")
                        responseUrl = currentUrl
                        val nextEtag = connection.getHeaderField("ETag")?.takeUnless { it.startsWith("W/") }
                        if (validator?.url == currentUrl && nextEtag != null && nextEtag != validator?.etag) {
                            throw IOException("media changed during transfer")
                        }
                        if (validator?.url != currentUrl && start == 0L) {
                            validator = nextEtag?.let { Validator(currentUrl, it) }
                        }
                    }
                    if (code in 200..299 && isDownloadManifest(connection.url.toString(), connection.contentType)) {
                        throw UnsupportedDownloadStream()
                    }
                    val contentLength = connection.contentLengthLong.takeIf { it >= 0 }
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
                                it.use { input -> pump(input, output, progress, size, start == 0L) { count -> start += count } }
                            }
                            if (copied < size) throw RetryableTransfer(EOFException("short partial response"))
                        }
                        200 -> {
                            if (start != 0L) throw IOException("server ignored the resume range")
                            if (total != null && total != contentLength) throw IOException("media size changed during transfer")
                            progress.total = contentLength
                            val copied = network { connection.inputStream }.let {
                                it.use { input -> pump(input, output, progress, contentLength, true) { count -> start += count } }
                            }
                            if (copied == 0L || (contentLength != null && copied != contentLength)) {
                                throw EOFException("empty or short download")
                            }
                            return
                        }
                        408, 429, 500, 502, 503, 504 -> throw RetryableTransfer(DownloadHttpFailure(code))
                        else -> {
                            // A public signed media URL can expire independently of the YouTube watch page.
                            val host = connection.url.host.lowercase().trimEnd('.')
                            throw DownloadHttpFailure(code, host == "googlevideo.com" || host.endsWith(".googlevideo.com"))
                        }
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
        body: InputStream, output: OutputStream, progress: TransferProgress, expected: Long?, firstPart: Boolean,
        record: (Int) -> Unit,
    ): Long {
        val input = if (firstPart) {
            // Some servers send HLS as octet-stream under extensionless URLs.
            BufferedInputStream(body).apply {
                val prefix = ByteArray(96)
                mark(prefix.size)
                var count = 0
                while (count < prefix.size) {
                    progress.add(0)
                    val read = network { read(prefix, count, prefix.size - count) }
                    if (read <= 0) break
                    count += read
                }
                val text = prefix.decodeToString(endIndex = count).trimStart { it.isWhitespace() || it == '\ufeff' }
                if (text.startsWith("#EXTM3U") || text.startsWith("<MPD") ||
                    (text.startsWith("<?xml") && "<MPD" in text)
                ) throw UnsupportedDownloadStream()
                reset()
            }
        } else body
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

    private data class Validator(val url: String, val etag: String)

    private inline fun withConnection(
        source: Source, range: String?, validator: Validator?, progress: TransferProgress,
        work: (HttpURLConnection, Int) -> Unit,
    ) {
        var url = checkedUrl(source.url)
        var includeSourceHeaders = true
        var redirects = 0
        while (true) {
            progress.add(0)
            val connection = url.openConnection() as HttpURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.connectTimeout = TIMEOUT_MS
                connection.readTimeout = TIMEOUT_MS
                if (includeSourceHeaders) {
                    source.headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
                }
                connection.setRequestProperty("Accept-Encoding", "identity")
                if (range != null) {
                    connection.setRequestProperty("Range", range)
                    validator?.takeIf { it.url == url.toExternalForm() }?.let {
                        connection.setRequestProperty("If-Range", it.etag)
                    }
                }
                val code = network { connection.responseCode }
                if (code !in REDIRECT_CODES) {
                    work(connection, code)
                    return
                }
                if (redirects++ >= MAX_REDIRECTS) throw ProtocolException("Too many media redirects")
                val location = connection.getHeaderField("Location")
                    ?.takeIf { it.isNotBlank() } ?: throw ProtocolException("Missing media redirect location")
                val next = checkedUrl(location, url)
                if (url.protocol == "https" && next.protocol != "https") throw ProtocolException("Insecure media redirect")
                includeSourceHeaders = includeSourceHeaders && sameOrigin(url, next)
                url = next
            } finally {
                connection.disconnect()
            }
        }
    }

    private fun checkedUrl(address: String, base: URL? = null): URL {
        try {
            val url = URL(base, address)
            val uri = url.toURI()
            if (url.protocol in setOf("https", "http") && uri.host != null && uri.rawUserInfo == null &&
                (url.port == -1 || url.port in 1..65535) && !uri.isOpaque
            ) return url
        } catch (_: Exception) {
            // Do not include a signed media URL or redirect location in an exception.
        }
        throw ProtocolException("Unsupported media URL")
    }

    private fun sameOrigin(left: URL, right: URL): Boolean =
        left.protocol == right.protocol && left.host.equals(right.host, ignoreCase = true) &&
            effectivePort(left) == effectivePort(right)

    private fun effectivePort(url: URL): Int = if (url.port == -1) url.defaultPort else url.port

    private companion object {
        const val PIECE = 4L * 1024 * 1024
        const val BUFFER = 64 * 1024
        const val TIMEOUT_MS = 30_000
        const val MAX_RETRIES = 3
        const val MAX_REDIRECTS = 5
        val REDIRECT_CODES = setOf(301, 302, 303, 307, 308)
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
