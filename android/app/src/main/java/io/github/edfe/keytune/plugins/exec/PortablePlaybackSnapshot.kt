package io.github.edfe.keytune.plugins.exec

import org.json.JSONObject

/** The entire playback read surface: public-facing labels only, read on explicit render events. */
internal class PortablePlaybackSnapshot private constructor(
    private val title: String,
    private val artist: String,
    private val playing: Boolean,
) {
    fun toJson(): JSONObject = JSONObject()
        .put("title", title)
        .put("artist", artist)
        .put("playing", playing)

    companion object {
        private const val MAX_TEXT = 112
        private val privateAddress = Regex(
            """[a-z][a-z0-9+.-]*://|(?:^|\s)[a-z]:[\\/]|(?:^|\s)\\\\|^(?:/|content:|file:)""",
            RegexOption.IGNORE_CASE,
        )

        fun create(title: CharSequence?, artist: CharSequence?, playing: Boolean): PortablePlaybackSnapshot =
            PortablePlaybackSnapshot(safeLabel(title), safeLabel(artist), playing)

        private fun safeLabel(raw: CharSequence?): String {
            val value = raw?.toString()?.trim().orEmpty()
            if (privateAddress.containsMatchIn(value)) return ""
            return buildString(MAX_TEXT) {
                var offset = 0
                while (offset < value.length) {
                    val code = value.codePointAt(offset)
                    val width = Character.charCount(code)
                    if (length + width > MAX_TEXT) break
                    offset += width
                    when (Character.getType(code)) {
                        Character.CONTROL.toInt(), Character.FORMAT.toInt(), Character.SURROGATE.toInt(),
                        Character.LINE_SEPARATOR.toInt(), Character.PARAGRAPH_SEPARATOR.toInt() -> append(' ')
                        else -> appendCodePoint(code)
                    }
                }
            }.trim()
        }
    }
}
