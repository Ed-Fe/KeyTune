package io.github.edfe.keytune.download

import android.content.Context
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.keytube.InnerTubePlayer
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.StreamHeaders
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
import kotlinx.coroutines.CancellationException

/** Quem conta o que chegou; [add] verifica o cancelamento inclusive com zero bytes. */
internal interface TransferProgress {
    var total: Long?
    fun add(bytes: Int)
    /** For a stream that comes in segments, whose size in bytes is unknown: how many arrived. */
    fun parts(done: Int, total: Int) = Unit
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
        KeyTubeException.Reason.DOWNLOAD_FORMAT, KeyTubeException.Reason.BOT_CHECK,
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
        /** An HLS/DASH stream's segment URLs, in play order, fetched and concatenated instead of [url]. */
        val fragments: List<String>? = null,
    )

    data class Plan(
        val primary: Source,
        val companionAudio: Source? = null,
        val heightFallback: Boolean = false,
        val actualHeight: Int? = null,
        val primaryHasVideo: Boolean = false,
        val resolvedTitle: String? = null,
    )

    /**
     * The same single-request, no-account resolve the fast playback path uses
     * ([InnerTubePlayer]), tried before [plan]'s heavier NewPipeExtractor call and well before
     * [resolvedPlan]'s yt-dlp: it is quicker, and on a network where YouTube asks the account's
     * own cookie-authenticated client to confirm it is not a robot, it is often the only one
     * that is not blocked at all. Audio only (it never resolves a muxed video stream) and never
     * for a live stream, which [plan] already handles with an HLS-capable source. `null` when it
     * cannot resolve the track, so the caller falls through to [plan] exactly as before.
     */
    fun fastPlan(videoId: String, options: DownloadOptions): Plan? {
        // It picks the best track in any format; [plan] is the one that can ask for a native M4A.
        if (options.kind == DownloadKind.VIDEO || options.audioQuality == DownloadAudioQuality.M4A) return null
        val audio = try {
            InnerTubePlayer.resolve(videoId)
        } catch (error: CancellationException) {
            throw error
        } catch (_: Exception) {
            null
        } ?: return null
        if (audio.isLive || audio.isHls) return null
        val mime = DownloadNames.youTubeMime(audio.url) ?: return null
        val extension = DownloadNames.extensionFor(mime, audio.url)
        return Plan(Source(audio.url, audio.headers, mime, inPieces = true, extension = extension))
    }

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
            // Never the account's cookies for a page outside YouTube.
            cookieHeader = request.videoId?.let { session() },
        )
        return Plan(
            sourceOf(result.primary, video), result.companionAudio?.let { sourceOf(it, video) },
            heightFallback = video && options.videoHeight > 0 && result.height != options.videoHeight,
            actualHeight = result.height,
            // Joined HLS segments are a transport stream even when they carry only sound, so their
            // audio is always copied out into a proper container, as with a muxed file.
            primaryHasVideo = result.primary.hasVideo || result.primary.isHls,
            resolvedTitle = result.title?.takeIf { request.resolvePage && it.isNotBlank() },
        )
    }

    /**
     * What to fetch for a stream yt-dlp resolved. Its own function on purpose: as an extension
     * inside [resolvedPlan], a bare `url` meant that function's page address, and the download
     * fetched the YouTube page instead of the media.
     */
    internal fun sourceOf(stream: YtDlpResolver.Stream, video: Boolean): Source {
        if (stream.isHls && !video) {
            return Source(stream.url, stream.headers, null, inPieces = false, fragments = hlsSegments(stream.url, stream.headers))
        }
        if (stream.fragments.isNullOrEmpty() && (stream.isHls || isDownloadManifest(stream.url, stream.mime))) {
            throw UnsupportedDownloadStream()
        }
        return Source(
            stream.url, stream.headers, stream.mime, inPieces = servesPieces(stream.url),
            extension = stream.extension, fragments = stream.fragments,
        )
    }

    /** YouTube's servers slow down a whole-file request; elsewhere, ranges may not even work. */
    private fun servesPieces(url: String): Boolean =
        StreamHeaders.isVideoServer(runCatching { URL(url).host }.getOrNull()?.lowercase())

    private fun isDownloadManifest(url: String, mime: String?): Boolean {
        val path = url.substringBefore('?').substringBefore('#').lowercase()
        val type = mime?.substringBefore(';')?.trim()?.lowercase()
        return path.endsWith(".m3u8") || path.endsWith(".m3u") || path.endsWith(".mpd") ||
            type?.contains("mpegurl") == true || type == "application/dash+xml"
    }

    /** The segments of the HLS playlist at [url], resolved against the address that answered. */
    internal fun hlsSegments(url: String, headers: Map<String, String>): List<String> {
        val quiet = object : TransferProgress {
            override var total: Long? = null
            override fun add(bytes: Int) = Unit
        }
        var segments: List<String>? = null
        withConnection(Source(url, headers, null, inPieces = false), null, null, quiet) { connection, code ->
            if (code != 200) throw DownloadHttpFailure(code)
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(BUFFER)
            connection.inputStream.use { input ->
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    out.write(buffer, 0, read)
                    if (out.size() > MAX_PLAYLIST_BYTES) throw IOException("HLS playlist is too large")
                }
            }
            val text = out.toString("UTF-8")
            if (!text.removePrefix("\uFEFF").trimStart().startsWith("#EXTM3U")) {
                throw IOException("expected an HLS playlist, got ${describe(connection)}, ${out.size()} bytes")
            }
            segments = HlsSegments.parse(text, connection.url.toExternalForm())
        }
        return checkNotNull(segments)
    }

    /**
     * [source]'s bytes, or, when it carries [Source.fragments], each segment's bytes fetched and
     * written one after another in that order. A fragmented YouTube stream (fMP4 init+media, or
     * MPEG-TS) is designed to be read back exactly that way, so no remuxing step follows: the
     * concatenation itself is the whole file.
     */
    fun copy(source: Source, output: OutputStream, progress: TransferProgress) {
        val fragments = source.fragments
        if (fragments.isNullOrEmpty()) {
            copyOne(source, output, progress)
            return
        }
        // Each segment only knows its own size; shown as the total it would make the percentage jump.
        val whole = object : TransferProgress {
            override var total: Long?
                get() = null
                set(_) = Unit
            override fun add(bytes: Int) = progress.add(bytes)
        }
        fragments.forEachIndexed { index, fragmentUrl ->
            progress.parts(index, fragments.size)
            copySegment(Source(fragmentUrl, source.headers, source.mime, inPieces = false), output, whole)
        }
    }

    /**
     * One segment, written only once it is whole. When the connection drops or the server answers
     * it empty or cut short, that one starts over, instead of losing the entire download.
     */
    private fun copySegment(segment: Source, output: OutputStream, progress: TransferProgress) {
        var retries = 0
        while (true) {
            val held = java.io.ByteArrayOutputStream()
            try {
                copyOne(segment, held, progress)
            } catch (failure: IOException) {
                progress.add(0) // Cancelado: sai daqui, sem tentar de novo.
                val permanent = failure is UnsupportedDownloadStream || failure is ProtocolException || failure is SSLException ||
                    (failure is DownloadHttpFailure && failure.status !in RETRY_STATUS)
                if (permanent || retries++ >= MAX_RETRIES) throw failure
                continue
            }
            held.writeTo(output)
            return
        }
    }

    /**
     * Ranged requests can resume a short read at the exact written byte. Do not append a full
     * response, and do not mistake unexpected 416 or EOF for a finished download.
     */
    private fun copyOne(source: Source, output: OutputStream, progress: TransferProgress) {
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
                    // A media host that rejects the request (throttling, an expired signature) can
                    // redirect to an ordinary page instead of answering with an error status.
                    val contentType = connection.contentType?.substringBefore(';')?.trim()?.lowercase()
                    if (code in 200..299 && contentType != null && (contentType.contains("html") || contentType.contains("json"))) {
                        throw RetryableTransfer(IOException("expected media, got ${describe(connection)}"))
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
                        in RETRY_STATUS -> throw RetryableTransfer(DownloadHttpFailure(code))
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
                // Só o começo diz se um "text/plain" é uma página ou um áudio mal identificado.
                if (text.startsWith("<!doctype html", ignoreCase = true) || text.startsWith("<html", ignoreCase = true)) {
                    throw RetryableTransfer(IOException("expected media, got a page"))
                }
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

    /** Who answered and with what, for the log: only the site's name, never the address. */
    private fun describe(connection: HttpURLConnection): String {
        val site = connection.url.host.split('.').takeLast(2).joinToString(".")
        return "${connection.contentType?.substringBefore(';')} from $site"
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
        val RETRY_STATUS = setOf(408, 429, 500, 502, 503, 504)
        const val MAX_PLAYLIST_BYTES = 8 * 1024 * 1024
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
