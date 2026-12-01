package io.github.edfe.keytune.core

/**
 * O histórico de mudanças e os créditos que o KeyTune para Windows mostra em Ajuda, lidos dos
 * mesmos arquivos (a pasta `docs/changelog` e os `credits.md` de `docs`), que o build põe no APK. Aqui só
 * se escolhe o arquivo do idioma e se transforma o Markdown em linhas de lista, sem marcação.
 */
object AboutDocs {
    /** Um arquivo do histórico: a versão e o idioma ("" é o português). */
    data class ChangelogFile(val name: String, val version: String, val language: String)

    /** Uma linha de texto: [heading] para "### Adicionado", o resto é um item ou um parágrafo. */
    data class Line(val text: String, val heading: Boolean = false)

    /** Um link dos créditos: o nome e o endereço. */
    data class Link(val name: String, val url: String)

    private val CHANGELOG_NAME = Regex("""^(\d+(?:\.\d+)*)(?:\.([A-Za-z]+(?:_[A-Za-z]+)?))?\.md$""")
    private val LINK = Regex("""\[([^\]]+)]\(([^)\s]+)\)""")
    private val VERSION_HEADING = Regex("""^##\s+\[?([^\]\s]+)]?(?:\s*-\s*(\S+))?""")

    /** O idioma do app como o nome dos arquivos o escreve: "en", "es" ou "" (português). */
    fun languageSuffix(language: String): String = when (language.lowercase().substringBefore('-').substringBefore('_')) {
        "en" -> "en"
        "es" -> "es"
        else -> ""
    }

    fun parseChangelogName(name: String): ChangelogFile? {
        val match = CHANGELOG_NAME.matchEntire(name) ?: return null
        val language = match.groupValues[2].lowercase()
        return ChangelogFile(name, match.groupValues[1], if (language == "pt" || language == "pt_br") "" else language)
    }

    /**
     * Um arquivo por versão, no idioma de [language] quando existe e em português quando não,
     * da mais nova para a mais antiga. As notas da próxima versão (`unreleased`) ficam de fora.
     */
    fun changelogFiles(names: Collection<String>, language: String): List<ChangelogFile> {
        val wanted = languageSuffix(language)
        return names.mapNotNull(::parseChangelogName)
            .filter { it.language == "" || it.language == wanted }
            .groupBy { it.version }
            .map { (_, files) -> files.firstOrNull { it.language == wanted } ?: files.first() }
            .sortedWith { a, b -> compareVersions(b.version, a.version) }
    }

    fun compareVersions(a: String, b: String): Int {
        val left = a.split('.').map { it.toIntOrNull() ?: 0 }
        val right = b.split('.').map { it.toIntOrNull() ?: 0 }
        for (index in 0 until maxOf(left.size, right.size)) {
            val diff = left.getOrElse(index) { 0 }.compareTo(right.getOrElse(index) { 0 })
            if (diff != 0) return diff
        }
        return 0
    }

    /** A data do título "## [2.6.0] - 2026-11-27", ou "". */
    fun releaseDate(markdown: String): String = markdown.lineSequence()
        .firstOrNull { it.startsWith("## ") }
        ?.let { VERSION_HEADING.find(it.trim())?.groupValues?.getOrNull(2) }
        .orEmpty()

    /**
     * As notas de uma versão em linhas: cada "### Grupo" vira um cabeçalho, cada item da lista
     * uma linha (com as linhas de continuação juntadas), e cada parágrafo uma linha. O título da
     * versão fica de fora, porque já é o nome da tela.
     */
    fun changelogLines(markdown: String): List<Line> {
        val lines = mutableListOf<Line>()
        val current = StringBuilder()
        fun flush() {
            val text = plain(current.toString())
            if (text.isNotEmpty()) lines += Line(text)
            current.setLength(0)
        }
        for (raw in markdown.lines()) {
            val line = raw.trimEnd()
            val trimmed = line.trim()
            when {
                trimmed.isEmpty() -> flush()
                trimmed.startsWith("## ") || trimmed == "##" || trimmed.startsWith("# ") -> flush()
                trimmed.startsWith("#") -> {
                    flush()
                    val text = plain(trimmed.trimStart('#'))
                    if (text.isNotEmpty()) lines += Line(text, heading = true)
                }
                trimmed.startsWith("- ") || trimmed.startsWith("* ") -> {
                    flush()
                    current.append(trimmed.substring(2))
                }
                else -> {
                    if (current.isNotEmpty()) current.append(' ')
                    current.append(trimmed)
                }
            }
        }
        flush()
        return lines
    }

    /**
     * As pessoas dos créditos: os links da última seção ("## Contribuidores"), que é a que o
     * KeyTune para Windows lista depois das bibliotecas dele.
     */
    fun contributors(markdown: String): List<Link> {
        val sections = markdown.split(Regex("""(?m)^## """))
        if (sections.size < 2) return emptyList()
        return sections.last().lineSequence()
            .map { it.trim() }
            .filter { it.startsWith("- ") || it.startsWith("* ") }
            .mapNotNull { item -> LINK.find(item)?.let { Link(it.groupValues[1].trim(), it.groupValues[2]) } }
            .filter { it.url.startsWith("https://") }
            .toList()
    }

    /** O texto sem a marcação: negrito, código e links (fica o nome do link). */
    fun plain(markdown: String): String = LINK.replace(markdown) { it.groupValues[1] }
        .replace("**", "")
        .replace("`", "")
        .replace(Regex("""\s+"""), " ")
        .trim()
}
