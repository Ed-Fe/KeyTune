package io.github.edfe.keytune.playback

import io.github.edfe.keytune.keytube.StreamHeaders
import java.io.IOException
import java.net.URI
import java.util.Locale

internal object PlaybackStreamPolicy {
    class FormatChanged(val hls: Boolean, val live: Boolean) : IOException("Media stream format changed")

    fun checkFormat(expectedHls: Boolean?, actualHls: Boolean, live: Boolean) {
        if (expectedHls != null && expectedHls != actualHls) throw FormatChanged(actualHls, live)
    }

    // Media3 can follow same-protocol redirects that are not passed back to our resolver.
    // Never forward credentials, URLs, or origin-derived headers through this transport.
    fun safeHeaders(headers: Map<String, String>): Map<String, String> =
        headers.filterKeys { it.equals("Accept", true) || it.equals("User-Agent", true) }

    // For the redirect-checked external transport only. A page path may contain private data.
    fun scopedWebHeaders(headers: Map<String, String>): Map<String, String> = buildMap {
        putAll(safeHeaders(headers))
        headers.forEach { (name, value) ->
            val referer = name.equals("Referer", true)
            if (!referer && !name.equals("Origin", true)) return@forEach
            val uri = runCatching { URI(value) }.getOrNull() ?: return@forEach
            val scheme = uri.scheme?.lowercase(Locale.ROOT)
            if (scheme !in setOf("http", "https") || uri.host == null || uri.rawUserInfo != null ||
                uri.port == 0 || uri.port > 65535
            ) return@forEach
            val origin = URI(scheme, null, uri.host, uri.port, null, null, null).toASCIIString()
            if (referer) put("Referer", "$origin/") else put("Origin", origin)
        }
    }

    fun retryableYouTubeStatus(status: Int, host: String?): Boolean = when (status) {
        403 -> StreamHeaders.isVideoServer(host?.lowercase(Locale.ROOT))
        404, 410, 408, in 500..599 -> true
        else -> false
    }
}
