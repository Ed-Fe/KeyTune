package io.github.edfe.keytune.core

import java.net.URLDecoder

/**
 * Os nomes dos arquivos baixados, como no Windows: "Artista - Título" com a extensão do
 * formato que veio, sem os caracteres que as pastas não aceitam.
 */
object DownloadNames {
    private const val MAX_BASE_LENGTH = 120
    private val FORBIDDEN = Regex("[\\\\/:*?\"<>|\\u0000-\\u001f]")
    private val SPACES = Regex("\\s+")

    private val BY_MIME = mapOf(
        "audio/webm" to "webm",
        "audio/mp4" to "m4a",
        "audio/x-m4a" to "m4a",
        "audio/m4a" to "m4a",
        "audio/mpeg" to "mp3",
        "audio/mp3" to "mp3",
        "audio/aac" to "aac",
        "audio/ogg" to "ogg",
        "audio/opus" to "opus",
        "audio/flac" to "flac",
        "audio/wav" to "wav",
        "audio/x-wav" to "wav",
        "video/mp4" to "mp4",
        "video/webm" to "webm",
    )

    private val MIME_OF = mapOf(
        "webm" to "audio/webm",
        "m4a" to "audio/mp4",
        "mp3" to "audio/mpeg",
        "aac" to "audio/aac",
        "ogg" to "audio/ogg",
        "opus" to "audio/ogg",
        "flac" to "audio/flac",
        "wav" to "audio/wav",
        "mp4" to "video/mp4",
    )

    /** "Artista - Título.ext"; sem artista (ou quando o título já o traz), só o título. */
    fun fileName(artist: String, title: String, extension: String): String =
        "${baseName(artist, title)}.$extension"

    internal fun baseName(artist: String, title: String): String {
        val cleanTitle = clean(title)
        val cleanArtist = clean(artist)
        val base = when {
            cleanTitle.isEmpty() && cleanArtist.isEmpty() -> "KeyTune"
            cleanArtist.isEmpty() || cleanTitle.contains(cleanArtist, ignoreCase = true) -> cleanTitle.ifEmpty { cleanArtist }
            cleanTitle.isEmpty() -> cleanArtist
            else -> "$cleanArtist - $cleanTitle"
        }
        return base.take(MAX_BASE_LENGTH).trim().trimEnd('.')
    }

    /**
     * A subpasta de um "Baixar tudo", com o nome da lista (o álbum, a playlist, o podcast),
     * como o "Baixar playlist inteira" do Windows. Sem nome que sirva, null: vai para a pasta de sempre.
     */
    fun folderName(listName: String): String? =
        clean(listName).take(MAX_BASE_LENGTH).trim().trimEnd('.').ifEmpty { null }

    private fun clean(text: String): String = text.replace(FORBIDDEN, " ").replace(SPACES, " ").trim().trimStart('.')

    /** A extensão pelo tipo; sem tipo conhecido, pela do endereço; sem nada, mp3. */
    fun extensionFor(mime: String?, url: String): String {
        val type = mime?.substringBefore(';')?.trim()?.lowercase()
        BY_MIME[type]?.let { return it }
        val last = url.substringBefore('?').substringBefore('#').substringAfterLast('/')
        val fromUrl = last.substringAfterLast('.', "").lowercase()
        if (fromUrl in MIME_OF) return fromUrl
        return "mp3"
    }

    fun mimeFor(extension: String): String = MIME_OF[extension.lowercase()] ?: "audio/mpeg"

    /** O tipo que um link de áudio do YouTube diz no `mime=` (`audio/webm`, `audio/mp4`). */
    fun youTubeMime(url: String): String? {
        val query = url.substringAfter('?', "")
        val raw = query.split('&').firstOrNull { it.startsWith("mime=") }?.removePrefix("mime=") ?: return null
        return runCatching { URLDecoder.decode(raw, "UTF-8") }.getOrNull()?.takeIf { it.contains('/') }
    }

    /** O total que um `Content-Range: bytes 0-99/1234` diz, ou null. */
    fun totalFromContentRange(header: String?): Long? =
        header?.substringAfterLast('/', "")?.trim()?.toLongOrNull()
}
