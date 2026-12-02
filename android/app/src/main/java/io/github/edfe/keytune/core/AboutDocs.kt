package io.github.edfe.keytune.core

/**
 * O manual, o histórico de mudanças e os créditos que o KeyTune para Windows mostra em Ajuda.
 * O manual e o histórico são os do Android (`android/docs/manual*.md` e a pasta
 * `android/docs/changelog`); os créditos vêm dos `credits.md` de `docs`, os mesmos do Windows.
 * O build põe todos no APK. Aqui só se escolhe o arquivo do idioma e se transforma o Markdown
 * em linhas de lista, sem marcação.
 */
object AboutDocs {
    /** O nome dos arquivos das notas da próxima versão, que aparecem primeiro, como no Windows. */
    const val UNRELEASED = "unreleased"

    /** Um arquivo do histórico: a versão e o idioma ("" é o português). */
    data class ChangelogFile(val name: String, val version: String, val language: String) {
        val unreleased: Boolean get() = version == UNRELEASED
    }

    /** Uma linha de texto: [heading] para "### Adicionado", o resto é um item ou um parágrafo. */
    data class Line(val text: String, val heading: Boolean = false)

    /** Um link dos créditos: o nome e o endereço. */
    data class Link(val name: String, val url: String)

    private val CHANGELOG_NAME = Regex("""^(\d+(?:\.\d+)*|unreleased)(?:\.([A-Za-z]+(?:_[A-Za-z]+)?))?\.md$""")
    private val TABLE_ROW = Regex("""^\|.*\|$""")
    private val TABLE_SEPARATOR = Regex("""^\|?[\s:|-]+\|[\s:|-]*$""")
    private val NUMBERED_ITEM = Regex("""^\d+[.)]\s+""")
    private val HEADING = Regex("""^(#{1,6})(?:\s+(.*?))?[\s#]*$""")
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
     * da mais nova para a mais antiga. As notas da próxima versão (`unreleased`) vêm primeiro,
     * como no Windows.
     */
    fun changelogFiles(names: Collection<String>, language: String): List<ChangelogFile> {
        val wanted = languageSuffix(language)
        return names.mapNotNull(::parseChangelogName)
            .filter { it.language == "" || it.language == wanted }
            .groupBy { it.version }
            .map { (_, files) -> files.firstOrNull { it.language == wanted } ?: files.first() }
            .sortedWith(compareByDescending<ChangelogFile> { it.unreleased }.thenComparator { a, b -> compareVersions(b.version, a.version) })
    }

