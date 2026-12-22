package io.github.edfe.keytune.net

import android.content.Context
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.io.IOException
import java.net.URI
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull
import org.foss.youtube.next.YoutubeDL
import org.foss.youtube.next.YoutubeDLRequest
import org.foss.youtube.next.YoutubeDLException
import org.json.JSONObject

/** Resolves public media URLs with the pinned Android fork. Media3/FFmpegKit own playback and conversion. */
object YtDlpResolver {
    enum class Mode { PLAYBACK, PLAYBACK_AUDIO, DOWNLOAD_AUDIO, DOWNLOAD_VIDEO }

    data class Stream(
        val url: String,
        val headers: Map<String, String>,
        val mime: String?,
        val extension: String?,
        val isHls: Boolean,
        val hasVideo: Boolean = false,
        /**
         * The individual segment URLs of an HLS/DASH stream, in play order, for a download to
         * fetch and concatenate in place of a single file. `url` itself stays the manifest
         * address and is unused once this is set. `null` for an ordinary single-file stream, or
         * when nothing requested a download (playback hands the manifest to the player instead).
         */
        val fragments: List<String>? = null,
    )

    data class Result(
        val title: String?,
        val primary: Stream,
        val companionAudio: Stream?,
        val height: Int?,
        val isLive: Boolean = false,
    )

    /** Why a resolve failed. Only this name may be logged: yt-dlp's own text can carry signed URLs. */
    internal enum class Failure { BOT_CHECK, COOKIES_EXPIRED, FORMAT_UNAVAILABLE, UNSUPPORTED_STREAM, NETWORK, TIMEOUT, OTHER }

    /** yt-dlp answered, but with a stream this app cannot use in the requested mode. */
    private class UnsupportedStream(message: String) : IOException(message)

    private const val TAG = "KeyTuneResolver"
    private const val COOKIE_FILE_PREFIX = "keytube_cookies_"
    /** Another resolve may be reading its own file, and none takes this long. */
    private const val STALE_COOKIE_MS = 5 * 60_000L
    private val workers = Semaphore(2)
    private val http = """[protocol~="^https?$"]"""
    private val hls = """[protocol~="^m3u8(_native)?$"]"""
    private val headersAllowed = mapOf(
        "user-agent" to "User-Agent", "referer" to "Referer", "origin" to "Origin", "accept" to "Accept",
    )

    /**
     * The client for signed-in playback, as on Windows. Downloads leave the choice to yt-dlp: this
     * one only offers HLS and a 360p file, while its own picks give separate audio and video.
     */
    private const val COOKIE_PLAYER_CLIENT = "web_safari"

    /**
     * Resolves [url]. For a download, a yt-dlp that hangs is dropped and asked once more: it
     * either answers in some 15 s or not at all, so a second try works where waiting does not.
     */
    suspend fun resolve(
        context: Context,
        url: String,
        mode: Mode,
        maxHeight: Int = 0,
        preferM4a: Boolean = false,
        cookieHeader: String? = null,
    ): Result {
        suspend fun attempt(cookie: String?): Result {
            if (mode == Mode.DOWNLOAD_AUDIO || mode == Mode.DOWNLOAD_VIDEO) {
                try {
                    return resolveOnce(context, url, mode, maxHeight, preferM4a, cookie)
                } catch (_: ResolverTimeout) {
                    // Tries again below.
                }
            }
            return resolveOnce(context, url, mode, maxHeight, preferM4a, cookie)
        }
        return try {
            attempt(cookieHeader)
        } catch (failure: ResolverFailure) {
            // A session YouTube no longer accepts must not take away what works without one.
            if (cookieHeader == null || failure.reason !in setOf(Failure.COOKIES_EXPIRED, Failure.BOT_CHECK)) throw failure
            try {
                attempt(null)
            } catch (again: IOException) {
                throw failure
            }
        }
    }

    internal class ResolverTimeout : IOException("Media resolver timed out")

    /** yt-dlp failed for [reason]; its own text is never carried, since it can have signed URLs. */
    internal class ResolverFailure(val reason: Failure) : IOException("Could not resolve a public media stream: $reason")

