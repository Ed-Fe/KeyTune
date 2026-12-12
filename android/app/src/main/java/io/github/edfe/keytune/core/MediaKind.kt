package io.github.edfe.keytune.core

/**
 * O tipo de uma mídia do histórico: o que a linha diz depois do artista e como ela volta a
 * tocar (uma rádio volta como rádio, um episódio como episódio). O endereço sozinho não
 * basta, porque o de uma rádio e o de um episódio são links comuns; por isso o tipo é
 * guardado junto com a reprodução, pela [key].
 */
enum class MediaKind(val key: String) {
    LOCAL("local"),
    YOUTUBE_VIDEO("youtube_video"),
    YOUTUBE_MUSIC("youtube_music"),
    PODCAST("podcast"),
    RADIO("radio"),
    LINK("link"),
    ;

    companion object {
        private val SCHEME = Regex("^([a-z][a-z0-9+.-]*):", RegexOption.IGNORE_CASE)
        private val WEB = Regex("^https?://([^/?#]+)", RegexOption.IGNORE_CASE)
        private val YOUTUBE_HOSTS = setOf("youtube.com", "www.youtube.com", "m.youtube.com", "youtu.be")
        private const val YOUTUBE_MUSIC_HOST = "music.youtube.com"

        /** O tipo guardado; `null` para um valor que não existe (um arquivo de uma versão mais nova). */
        fun fromKey(key: String?): MediaKind? = MediaKind.entries.firstOrNull { it.key == key }

        /**
         * O melhor palpite pelo endereço, para o histórico de antes do tipo ser guardado: um
         * link do YouTube Music ou do YouTube, um arquivo (`content://`, `file://` ou um
         * caminho) ou um link qualquer. Rádios e episódios antigos ficam como link.
         */
        fun infer(location: String): MediaKind {
            val text = location.trim()
            WEB.find(text)?.let { match ->
                val host = match.groupValues[1].lowercase().substringAfter('@').substringBefore(':')
                return when (host) {
                    YOUTUBE_MUSIC_HOST -> YOUTUBE_MUSIC
                    in YOUTUBE_HOSTS -> YOUTUBE_VIDEO
                    else -> LINK
                }
            }
            val scheme = SCHEME.find(text)?.groupValues?.get(1)?.lowercase()
            // Uma letra só é a unidade de um caminho do Windows (C:\), não um esquema.
            return if (scheme == null || scheme.length == 1 || scheme == "content" || scheme == "file") LOCAL else LINK
        }
    }
}
