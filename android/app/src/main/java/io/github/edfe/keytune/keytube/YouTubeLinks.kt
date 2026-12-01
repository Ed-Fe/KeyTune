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

    /** O que um link colado na busca abre: uma playlist (ou mix), um vídeo ou um canal. */
    sealed interface Target {
        /** [url] é o endereço que a NewPipeExtractor abre; um mix leva junto o vídeo. */
        data class Playlist(val url: String) : Target
        data class Video(val videoId: String) : Target
        data class Channel(val url: String) : Target
    }

    private val LINK = Regex("^(https?://|www\\.|(music\\.|m\\.)?youtube\\.com/|youtu\\.be/)\\S+$", RegexOption.IGNORE_CASE)
    private val PLAYLIST_ID = Regex("^[A-Za-z0-9_-]{2,}$")
    private val CHANNEL_PATHS = setOf("channel", "c", "user")

    /** Se o texto da busca é um endereço para abrir, e não algo a pesquisar (como no Windows). */
    fun looksLikeLink(text: String?): Boolean = LINK.matches(text?.trim().orEmpty())

    /**
     * O que o link abre. Como no Windows, a playlist vem antes do vídeo: um link de vídeo
     * tocado dentro de uma playlist ou de um mix abre a playlist. `null` para links que
     * não são do YouTube.
     */
    fun target(text: String?): Target? {
        val trimmed = text?.trim().orEmpty()
        val withScheme = if (trimmed.startsWith("http", ignoreCase = true)) trimmed else "https://$trimmed"
        val match = URL.find(withScheme) ?: return null
        val host = match.groupValues[1].lowercase().substringAfter('@').substringBefore(':')
        if (host != "youtu.be" && host !in HOSTS) return null
        val segments = match.groupValues[2].split('/').filter { it.isNotEmpty() }
        val video = videoId(withScheme)
        val list = queryValue(match.groupValues[3], "list")?.takeIf { PLAYLIST_ID.matches(it) }
        if (list != null) {
            val url = if (video != null) {
                "https://www.youtube.com/watch?v=$video&list=$list"
            } else {
                "https://www.youtube.com/playlist?list=$list"
            }
            return Target.Playlist(url)
        }
        if (video != null) return Target.Video(video)
        if (host == "youtu.be") return null
        val first = segments.firstOrNull() ?: return null
        return when {
            first.startsWith("@") && first.length > 1 -> Target.Channel("https://www.youtube.com/$first")
            first.lowercase() in CHANNEL_PATHS && segments.size >= 2 ->
                Target.Channel("https://www.youtube.com/${first.lowercase()}/${segments[1]}")
            else -> null
        }
    }

    /** O link guardado para um vídeo, o mesmo que o KeyTune para Windows usa. */
    fun watchUrl(videoId: String): String = "https://music.youtube.com/watch?v=$videoId"

    /** O endereço que a NewPipeExtractor abre para um vídeo. */
    fun extractorUrl(videoId: String): String = "https://www.youtube.com/watch?v=$videoId"

    /** O endereço de uma playlist do YouTube, que a NewPipeExtractor abre. */
    fun playlistUrl(playlistId: String): String = "https://www.youtube.com/playlist?list=$playlistId"

    /** O endereço de um canal pelo id (`UC...`). */
    fun channelUrl(channelId: String): String = "https://www.youtube.com/channel/$channelId"

    /** O id `UC...` de um endereço de canal, quando o endereço o traz. */
    fun channelId(url: String?): String? =
        Regex("/channel/(UC[\\w-]{20,})").find(url.orEmpty())?.groupValues?.get(1)

    internal fun queryValue(query: String, name: String): String? =
        query.split('&').firstNotNullOfOrNull { part ->
            val key = part.substringBefore('=')
            if (key == name && part.contains('=')) java.net.URLDecoder.decode(part.substringAfter('='), "UTF-8") else null
        }
}