    private suspend fun resolveOnce(
        context: Context,
        url: String,
        mode: Mode,
        maxHeight: Int,
        preferM4a: Boolean,
        cookieHeader: String?,
    ): Result {
        val address = webUrl(url)?.toString() ?: throw IOException("Unsupported media address")
        deleteCookieFiles(context.applicationContext.cacheDir, System.currentTimeMillis() - STALE_COOKIE_MS)
        val cookieFile = cookieHeader?.let { writeNetscapeCookieFile(context.applicationContext.cacheDir, it) }
        val started = SystemClock.elapsedRealtime()
        // Never the exception itself: yt-dlp's output has URLs with ephemeral access tokens.
        fun logFailure(failure: Failure) {
            Log.w(TAG, "resolve failed: $failure, cookies=${cookieFile != null}, ${SystemClock.elapsedRealtime() - started} ms")
        }
        return try {
            withTimeoutOrNull(timeoutMs(mode)) {
                workers.withPermit {
                    try {
                        YoutubeDL.initializeLib(context.applicationContext)
                        val request = YoutubeDLRequest(address)
                            .addOption("--ignore-config")
                            .addOption("--no-plugin-dirs")
                            .addOption("--no-playlist")
                            .addOption("--no-progress")
                            .addOption("--skip-download")
                            .addOption("--socket-timeout", 9)
                            .addOption("--retries", 1)
                            .addOption("--extractor-retries", 1)
                            .addOption("--format", selector(mode, maxHeight, preferM4a, preferHls = isYouTube(address)))
                            .addOption("--dump-single-json")
                        if (cookieFile != null) {
                            request.addOption("--cookies", cookieFile.absolutePath)
                            if (mode == Mode.PLAYBACK || mode == Mode.PLAYBACK_AUDIO) {
                                request.addOption("--extractor-args", "youtube:player_client=$COOKIE_PLAYER_CLIENT")
                            }
                        }
                        val result = YoutubeDL.execute(request, processId = UUID.randomUUID())
                        val data = JSONObject(result.out)
                        parse(data, mode).also { logChoice(data) }
                    } catch (exc: CancellationException) {
                        throw exc
                    } catch (exc: Exception) {
                        val reason = classify(exc)
                        logFailure(reason)
                        throw ResolverFailure(reason)
                    }
                }
            } ?: run {
                logFailure(Failure.TIMEOUT)
                throw ResolverTimeout()
            }
        } finally {
            cookieFile?.delete()
        }
    }

    /** For Media3's synchronous loader only, never for click handlers or the main thread. */
    fun resolveBlocking(
        context: Context,
        url: String,
        mode: Mode,
        maxHeight: Int = 0,
        preferM4a: Boolean = false,
        cookieHeader: String? = null,
    ): Result = runBlocking { resolve(context, url, mode, maxHeight, preferM4a, cookieHeader) }

    /** Which format yt-dlp picked, never its address. */
    private fun logChoice(data: JSONObject) {
        fun safe(key: String) = data.text(key)?.takeIf { it.matches(Regex("[A-Za-z0-9_+.-]{1,40}")) } ?: "?"
        Log.i(TAG, "resolved format=${safe("format_id")} protocol=${safe("protocol")} ext=${safe("ext")} vcodec=${safe("vcodec")}")
    }

    private fun isYouTube(address: String): Boolean =
        webUrl(address)?.host?.lowercase()?.let { it == "youtube.com" || it.endsWith(".youtube.com") || it == "youtu.be" } == true

    /** How long one attempt may take; a download gets two ([resolve]). */
    internal fun timeoutMs(mode: Mode): Long = when (mode) {
        Mode.DOWNLOAD_AUDIO, Mode.DOWNLOAD_VIDEO -> 30_000L
        Mode.PLAYBACK, Mode.PLAYBACK_AUDIO -> 35_000L
    }

    internal fun classify(error: Exception): Failure = when (error) {
        is UnsupportedStream -> Failure.UNSUPPORTED_STREAM
        is YoutubeDLException -> classifyOutput(error.message.orEmpty())
        else -> Failure.OTHER
    }

    /** Expired cookies come first: yt-dlp warns about them and then fails with the bot check they cause. */
    internal fun classifyOutput(stderr: String): Failure {
        val text = stderr.lowercase().replace('\u2019', '\'')
        fun has(vararg parts: String) = parts.any { it in text }
        return when {
            has("cookies are no longer valid") -> Failure.COOKIES_EXPIRED
            has("not a bot") -> Failure.BOT_CHECK
            has("requested format is not available", "no video formats found") -> Failure.FORMAT_UNAVAILABLE
            has(
                "timed out", "failed to resolve", "getaddrinfo", "connection reset", "connection refused",
                "connection aborted", "network is unreachable", "certificate_verify_failed",
            ) -> Failure.NETWORK
            else -> Failure.OTHER
        }
    }

