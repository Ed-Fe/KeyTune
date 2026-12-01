package io.github.edfe.keytune.core

/**
 * Versões e canais de atualização, como `src/player/update/channels.py` do Windows.
 *
 * O canal estável recebe só as releases normais (`vX.Y.Z`). O canal alfa recebe também as
 * pré-releases que o workflow publica a cada push no branch `alpha`, com versões como
 * `2.7.0-alpha.12`. A comparação segue o SemVer: uma alfa vem antes da estável de mesmo
 * número (`2.7.0-alpha.12` < `2.7.0`), e alfas do mesmo número se ordenam pelo contador
 * (`alpha.9` < `alpha.10`).
 */
object UpdateChannels {
    const val STABLE = "stable"
    const val ALPHA = "alpha"
    val CHANNELS = listOf(STABLE, ALPHA)

    private val VERSION_PATTERN = Regex("""(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?""")

    data class Version(val core: List<Int>, val prerelease: List<String> = emptyList()) : Comparable<Version> {
        val isPrerelease: Boolean get() = prerelease.isNotEmpty()

        override fun compareTo(other: Version): Int {
            val left = trimmed(core)
            val right = trimmed(other.core)
            for (index in 0 until maxOf(left.size, right.size)) {
                val difference = left.getOrElse(index) { 0 }.compareTo(right.getOrElse(index) { 0 })
                if (difference != 0) return difference
            }
            // Sem pré-release ordena depois de qualquer pré-release do mesmo número.
            if (prerelease.isEmpty() || other.prerelease.isEmpty()) {
                return other.prerelease.size.coerceAtMost(1) - prerelease.size.coerceAtMost(1)
            }
            for (index in 0 until minOf(prerelease.size, other.prerelease.size)) {
                val difference = compareIdentifier(prerelease[index], other.prerelease[index])
                if (difference != 0) return difference
            }
            return prerelease.size.compareTo(other.prerelease.size)
        }

        override fun toString(): String {
            val text = core.joinToString(".")
            return if (prerelease.isEmpty()) text else "$text-${prerelease.joinToString(".")}"
        }

        private companion object {
            fun trimmed(core: List<Int>): List<Int> = core.dropLastWhile { it == 0 }.ifEmpty { listOf(0) }

            /** Números vêm antes de textos; números se comparam pelo valor, textos sem caixa. */
            fun compareIdentifier(left: String, right: String): Int {
                val leftNumber = left.takeIf { it.all(Char::isDigit) }?.toBigIntegerOrNull()
                val rightNumber = right.takeIf { it.all(Char::isDigit) }?.toBigIntegerOrNull()
                return when {
                    leftNumber != null && rightNumber != null -> leftNumber.compareTo(rightNumber)
                    leftNumber != null -> -1
                    rightNumber != null -> 1
                    else -> left.lowercase().compareTo(right.lowercase())
                }
            }
        }
    }

    /** Uma release do GitHub, só com o que o atualizador usa. */
    data class Release(
        val tagName: String,
        val name: String = "",
        val draft: Boolean = false,
        val prerelease: Boolean = false,
        val body: String = "",
        val pageUrl: String = "",
        val assets: List<Asset> = emptyList(),
    ) {
        val version: String get() = normalizeVersion(tagName.ifBlank { name })

        fun asset(fileName: String): Asset? = assets.firstOrNull { it.name.equals(fileName, ignoreCase = true) }
    }

    data class Asset(val name: String, val url: String, val sizeBytes: Long = 0)

    fun normalizeChannel(value: String?): String {
        val text = value.orEmpty().trim().lowercase()
        return if (text in CHANNELS) text else STABLE
    }

    /**
     * O canal de quem ainda não escolheu um, como `default_update_channel` no Windows: quem
     * roda uma versão de teste (`2.7.0-alpha.3`, com hífen antes do `+`) continua no alfa.
     */
    fun defaultChannel(appVersion: String?): String =
        if ('-' in appVersion.orEmpty().substringBefore('+')) ALPHA else STABLE

    /** O canal guardado; sem nenhum guardado, o padrão da versão [appVersion]. */
    fun storedChannel(value: String?, appVersion: String?): String =
        if (value == null) defaultChannel(appVersion) else normalizeChannel(value)

