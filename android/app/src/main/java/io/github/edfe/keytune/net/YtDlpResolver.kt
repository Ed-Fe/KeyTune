package io.github.edfe.keytune.net

import android.content.Context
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
    )

    data class Result(
        val title: String?,
        val primary: Stream,
        val companionAudio: Stream?,
        val height: Int?,
        val isLive: Boolean = false,
    )

    private val workers = Semaphore(2)
    private val http = """[protocol~="^https?$"]"""
    private val hls = """[protocol~="^m3u8(_native)?$"]"""
    private val headersAllowed = mapOf(
        "user-agent" to "User-Agent", "referer" to "Referer", "origin" to "Origin", "accept" to "Accept",
    )

    suspend fun resolve(
        context: Context,
        url: String,
        mode: Mode,
        maxHeight: Int = 0,
        preferM4a: Boolean = false,
    ): Result {
        val address = webUrl(url)?.toString() ?: throw IOException("Unsupported media address")
        return withTimeoutOrNull(35_000) {
            workers.withPermit {
                try {
                    YoutubeDL.initializeLib(context.applicationContext)
                    val request = YoutubeDLRequest(address)
                        .addOption("--ignore-config")
                        .addOption("--no-plugin-dirs")
                        .addOption("--no-playlist")
                        .addOption("--no-progress")
                        .addOption("--no-warnings")
                        .addOption("--skip-download")
                        .addOption("--socket-timeout", 9)
                        .addOption("--retries", 1)
                        .addOption("--extractor-retries", 1)
                        .addOption("--format", selector(mode, maxHeight, preferM4a))
                        .addOption("--dump-single-json")
                    val result = YoutubeDL.execute(request, processId = UUID.randomUUID())
                    val data = JSONObject(result.out)
                    parse(data, mode)
                } catch (exc: CancellationException) {
                    throw exc
                } catch (_: Exception) {
                    // Do not log yt-dlp output: some URLs have ephemeral access tokens.
                    throw IOException("Could not resolve a public media stream")
                }
            }
        } ?: throw IOException("Media resolver timed out")
    }

    /** For Media3's synchronous loader only, never for click handlers or the main thread. */
    fun resolveBlocking(
        context: Context,
        url: String,
        mode: Mode,
        maxHeight: Int = 0,
        preferM4a: Boolean = false,
    ): Result = runBlocking { resolve(context, url, mode, maxHeight, preferM4a) }

    internal fun selector(mode: Mode, maxHeight: Int, preferM4a: Boolean): String {
        val height = if (maxHeight in 1..4320) "[height<=$maxHeight]" else ""
        val audio = if (preferM4a) "bestaudio${http}[ext=m4a]/bestaudio$http" else "bestaudio$http"
        return when (mode) {
            Mode.PLAYBACK -> "best$http/best$hls/bestaudio$http/bestaudio$hls"
            Mode.PLAYBACK_AUDIO -> "bestaudio$http/bestaudio$hls/best$http/best$hls"
            Mode.DOWNLOAD_AUDIO -> "$audio/best$http"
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
            throw IOException("Playlists and protected media are not supported")
        }
        val requested = data.optJSONArray("requested_formats")
        val formats = if (requested == null) listOf(data) else {
            if (requested.length() !in 1..2 || mode != Mode.DOWNLOAD_VIDEO) {
                throw IOException("Multiple streams are not supported for this operation")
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
        if (data.optBoolean("is_drm") || data.optBoolean("has_drm")) throw IOException("Protected media is not supported")
        val url = webUrl(data.text("url")) ?: throw IOException("Invalid stream URL")
        val protocol = data.text("protocol").orEmpty()
        val hlsStream = protocol in setOf("m3u8", "m3u8_native") || url.path.orEmpty().endsWith(".m3u8", ignoreCase = true)
        if ((protocol !in setOf("http", "https") && !hlsStream) || (hlsStream && mode !in setOf(Mode.PLAYBACK, Mode.PLAYBACK_AUDIO))) {
            throw IOException("The selected stream cannot be used directly")
        }
        val extension = data.text("ext")?.lowercase()?.takeIf { it.matches(Regex("[a-z0-9]{1,8}")) }
        val mime = when {
            hlsStream -> "application/x-mpegURL"
            extension == "m4a" || extension == "aac" -> if (extension == "aac") "audio/aac" else "audio/mp4"
            extension == "mp3" -> "audio/mpeg"
            extension == "opus" || extension == "ogg" -> "audio/ogg"
            extension == "mp4" -> if (data.optString("vcodec") == "none") "audio/mp4" else "video/mp4"
            extension == "webm" -> if (data.optString("vcodec") == "none") "audio/webm" else "video/webm"
            else -> null
        }
        val headers = headerMap(inherited) + headerMap(data.optJSONObject("http_headers"))
        val hasVideo = data.text("vcodec")?.let { it != "none" } ?: (mime?.startsWith("video/") == true)
        return Stream(url.toString(), headers, mime, extension, hlsStream, hasVideo)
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
