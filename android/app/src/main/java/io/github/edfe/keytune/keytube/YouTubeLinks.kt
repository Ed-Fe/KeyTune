package io.github.edfe.keytune.keytube

/**
 * Os links do YouTube que o KeyTube toca. Como no KeyTune para Windows, um vídeo é
 * guardado (na fila, nas playlists, nos marcadores) pelo link `watch?v=` do YouTube
 * Music, e `youtu.be`, `shorts`, `live`, `embed` e o YouTube comum dão no mesmo vídeo.
 */
object YouTubeLinks {
    private val VIDEO_ID = Regex("^[A-Za-z0-9_-]{11}$")
    private val URL = Regex("^https?://([^/?#]+)(/[^?#]*)?(?:\\?([^#]*))?", RegexOption.IGNORE_CASE)
    private val HOSTS = setOf("youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com")
    private val VIDEO_PATHS = setOf("shorts", "live", "embed", "v")

    /** O id do vídeo de um link do YouTube ou do YouTube Music; `null` para outros links. */
    fun videoId(url: String?): String? {
        val match = URL.find(url?.trim().orEmpty()) ?: return null
        val host = match.groupValues[1].lowercase().substringAfter('@').substringBefore(':')
        val segments = match.groupValues[2].split('/').filter { it.isNotEmpty() }
        val id = when {
            host == "youtu.be" -> segments.firstOrNull()
            host !in HOSTS -> null
            segments.size == 1 && segments[0].equals("watch", ignoreCase = true) -> queryValue(match.groupValues[3], "v")
            segments.size == 2 && segments[0].lowercase() in VIDEO_PATHS -> segments[1]
            else -> null
        }
        return id?.takeIf { VIDEO_ID.matches(it) }
    }

    fun isVideo(url: String?): Boolean = videoId(url) != null

    /** O link guardado para um vídeo, o mesmo que o KeyTune para Windows usa. */
    fun watchUrl(videoId: String): String = "https://music.youtube.com/watch?v=$videoId"

    /** O endereço que a NewPipeExtractor abre para um vídeo. */
    fun extractorUrl(videoId: String): String = "https://www.youtube.com/watch?v=$videoId"

    internal fun queryValue(query: String, name: String): String? =
        query.split('&').firstNotNullOfOrNull { part ->
            val key = part.substringBefore('=')
            if (key == name && part.contains('=')) java.net.URLDecoder.decode(part.substringAfter('='), "UTF-8") else null
        }
}
