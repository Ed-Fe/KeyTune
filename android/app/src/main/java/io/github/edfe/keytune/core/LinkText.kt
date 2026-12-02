package io.github.edfe.keytune.core

/**
 * Texto com links, para ler parágrafo por parágrafo: as notas de uma versão, a descrição de um
 * podcast ou de um episódio. Um link é `[nome](https://...)`, como no Markdown, ou um endereço
 * solto no texto. Só endereços `http` e `https` viram link; o resto fica como texto. Aqui só se
 * separa o texto; quem abre o link é a tela.
 */
object LinkText {
    /** Um pedaço do texto: [url] nulo é texto comum; com ela, [text] é o nome do link. */
    data class Segment(val text: String, val url: String? = null)

    private val MARKDOWN_LINK = Regex("""\[([^\[\]\n]+)]\((https?://[^\s()]+)\)""", RegexOption.IGNORE_CASE)
    private val BARE_URL = Regex("""https?://[^\s<>"'\[\]]+""", RegexOption.IGNORE_CASE)

    /** A pontuação que encerra uma frase e não faz parte do endereço ("veja https://a.com."). */
    private const val TRAILING = ".,;:!?)"

    /** Os parágrafos de [text]: uma linha por parágrafo, sem as linhas vazias. */
    fun paragraphs(text: String): List<String> =
        text.replace("\r", "").split('\n').map { it.trim() }.filter { it.isNotEmpty() }

    /** [text] em pedaços de texto e de link, na ordem em que aparecem. */
    fun segments(text: String): List<Segment> {
        val segments = mutableListOf<Segment>()
        var start = 0
        for (match in MARKDOWN_LINK.findAll(text)) {
            addBare(text.substring(start, match.range.first), segments)
            val label = match.groupValues[1].trim()
            val url = match.groupValues[2]
            segments += Segment(label.ifEmpty { url }, url)
            start = match.range.last + 1
        }
        addBare(text.substring(start), segments)
        return merged(segments)
    }

    /**
     * Um link para pôr num texto que [segments] lê depois: `[nome](endereço)`, ou só o endereço
     * quando o nome é ele mesmo ou não há nome. Um endereço que não é `http`/`https` fica fora,
     * e sobra o nome. Os parênteses do endereço viram `%28` e `%29`, que abrem a mesma página.
     */
    fun markdown(label: String, url: String): String {
        val cleanLabel = label.replace('[', '(').replace(']', ')').replace(Regex("""\s+"""), " ").trim()
        val cleanUrl = escapeParentheses(url.trim())
        if (!isWebAddress(cleanUrl) || cleanUrl.any { it.isWhitespace() }) return cleanLabel
        return if (cleanLabel.isEmpty() || cleanLabel == cleanUrl) cleanUrl else "[$cleanLabel]($cleanUrl)"
    }

    /**
     * Um endereço que pode vir sem `https://` ("instagram.com/canal", como nos links de um canal
     * do YouTube) como link: o nome é o endereço como veio, e o link leva `https://` na frente.
     */
    fun siteLink(address: String): String {
        val shown = address.trim()
        if (shown.isEmpty()) return ""
        return markdown(shown, if (isWebAddress(shown)) shown else "https://$shown")
    }

    /** `(` e `)` como `%28` e `%29`, para o endereço caber em `[nome](endereço)`. */
    fun escapeParentheses(url: String): String = url.replace("(", "%28").replace(")", "%29")

    fun isWebAddress(url: String): Boolean =
        url.startsWith("https://", ignoreCase = true) || url.startsWith("http://", ignoreCase = true)

    private fun addBare(text: String, segments: MutableList<Segment>) {
        var start = 0
        for (match in BARE_URL.findAll(text)) {
            var url = match.value
            // Um ")" só é do endereço quando ele também abre um "(" (como na Wikipédia).
            while (url.isNotEmpty() && url.last() in TRAILING && !(url.last() == ')' && url.count { it == '(' } >= url.count { it == ')' })) {
                url = url.dropLast(1)
            }
            if (url.length <= "https://".length) continue
            if (match.range.first > start) segments += Segment(text.substring(start, match.range.first))
            segments += Segment(url, url)
            start = match.range.first + url.length
        }
        if (start < text.length) segments += Segment(text.substring(start))
    }

    /** Junta pedaços de texto vizinhos, que sobram de um link descartado. */
    private fun merged(segments: List<Segment>): List<Segment> {
        val result = mutableListOf<Segment>()
        for (segment in segments) {
            if (segment.text.isEmpty() && segment.url == null) continue
            val last = result.lastOrNull()
            if (last != null && last.url == null && segment.url == null) {
                result[result.lastIndex] = Segment(last.text + segment.text)
            } else {
                result += segment
            }
        }
        return result
    }
}
