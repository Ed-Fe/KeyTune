package io.github.edfe.keytune.playback

import io.github.edfe.keytune.keytube.StreamHeaders
import java.io.IOException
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

    fun retryableYouTubeStatus(status: Int, host: String?): Boolean = when (status) {
        403 -> StreamHeaders.isVideoServer(host?.lowercase(Locale.ROOT))
        404, 410, 408, in 500..599 -> true
        else -> false
    }
}