    /**
     * Removes the cookie files last written before [before]: the ones a killed process never got
     * to delete, when the app starts and before each resolve, and all of them on sign-out.
     */
    internal fun deleteCookieFiles(directory: File, before: Long = Long.MAX_VALUE) {
        directory.listFiles { file -> file.name.startsWith(COOKIE_FILE_PREFIX) }
            ?.filter { it.lastModified() < before }
            ?.forEach { it.delete() }
    }

    /**
     * Writes the session cookie as a Netscape cookie file yt-dlp can read with `--cookies`, the
     * same format the Windows build writes for its own temporary cookie file. Returns `null` for
     * a blank header so callers can skip `--cookies` entirely.
     */
    internal fun writeNetscapeCookieFile(directory: File, cookieHeader: String): File? {
        val content = netscapeCookieFileContent(cookieHeader) ?: return null
        val file = File.createTempFile(COOKIE_FILE_PREFIX, ".txt", directory)
        file.writeText(content, Charsets.UTF_8)
        return file
    }

    internal fun netscapeCookieFileContent(cookieHeader: String): String? {
        val lines = cookieHeader.split(';').mapNotNull { part ->
            val name = part.substringBefore('=').trim()
            val value = part.substringAfter('=', "").trim()
            if (name.isEmpty() || value.isEmpty()) null
            else listOf(".youtube.com", "TRUE", "/", "TRUE", "0", name, value).joinToString("\t")
        }
        if (lines.isEmpty()) return null
        return (listOf("# Netscape HTTP Cookie File") + lines).joinToString("\n") + "\n"
    }

    internal fun selector(mode: Mode, maxHeight: Int, preferM4a: Boolean, preferHls: Boolean = false): String {
        val height = if (maxHeight in 1..4320) "[height<=$maxHeight]" else ""
        val audio = if (preferM4a) "bestaudio${http}[ext=m4a]/bestaudio$http" else "bestaudio$http"
        // A download can fetch an HLS/DASH-fragmented audio track too (see Stream.fragments),
        // so prefer that over a muxed "https" file. On YouTube a signed-in session often has no
        // audio-only track at all, just muxed HLS and one small muxed "https" file (format 18):
        // HLS from 360p up carries the better audio, so take its smallest such picture first.
        // Other sites keep their plain file first.
        val fragmentedAudio = if (preferM4a) "bestaudio[ext=m4a]/bestaudio" else "bestaudio"
        val muxedHls = "worst$hls[height>=360]/best$hls"
        return when (mode) {
            Mode.PLAYBACK -> "best$http/best$hls/bestaudio$http/bestaudio$hls"
            Mode.PLAYBACK_AUDIO -> "bestaudio$http/bestaudio$hls/best$http/best$hls"
            // A segmented track may turn out impossible to join (encrypted, byte ranges), so
            // outside YouTube a whole file always comes first.
            Mode.DOWNLOAD_AUDIO -> if (preferHls) "$audio/$fragmentedAudio/$muxedHls/best$http" else "$audio/best$http/$fragmentedAudio/$muxedHls"
            Mode.DOWNLOAD_VIDEO -> {
                val muxed = "best$http$height"
                val adaptive = "bestvideo$http$height+bestaudio$http"
                val uncapped = if (height.isNotEmpty()) "/bestvideo$http+bestaudio$http/best$http" else ""
                "$adaptive/$muxed$uncapped"
            }
        }
    }

    internal fun parse(data: JSONObject, mode: Mode): Result {
        if (data.has("entries") || data.optBoolean("is_drm") || data.optBoolean("has_drm")) {
            throw UnsupportedStream("Playlists and protected media are not supported")
        }
        val requested = data.optJSONArray("requested_formats")
        val formats = if (requested == null) listOf(data) else {
            if (requested.length() !in 1..2 || mode != Mode.DOWNLOAD_VIDEO) {
                throw UnsupportedStream("Multiple streams are not supported for this operation")
            }
            List(requested.length()) { requested.getJSONObject(it) }
                .sortedByDescending { it.optString("vcodec") != "none" }
        }
        val streams = formats.map { stream(it, data.optJSONObject("http_headers"), mode) }
        return Result(
            data.text("title")?.take(512),
            streams.first(),
            streams.getOrNull(1),
            formats.first().optInt("height").takeIf { it > 0 },
            data.optBoolean("is_live") || data.text("live_status") == "is_live",
        )
    }

