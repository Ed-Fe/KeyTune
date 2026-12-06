package io.github.edfe.keytune.core

import java.util.Locale

/** KeyTune's own filename template, never passed as downloader syntax or as a path. */
object DownloadFilename {
    enum class Field(val token: String, vararg val aliases: String) {
        NUMBER("número", "numero", "number"),
        ARTIST("artista", "artist"),
        TITLE("título", "titulo", "title"),
        PLAYLIST("playlist"),
    }

    data class PlaylistPosition(val name: String, val index: Int, val total: Int) {
        init {
            require(index in 1..total)
        }
        val number: String get() = index.toString().padStart(maxOf(2, total.toString().length), '0')
    }

    const val MAX_TEMPLATE_LENGTH = 160
    const val DEFAULT_TEMPLATE = "{artista} - {título}"
    private const val MAX_STEM_LENGTH = 120

    // Android uses ICU, which also requires escaping the closing literal brace.
    private val token = Regex("""\{([^{}]+)\}""")
    private val separator = Regex("""[\s\p{Z}]+[-–—][\s\p{Z}]+|[\s\p{Z}]*[_.,;:|]+[\s\p{Z}]*""")
    private val forbidden = Regex("""[<>:"/\\|?*\x00-\x1f\x7f-\x9f]""")
    private val whitespace = Regex("""[\s\p{Z}]+""")
    private val windowsReserved = Regex("""(?i)^(con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])\s*(?:\.|$)""")

    private fun resolveField(name: String): Field? {
        val normalized = name.lowercase(Locale.ROOT)
        return Field.entries.firstOrNull { normalized == it.token || normalized in it.aliases }
    }

    fun valid(template: String): Boolean {
        if (template.isBlank() || template.length > MAX_TEMPLATE_LENGTH ||
            template.any { it == '/' || it == '\\' || it.isISOControl() } || "%(" in template
        ) return false
        return token.findAll(template).all { resolveField(it.groupValues[1]) != null } &&
            token.replace(template, "").none { it == '{' || it == '}' }
    }

    /** Null means keep the legacy naming path unchanged. */
    fun stem(
        template: String?, numberPlaylist: Boolean, position: PlaylistPosition?, artist: String, title: String,
    ): String? {
        val number = if (numberPlaylist) position?.number.orEmpty() else ""
        if (template == null && number.isEmpty()) return null
        val fallback = DownloadNames.baseName(artist, title).ifEmpty { "KeyTune" }
        if (template == null || !valid(template)) return truncate(
            clean(if (number.isEmpty()) fallback else "$number - $fallback"),
        )
        val content = StringBuilder()
        var from = 0
        var precedingSeparator = ""
        var hasNumber = false
        fun appendSegment(until: Int) {
            val rendered = token.replace(template.substring(from, until)) { match ->
                when (requireNotNull(resolveField(match.groupValues[1]))) {
                    Field.NUMBER -> number.also { hasNumber = true }
                    Field.TITLE -> title.trim().ifEmpty { fallback }
                    Field.ARTIST -> artist.trim()
                    Field.PLAYLIST -> position?.name.orEmpty().trim()
                }
            }.trim()
            if (rendered.isNotEmpty()) {
                if (content.isNotEmpty()) content.append(precedingSeparator)
                content.append(rendered)
            }
        }
        for (match in separator.findAll(template)) {
            appendSegment(match.range.first)
            precedingSeparator = match.value
            from = match.range.last + 1
        }
        appendSegment(template.length)
        val base = clean(content.toString()).ifEmpty { fallback }
        val result = if (number.isNotEmpty() && !hasNumber) "$number - $base" else base
        return truncate(clean(result))
    }

    private fun clean(text: String): String {
        val stem = forbidden.replace(text, "_").replace(whitespace, " ").trim(' ', '.')
        return if (windowsReserved.containsMatchIn(stem)) "_$stem" else stem
    }

    private fun truncate(text: String): String {
        val clipped = text.take(MAX_STEM_LENGTH)
        return (if (clipped.lastOrNull()?.isHighSurrogate() == true) clipped.dropLast(1) else clipped)
            .trimEnd(' ', '.')
    }
}
