package io.github.edfe.keytune.core

import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.Charset
import java.nio.charset.CodingErrorAction

/** Uma linha de mídia de uma playlist M3U, com o título do `#EXTINF` que vinha antes dela. */
data class M3uEntry(val location: String, val title: String? = null)

/**
 * Uma playlist M3U lida. [keytuneDirectives] guarda as linhas que só o KeyTune entende
 * (por exemplo `#KEYTUNE-AUTODJ:`), para que salvar no celular não apague o que o
 * KeyTune do Windows gravou ali.
 */
data class M3uDocument(
    val entries: List<M3uEntry>,
    val keytuneDirectives: List<String> = emptyList(),
    /** O nome da playlist, da linha `#PLAYLIST:` (quando há uma). */
    val name: String? = null,
)

/** Leitura e escrita do M3U estendido, no mesmo formato do KeyTune do Windows. */
object M3u {
    const val KEYTUNE_DIRECTIVE_PREFIX = "#KEYTUNE-"
    const val PLAYLIST_NAME_PREFIX = "#PLAYLIST:"

    fun parse(text: String): M3uDocument {
        val entries = mutableListOf<M3uEntry>()
        val directives = mutableListOf<String>()
        var pendingTitle: String? = null
        var name: String? = null
        for (rawLine in text.removePrefix("\uFEFF").lineSequence()) {
            val line = rawLine.trim()
            if (line.isEmpty()) continue
            if (line.startsWith("#")) {
                if (line.startsWith("#EXTINF:", ignoreCase = true)) {
                    pendingTitle = parseExtinfTitle(line)
                } else if (line.startsWith(PLAYLIST_NAME_PREFIX, ignoreCase = true)) {
                    name = line.substring(PLAYLIST_NAME_PREFIX.length).trim().ifEmpty { null }
                } else if (line.startsWith(KEYTUNE_DIRECTIVE_PREFIX, ignoreCase = true)) {
                    directives += line
                }
                continue
            }
            entries += M3uEntry(line, pendingTitle)
            pendingTitle = null
        }
        return M3uDocument(entries, directives, name)
    }

    /**
     * `#EXTINF:<duração> [atributos],<título>`: o título vem depois da primeira vírgula
     * fora de aspas, porque atributos como `tvg-name="a,b"` podem ter vírgula.
     */
    fun parseExtinfTitle(line: String): String? {
        val payload = line.substring("#EXTINF:".length)
        var inQuotes = false
        for ((index, char) in payload.withIndex()) {
            if (char == '"') {
                inQuotes = !inQuotes
            } else if (char == ',' && !inQuotes) {
                return payload.substring(index + 1).trim().ifEmpty { null }
            }
        }
        return null
    }

    fun write(document: M3uDocument): String {
        val lines = mutableListOf("#EXTM3U")
        document.name?.let { name ->
            val clean = name.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
            if (clean.isNotEmpty()) lines += "$PLAYLIST_NAME_PREFIX$clean"
        }
        lines += document.keytuneDirectives
        for (entry in document.entries) {
            val label = entry.title.orEmpty().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
            if (label.isNotEmpty() && label != lastSegment(entry.location)) {
                lines += "#EXTINF:-1,$label"
            }
            lines += entry.location
        }
        return lines.joinToString("\n") + "\n"
    }

    /** O texto do arquivo: UTF-8 quando é UTF-8 válido, senão Windows-1252, como o KeyTune do Windows. */
    fun decode(bytes: ByteArray): String {
        val decoder = Charsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT)
        return try {
            decoder.decode(ByteBuffer.wrap(bytes)).toString().removePrefix("\uFEFF")
        } catch (_: CharacterCodingException) {
            String(bytes, windows1252())
        }
    }

    private fun windows1252(): Charset =
        try {
            Charset.forName("windows-1252")
        } catch (_: Exception) {
            Charsets.ISO_8859_1
        }

    private fun lastSegment(location: String): String =
        location.replace('\\', '/').trimEnd('/').substringAfterLast('/')
}