    private fun stream(data: JSONObject, inherited: JSONObject?, mode: Mode): Stream {
        if (data.optBoolean("is_drm") || data.optBoolean("has_drm")) throw UnsupportedStream("Protected media is not supported")
        val url = webUrl(data.text("url")) ?: throw IOException("Invalid stream URL")
        val protocol = data.text("protocol").orEmpty()
        val hlsStream = protocol in setOf("m3u8", "m3u8_native") || url.path.orEmpty().endsWith(".m3u8", ignoreCase = true)
        val isDownload = mode == Mode.DOWNLOAD_AUDIO || mode == Mode.DOWNLOAD_VIDEO
        // A download fetches the segments of an HLS/DASH-fragmented stream itself, in order,
        // and concatenates them; init+media fMP4 fragments and MPEG-TS segments are both just
        // raw bytes meant to be read back to back, so no remuxing step is needed afterward.
        // yt-dlp lists no segments for HLS, so an audio download reads that playlist itself
        // (DownloadTransfer.resolvedPlan). Playback instead hands the manifest URL straight to the player, which already
        // streams a real .m3u8 natively; a DASH-only manifest never reaches the player that way.
        val fragments = (if (isDownload) fragmentUrls(data) else emptyList()).takeIf { it.isNotEmpty() }
        if (fragments == null &&
            ((protocol !in setOf("http", "https") && !hlsStream) || (hlsStream && mode == Mode.DOWNLOAD_VIDEO))
        ) {
            throw UnsupportedStream("The selected stream cannot be used directly")
        }
        val extension = data.text("ext")?.lowercase()?.takeIf { it.matches(Regex("[a-z0-9]{1,8}")) }
        val mime = when {
            hlsStream && fragments == null -> "application/x-mpegURL"
            extension == "m4a" || extension == "aac" -> if (extension == "aac") "audio/aac" else "audio/mp4"
            extension == "mp3" -> "audio/mpeg"
            extension == "opus" || extension == "ogg" -> "audio/ogg"
            extension == "mp4" -> if (data.optString("vcodec") == "none") "audio/mp4" else "video/mp4"
            extension == "webm" -> if (data.optString("vcodec") == "none") "audio/webm" else "video/webm"
            else -> null
        }
        val headers = headerMap(inherited) + headerMap(data.optJSONObject("http_headers"))
        val hasVideo = data.text("vcodec")?.let { it != "none" } ?: (mime?.startsWith("video/") == true)
        return Stream(url.toString(), headers, mime, extension, hlsStream && fragments == null, hasVideo, fragments)
    }

    /**
     * The segment URLs yt-dlp already resolved for a fragmented format (`fragments`), each
     * joined onto `fragment_base_url` when it gives a relative `path` instead of a full `url`.
     * Empty when the format is not fragmented. A segment without a usable address fails the whole
     * list: skipping it would save a file with a silent gap.
     */
    private fun fragmentUrls(data: JSONObject): List<String> {
        val fragments = data.optJSONArray("fragments") ?: return emptyList()
        val base = data.text("fragment_base_url")
        return (0 until fragments.length()).map { index ->
            val fragment = fragments.optJSONObject(index)
            val address = fragment?.text("url")
                ?: fragment?.text("path")?.let { path -> webUrl(base)?.resolve(path)?.toString() }
            webUrl(address)?.toString() ?: throw UnsupportedStream("A media segment has no usable address")
        }
    }

    private fun headerMap(data: JSONObject?): Map<String, String> = buildMap {
        if (data == null) return@buildMap
        for (key in data.keys()) {
            val name = headersAllowed[key.lowercase()] ?: continue
            val raw = data.text(key)?.takeIf {
                it.length < 2048 && it.all { c -> c.code in 32..126 }
            } ?: continue
            val value = if (name == "Referer" || name == "Origin") {
                val uri = webUrl(raw) ?: continue
                // Omit account tokens or other private values in a Referer/Origin.
                URI(uri.scheme, uri.authority, if (name == "Referer") uri.path else null, null, null).toASCIIString()
            } else raw
            put(name, value)
        }
    }

    private fun JSONObject.text(key: String): String? = opt(key) as? String

    private fun webUrl(value: String?): URI? {
        val text = value?.trim()?.takeIf { it.length in 1..8192 } ?: return null
        val uri = runCatching { URI(text) }.getOrNull() ?: return null
        return uri.takeIf { it.scheme?.lowercase() in setOf("https", "http") && it.host != null && it.userInfo == null }
    }
}
