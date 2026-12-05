package io.github.edfe.keytune.net

import io.github.edfe.keytune.core.M3u
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.WebMediaLink
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import kotlinx.coroutines.ensureActive
import kotlin.coroutines.coroutineContext

/** Reads a remote M3U once; channel streams are not fetched during import. */
internal object WebPlaylistImport {
    private const val MAX_BYTES = 2 * 1024 * 1024
    private const val MAX_ENTRIES = 2_000
    private const val MAX_REDIRECTS = 5
    private const val TIMEOUT_MS = 10_000

    data class Imported(val name: String, val address: String, val entries: List<M3uEntry>, val hls: Boolean)

    suspend fun load(source: WebMediaLink.Link): Imported {
        var address = source.url
        repeat(MAX_REDIRECTS + 1) {
            coroutineContext.ensureActive()
            val connection = (URI(address).toURL().openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = TIMEOUT_MS
                readTimeout = TIMEOUT_MS
            }
            try {
                val status = connection.responseCode
                if (status in setOf(301, 302, 303, 307, 308)) {
                    val redirect = connection.getHeaderField("Location")?.let { resolveWeb(address, it) }
                        ?: throw IOException("Invalid playlist redirect")
                    if (address.startsWith("https:") && redirect.startsWith("http:")) {
                        throw IOException("Insecure playlist redirect")
                    }
                    address = redirect
                    return@repeat
                }
                if (status !in 200..299 || connection.contentLengthLong > MAX_BYTES) throw IOException("Unable to read playlist")
                val deadline = System.nanoTime() + 20_000_000_000L
                val text = connection.inputStream.use { input ->
                    val out = ByteArrayOutputStream()
                    val buffer = ByteArray(8_192)
                    while (true) {
                        coroutineContext.ensureActive()
                        if (System.nanoTime() > deadline) throw IOException("Playlist download timed out")
                        val size = input.read(buffer)
                        if (size < 0) break
                        if (out.size() + size > MAX_BYTES) throw IOException("Playlist too large")
                        out.write(buffer, 0, size)
                    }
                    M3u.decode(out.toByteArray())
                }
                return parse(address, text)
            } finally {
                connection.disconnect()
            }
        }
        throw IOException("Too many playlist redirects")
    }

    internal fun parse(address: String, text: String): Imported {
        if (text.trimStart().startsWith("<")) throw IOException("Not an M3U playlist")
        val fallbackName = URI(address).path.orEmpty().substringAfterLast('/').substringBeforeLast('.')
            .ifBlank { URI(address).host }
        val hls = text.lineSequence().any {
            it.startsWith("#EXT-X-TARGETDURATION:") || it.startsWith("#EXT-X-STREAM-INF:") ||
                it.startsWith("#EXT-X-MEDIA-SEQUENCE:")
        }
        if (hls) return Imported(fallbackName, address, emptyList(), hls = true)
        val playlist = M3u.parse(text)
        val entries = playlist.entries.asSequence().mapNotNull { entry ->
            val link = resolveWeb(address, entry.location)?.let(WebMediaLink::parse) ?: return@mapNotNull null
            if (link.kind == WebMediaLink.Kind.PLAYLIST) return@mapNotNull null
            M3uEntry(link.url, entry.title?.take(512))
        }.take(MAX_ENTRIES).toList()
        return Imported(playlist.name?.take(512) ?: fallbackName, address, entries, hls = false)
    }

    private fun resolveWeb(base: String, reference: String): String? =
        runCatching {
            // A remote playlist cannot import device paths, a drive letter, or schemes other than HTTP(S).
            if (reference.startsWith('\\') || reference.any { it.isISOControl() }) return null
            WebMediaLink.parse(URI(base).resolve(reference).toString())?.url
        }.getOrNull()
}
