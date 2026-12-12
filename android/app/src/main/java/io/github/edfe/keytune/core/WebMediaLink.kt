package io.github.edfe.keytune.core

import java.net.URI
import java.util.Locale

/** Classifies the public URL itself; signed redirects and extracted stream URLs stay out of the queue. */
internal object WebMediaLink {
    private val audio = setOf("mp3", "m4a", "aac", "ogg", "opus", "flac", "wav", "mka")
    private val video = setOf("mp4", "webm", "mkv", "mov", "m4v", "mpeg", "mpg", "ts")

    enum class Kind { PAGE, AUDIO, VIDEO, HLS, PLAYLIST }
    data class Link(val url: String, val host: String, val kind: Kind)

    fun parse(raw: String): Link? {
        val text = raw.trim()
        val uri = runCatching { URI(text) }.getOrNull() ?: return null
        if (!uri.scheme.equals("https", true) && !uri.scheme.equals("http", true)) return null
        if (uri.rawUserInfo != null || uri.port == 0 || uri.port > 65535) return null
        val host = uri.host?.trimEnd('.')?.lowercase(Locale.ROOT)?.takeIf { it.isNotBlank() } ?: return null
        val extension = uri.path.orEmpty().substringAfterLast('/').substringAfterLast('.', "").lowercase(Locale.ROOT)
        val kind = when (extension) {
            "m3u8" -> Kind.HLS
            "m3u" -> Kind.PLAYLIST
            in audio -> Kind.AUDIO
            in video -> Kind.VIDEO
            else -> Kind.PAGE
        }
        return Link(uri.scheme.lowercase(Locale.ROOT) + text.substring(text.indexOf(':')), host, kind)
    }

    /**
     * How a link opened earlier plays again (from the history or a smart list): the same way
     * "Open link" plays it. A page goes through the resolver; a direct stream keeps its format.
     * `null` for YouTube (it plays through KeyTube) and for anything that isn't a web link.
     */
    data class Reopen(val url: String, val page: Boolean, val hls: Boolean, val video: Boolean)

    fun reopen(location: String): Reopen? {
        val link = parse(location) ?: return null
        if (isYouTube(link.host)) return null
        return when (link.kind) {
            Kind.PAGE -> Reopen(location.trim(), page = true, hls = false, video = false)
            Kind.HLS -> Reopen(location.trim(), page = false, hls = true, video = true)
            Kind.VIDEO -> Reopen(location.trim(), page = false, hls = false, video = true)
            Kind.AUDIO -> Reopen(location.trim(), page = false, hls = false, video = false)
            Kind.PLAYLIST -> null
        }
    }

    fun sameOrigin(first: String, second: String): Boolean {
        val a = parse(first)?.let { URI(it.url) } ?: return false
        val b = parse(second)?.let { URI(it.url) } ?: return false
        fun port(uri: URI): Int = uri.port.takeIf { it >= 0 } ?: if (uri.scheme == "https") 443 else 80
        return a.scheme == b.scheme && a.host.equals(b.host, true) && port(a) == port(b)
    }

    fun isYouTube(host: String): Boolean =
        host == "youtu.be" || host == "youtube.com" || host.endsWith(".youtube.com") ||
            host == "youtube-nocookie.com" || host.endsWith(".youtube-nocookie.com")
}
