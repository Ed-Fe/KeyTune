package io.github.edfe.keytune.core

/** Que arquivos o player abre, pelas extensões do KeyTune do Windows que o Android sabe tocar. */
object MediaTypes {
    val AUDIO_EXTENSIONS = setOf(
        "mp3", "wav", "flac", "aac", "ogg", "oga", "m4a", "m4b", "opus", "mka", "amr", "3gp", "mid", "midi",
    )
    val VIDEO_EXTENSIONS = setOf("mp4", "m4v", "mkv", "webm", "mov", "ts")
    val PLAYLIST_EXTENSIONS = setOf("m3u", "m3u8")

    private val REMOTE_PREFIXES = listOf("http://", "https://", "rtsp://", "rtmp://")

    fun extensionOf(name: String): String {
        val dot = name.lastIndexOf('.')
        if (dot <= 0 || dot == name.length - 1) return ""
        return name.substring(dot + 1).lowercase()
    }

    fun baseName(name: String): String {
        val dot = name.lastIndexOf('.')
        return if (dot > 0) name.substring(0, dot) else name
    }

    fun isPlayableName(name: String, mimeType: String? = null): Boolean {
        val mime = mimeType.orEmpty().lowercase()
        if (mime.startsWith("audio/") && !isPlaylistName(name, mime)) return true
        if (mime.startsWith("video/")) return true
        val extension = extensionOf(name)
        return extension in AUDIO_EXTENSIONS || extension in VIDEO_EXTENSIONS
    }

    fun isPlaylistName(name: String, mimeType: String? = null): Boolean {
        val mime = mimeType.orEmpty().lowercase()
        if (mime == "audio/x-mpegurl" || mime == "audio/mpegurl" || mime == "application/vnd.apple.mpegurl" ||
            mime == "application/x-mpegurl"
        ) {
            return true
        }
        return extensionOf(name) in PLAYLIST_EXTENSIONS
    }

    fun isRemote(location: String): Boolean {
        val normalized = location.trim().lowercase()
        return REMOTE_PREFIXES.any { normalized.startsWith(it) }
    }

    fun isWebUrl(location: String): Boolean {
        val normalized = location.trim().lowercase()
        return normalized.startsWith("http://") || normalized.startsWith("https://")
    }
}