    /**
     * O arquivo do manual no idioma de [language], entre [names]: `manual.en.md` em inglês,
     * `manual.es.md` em espanhol (e o inglês enquanto não houver tradução para o espanhol) e
     * `manual.md` (o português) quando não há outro. Nulo sem nenhum.
     */
    fun manualFile(names: Collection<String>, language: String): String? {
        val candidates = when (languageSuffix(language)) {
            "en" -> listOf("manual.en.md", "manual.md")
            "es" -> listOf("manual.es.md", "manual.en.md", "manual.md")
            else -> listOf("manual.md")
        }
        return candidates.firstOrNull { it in names }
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
     * versão fica de fora, porque já é o nome da tela. Com [keepLinks], cada link fica como
     * `[nome](endereço)`, para a tela que o abre ([LinkText]); sem ele, sobra só o nome.
     */
    fun changelogLines(markdown: String, keepLinks: Boolean = false): List<Line> =
        markdownLines(markdown, { if (keepLinks) plainKeepingLinks(it) else plain(it) }) { level, _ -> level >= 3 }

    /**
     * O manual em linhas, como o leitor do manual do Windows: cada título vira um cabeçalho
     * (menos o primeiro "# ", o nome do manual, que já é o nome da tela), cada item de lista ou
     * parágrafo uma linha, e cada linha de tabela "item: descrição".
     */
    fun manualLines(markdown: String): List<Line> = markdownLines(markdown, { plain(it) }) { level, first -> !(level == 1 && first) }

    /**
     * O Markdown em linhas, com cada texto limpo por [clean]. [keepHeading] recebe o nível do
     * título e se ele é o primeiro do texto, e diz se ele vira um cabeçalho; os que ficam de fora
     * só encerram o parágrafo.
     */
    private fun markdownLines(
        markdown: String,
        clean: (String) -> String,
        keepHeading: (level: Int, first: Boolean) -> Boolean,
    ): List<Line> {
        val lines = mutableListOf<Line>()
        val current = StringBuilder()
        var firstHeading = true
        var tableHeader: List<String>? = null
        var inCode = false
        fun flush() {
            val text = clean(current.toString())
            if (text.isNotEmpty()) lines += Line(text)
            current.setLength(0)
        }
        for (raw in markdown.lines()) {
            val trimmed = raw.trim()
            // Um bloco de código: cada linha fica como está, uma por linha.
            if (trimmed.startsWith("```")) {
                flush()
                inCode = !inCode
                continue
            }
            if (inCode) {
                if (trimmed.isNotEmpty()) lines += Line(trimmed)
                continue
            }
            if (TABLE_ROW.matches(trimmed)) {
                flush()
                val cells = trimmed.trim('|').split('|').map { clean(it) }
                val header = tableHeader
                when {
                    header == null -> tableHeader = cells
                    TABLE_SEPARATOR.matches(trimmed) -> Unit
                    else -> tableRowText(header, cells).takeIf { it.isNotEmpty() }?.let { lines += Line(it) }
                }
                continue
            }
            tableHeader = null
            val line = trimmed.removePrefix(">").trim()
            when {
                line.isEmpty() -> flush()
                HEADING.matches(line) -> {
                    flush()
                    val match = HEADING.matchEntire(line)!!
                    val text = clean(match.groupValues[2])
                    if (keepHeading(match.groupValues[1].length, firstHeading) && text.isNotEmpty()) lines += Line(text, heading = true)
                    firstHeading = false
                }
                line.startsWith("- ") || line.startsWith("* ") -> {
                    flush()
                    current.append(line.substring(2))
                }
                NUMBERED_ITEM.containsMatchIn(line) -> {
                    // O número fica: num passo a passo, ele diz em que passo se está.
                    flush()
                    current.append(line)
                }
                else -> {
                    if (current.isNotEmpty()) current.append(' ')
                    current.append(line)
                }
            }
        }
        flush()
        return lines
    }

    /** Uma linha de tabela como o manual do Windows a lê: "item: descrição", ou "item. coluna: valor; ...". */
    private fun tableRowText(header: List<String>, cells: List<String>): String = when (cells.size) {
        0 -> ""
        1 -> cells[0]
        2 -> "${cells[0]}: ${cells[1]}"
        else -> cells[0] + ". " + cells.drop(1).mapIndexed { index, cell ->
            val label = header.getOrElse(index + 1) { "" }
            if (label.isNotEmpty()) "$label: $cell" else cell
        }.joinToString("; ") + "."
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
    fun plain(markdown: String): String = stripMarks(LINK.replace(markdown) { it.groupValues[1] })

    /**
     * O texto sem negrito nem código, com os links da web como estão (`[nome](https://...)`);
     * um link para outro arquivo do repositório (`docs/manual.md`) fica só com o nome.
     */
    fun plainKeepingLinks(markdown: String): String =
        stripMarks(
            LINK.replace(markdown) {
                val url = it.groupValues[2]
                if (LinkText.isWebAddress(url)) "[${it.groupValues[1]}](${LinkText.escapeParentheses(url)})" else it.groupValues[1]
            },
        )

    private fun stripMarks(markdown: String): String = markdown
        .replace("**", "")
        .replace("`", "")
        .replace(Regex("""\s+"""), " ")
        .trim()
}
