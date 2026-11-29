package io.github.edfe.keytune.core

/** Um podcast assinado ou achado no diretório. */
data class PodcastShow(
    val title: String,
    val feedUrl: String,
    val author: String = "",
    val description: String = "",
    val imageUrl: String = "",
)

/** Um episódio, lido do feed. */
data class PodcastEpisode(
    val title: String,
    val mediaUrl: String,
    val mimeType: String = "",
    val guid: String = "",
    val publishedEpochSeconds: Long = 0,
    val durationMs: Long = 0,
    val description: String = "",
) {
    /** A chave do episódio: o guid do feed, ou o endereço do arquivo quando não há guid. */
    val key: String get() = guid.ifEmpty { mediaUrl }
}

data class PodcastFeed(val show: PodcastShow, val episodes: List<PodcastEpisode>)

class PodcastFeedException(message: String) : Exception(message)

object PodcastText {
    private val BREAK_TAGS = Regex("(?i)<\\s*(br|/p|/div|/li|/h[1-6]|/tr)\\b[^>]*>")
    private val TAGS = Regex("<[^>]*>")
    private val NUMERIC_ENTITY = Regex("&#(x?)([0-9A-Fa-f]+);")
    private val NAMED_ENTITIES = mapOf(
        "&amp;" to "&", "&lt;" to "<", "&gt;" to ">", "&quot;" to "\"", "&apos;" to "'", "&#39;" to "'",
        "&nbsp;" to " ",
    )

    /** A descrição sem as marcas de HTML, em parágrafos. */
    fun htmlToText(value: String?): String {
        var text = value.orEmpty()
        if (text.isBlank()) return ""
        if ('<' in text) {
            text = text.replace(BREAK_TAGS, "\n").replace(TAGS, " ")
        }
        text = NUMERIC_ENTITY.replace(text) { match ->
            val radix = if (match.groupValues[1].isEmpty()) 10 else 16
            match.groupValues[2].toIntOrNull(radix)?.takeIf { Character.isValidCodePoint(it) }
                ?.let { String(Character.toChars(it)) } ?: match.value
        }
        for ((entity, replacement) in NAMED_ENTITIES) text = text.replace(entity, replacement)
        val paragraphs = mutableListOf<String>()
        for (rawLine in text.replace("\r", "").split('\n')) {
            val line = rawLine.replace(Regex("[ \\t\\u00A0]+"), " ").trim()
            if (line.isNotEmpty()) {
                paragraphs += line
            } else if (paragraphs.isNotEmpty() && paragraphs.last().isNotEmpty()) {
                paragraphs += ""
            }
        }
        return paragraphs.joinToString("\n").trim()
    }

    /** `itunes:duration` (`HH:MM:SS`, `MM:SS` ou segundos) em milissegundos; 0 quando não dá para ler. */
    fun parseDuration(value: String?): Long {
        val text = value.orEmpty().trim()
        if (text.isEmpty()) return 0
        val parts = text.split(':')
        if (parts.size > 3) return 0
        var seconds = 0.0
        for (part in parts) {
            val number = part.trim().toDoubleOrNull() ?: return 0
            if (number < 0) return 0
            seconds = seconds * 60 + number
        }
        return (seconds * 1000).toLong()
    }
}