    /** Lê `v2.7.0-alpha.3`, `2.6.0` ou `KeyTune 2.6`; o que não tiver número vira 0. */
    fun parseVersion(value: String?): Version {
        val match = VERSION_PATTERN.find(stripV(value)) ?: return Version(listOf(0))
        val core = match.groupValues[1].split(".").map { it.toIntOrNull() ?: Int.MAX_VALUE }
        val prerelease = match.groupValues[2].split(".").filter { it.isNotEmpty() }
        return Version(core, prerelease)
    }

    /** A versão sem o `v` nem texto em volta, com a parte de pré-release (`2.7.0-alpha.3`). */
    fun normalizeVersion(value: String?): String {
        val text = stripV(value)
        val match = VERSION_PATTERN.find(text) ?: return text
        val prerelease = match.groupValues[2]
        return if (prerelease.isEmpty()) match.groupValues[1] else "${match.groupValues[1]}-$prerelease"
    }

    /** -1, 0 ou 1, como no SemVer; `2.6` e `2.6.0` são iguais. */
    fun compareVersions(left: String?, right: String?): Int = parseVersion(left).compareTo(parseVersion(right)).coerceIn(-1, 1)

    fun isNewerVersion(candidate: String?, current: String?): Boolean = compareVersions(candidate, current) > 0

    fun isPrereleaseVersion(value: String?): Boolean = parseVersion(value).isPrerelease

    /**
     * A release mais nova que o canal aceita, entre as que trazem os arquivos certos.
     *
     * O canal estável nunca escolhe uma pré-release, nem uma release cujo número tenha parte
     * de pré-release (`-alpha`), mesmo que alguém esqueça de marcá-la. O alfa escolhe a mais
     * nova de todas, estável ou alfa. Rascunhos ficam de fora.
     */
    fun pickRelease(releases: List<Release>, channel: String?, hasRequiredAssets: (Release) -> Boolean = { true }): Release? {
        val normalized = normalizeChannel(channel)
        var best: Release? = null
        var bestVersion: Version? = null
        for (release in releases) {
            if (release.draft) continue
            val text = release.version
            if (text.isEmpty() || !text[0].isDigit()) continue
            val version = parseVersion(text)
            if (normalized == STABLE && (release.prerelease || version.isPrerelease)) continue
            if (!hasRequiredAssets(release)) continue
            if (bestVersion == null || version > bestVersion) {
                best = release
                bestVersion = version
            }
        }
        return best
    }

    /** As notas da release (Markdown) como texto simples, para a caixa de diálogo e o TalkBack. */
    fun notesToPlainText(notes: String?): String {
        var text = notes.orEmpty().trim()
        if (text.isEmpty()) return ""
        text = text.replace(Regex("""(?m)^[ \t]{0,3}#{1,6}[ \t]*"""), "")
        text = text.replace(Regex("""(?m)^\s*>\s?"""), "")
        text = text.replace(Regex("""(?m)^\s*```.*$"""), "")
        text = text.replace(Regex("""\[([^\]]+)\]\(([^)]+)\)"""), "$1 ($2)")
        text = text.replace(Regex("""`([^`\r\n]+)`"""), "$1")
        text = text.replace(Regex("""(\*\*|__)(.+?)\1"""), "$2")
        text = text.replace(Regex("""(?<!\w)([*_])(.+?)\1"""), "$2")
        text = text.replace(Regex("""(?m)^\[(\d+(?:\.\d+)*)\]"""), "$1")
        return text.lines().joinToString("\n") { it.trimEnd() }.trim()
    }

    /** O SHA-256 que um arquivo `.sha256` traz (o primeiro bloco de 64 dígitos hexadecimais). */
    fun checksumFrom(text: String?): String? =
        Regex("""\b[a-fA-F0-9]{64}\b""").find(text.orEmpty())?.value?.lowercase()

    private fun stripV(value: String?): String {
        val text = value.orEmpty().trim()
        return if (text.startsWith("v") || text.startsWith("V")) text.substring(1) else text
    }
}
