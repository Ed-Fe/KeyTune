package io.github.edfe.keytune.core

/**
 * Quando falar uma legenda, como `subtitle_text.take_line` no Windows: a mesma fala não se
 * repete enquanto continua na tela (pausar e retomar), um intervalo encerra a fala e um salto
 * pede a fala do ponto novo, mesmo que o texto seja igual.
 */
class SubtitleSpeech {
    private var lastText = ""
    private var showing = false
    private var seekPending = false

    /** Mídia nova: esquece o que foi dito. */
    fun reset() {
        lastText = ""
        showing = false
        seekPending = false
    }

    /** Um salto na mídia. */
    fun noteSeek() {
        seekPending = true
    }

    /** A fala a anunciar agora, ou "" quando não há nada novo. */
    fun take(raw: String): String {
        val cleaned = clean(raw)
        if (cleaned.isEmpty()) {
            showing = false
            return ""
        }
        val forced = seekPending
        if (!forced && showing && cleaned == lastText) return ""
        lastText = cleaned
        showing = true
        seekPending = false
        return cleaned
    }

    companion object {
        private val ASS_TAGS = Regex("""\{\\[^}]*\}""")
        private val HTML_TAGS = Regex("""<[^>]+>""")
        private val SPACES = Regex("""[ \t]+""")

        /** O texto sem marcas de estilo (ASS e HTML) nem linhas vazias. */
        fun clean(raw: String): String =
            raw.replace("\\N", "\n").replace("\\n", "\n")
                .replace(ASS_TAGS, "")
                .replace(HTML_TAGS, "")
                .lines()
                .map { it.replace(SPACES, " ").trim() }
                .filter { it.isNotEmpty() }
                .joinToString("\n")
    }
}
