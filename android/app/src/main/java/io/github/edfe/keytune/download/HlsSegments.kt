package io.github.edfe.keytune.download

import java.io.IOException
import java.net.URI

/**
 * Reads a finished HLS media playlist into the addresses a download fetches in order: the
 * initialization segment, when there is one, and every media segment. Anything that joining the
 * bytes would not turn into a complete file (encryption, byte ranges, a live or master playlist)
 * is refused.
 */
internal object HlsSegments {
    /**
     * Shorter than one AAC frame (1024 samples, some 21 ms at 48 kHz): no sound fits in it.
     * YouTube often ends a list with a segment of 3 or 4 ms and serves it empty.
     */
    private const val NO_SOUND_SECONDS = 0.020
    private val MAP_URI = Regex("""[:,]URI="([^"]+)"""")
    private val METHOD = Regex("""[:,]METHOD=([^,]+)""")

    /** Playlists often leave a space or an accent as it is; an address needs them percent-encoded. */
    private fun escape(reference: String): String = buildString {
        for ((index, char) in reference.withIndex()) {
            val encoded = char == '%' && reference.drop(index + 1).take(2).let { it.length == 2 && it.all { c -> c.isDigit() || c.lowercaseChar() in 'a'..'f' } }
            if (encoded || (char.code in 33..126 && char !in "\"<>\\^`{|}[]%") || char.isSurrogate()) append(char)
            else char.toString().toByteArray().forEach { append('%').append("%02X".format(it)) }
        }
    }

    fun parse(playlist: String, base: String): List<String> {
        val lines = playlist.removePrefix("\uFEFF").lineSequence().map { it.trim() }.filter { it.isNotEmpty() }.toList()
        if (lines.firstOrNull()?.startsWith("#EXTM3U") != true) throw IOException("not an HLS playlist")
        if ("#EXT-X-ENDLIST" !in lines) throw UnsupportedDownloadStream()
        val root = URI(base)
        val segments = mutableListOf<String>()
        var media = 0
        var duration: Double? = null
        var map: String? = null
        fun address(reference: String): String {
            val uri = try {
                root.resolve(escape(reference))
            } catch (_: IllegalArgumentException) {
                throw IOException("invalid HLS segment address")
            }
            if (uri.scheme?.lowercase() !in setOf("https", "http") || uri.host == null) throw IOException("invalid HLS segment address")
            return uri.toString()
        }
        for (line in lines) when {
            line.startsWith("#EXT-X-KEY") ->
                if (METHOD.find(line)?.groupValues?.get(1) != "NONE") throw UnsupportedDownloadStream()
            line.startsWith("#EXT-X-STREAM-INF") || line.startsWith("#EXT-X-BYTERANGE") -> throw UnsupportedDownloadStream()
            line.startsWith("#EXTINF:") -> duration = line.substringAfter(':').substringBefore(',').trim().toDoubleOrNull()
            line.startsWith("#EXT-X-MAP") -> {
                if ("BYTERANGE=" in line) throw UnsupportedDownloadStream()
                val next = address(MAP_URI.find(line)?.groupValues?.get(1) ?: throw IOException("invalid HLS map"))
                // Two different initializations cannot live in one joined file.
                if (map != null && map != next) throw UnsupportedDownloadStream()
                if (map == null) segments += next
                map = next
            }
            !line.startsWith("#") -> {
                segments += address(line)
                media++
            }
        }
        if (media == 0) throw IOException("empty HLS playlist")
        // Only at the end: anywhere else, an empty segment is a hole in the music.
        if (media > 1 && duration?.let { it < NO_SOUND_SECONDS } == true) segments.removeAt(segments.lastIndex)
        return segments
    }
}
