package io.github.edfe.keytune.core

/**
 * Letras sincronizadas (LRC), as mesmas regras do `lyrics/lrc.py` do Windows.
 *
 * O LRCLIB manda `syncedLyrics` em LRC: `[mm:ss.xx]texto` por linha. A leitura aceita
 * também o que aparece por aí: vários tempos na mesma linha (um refrão repetido),
 * `[mm:ss]` sem fração, `[mm:ss:xx]`, a tag `[offset:+/-ms]` e os tempos por palavra
 * `<mm:ss.xx>` do LRC "melhorado", que saem do texto.
 */
object Lrc {
    /** Uma linha com tempo: [timeMs] desde o começo da faixa. Texto vazio é um trecho sem letra. */
    data class Line(val timeMs: Long, val text: String)

    private val TIMESTAMP = Regex("""^\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val WORD_TIMESTAMP = Regex("""<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>""")
    private val OFFSET = Regex("""^\s*\[offset:\s*([+-]?\d+)\s*]\s*$""", RegexOption.IGNORE_CASE)
    private val SPACES = Regex("""\s+""")

    /**
     * As linhas com tempo de [text], em ordem de tempo. Linhas sem tempo no começo (tags
     * como `[ar:...]`, comentários, linhas em branco) ficam de fora; uma linha com tempo e
     * sem texto fica, porque marca a parte instrumental.
     */
    fun parse(text: String?): List<Line> {
        if (text.isNullOrEmpty()) return emptyList()
        var offsetMs = 0L
        data class Timed(val timeMs: Long, val order: Int, val text: String)
        val timed = mutableListOf<Timed>()
        text.replace("\r\n", "\n").replace('\r', '\n').split('\n').forEachIndexed { order, rawLine ->
            OFFSET.matchEntire(rawLine)?.let { match ->
                // No LRC, um offset positivo adianta a letra.
                offsetMs = match.groupValues[1].toLong()
                return@forEachIndexed
            }
            val stamps = mutableListOf<Long>()
            var rest = rawLine.trimStart()
            while (true) {
                val match = TIMESTAMP.find(rest) ?: break
                stamps += timestampMs(match.groupValues[1], match.groupValues[2], match.groupValues[3])
                rest = rest.substring(match.range.last + 1).trimStart()
            }
            if (stamps.isEmpty()) return@forEachIndexed
            val lineText = WORD_TIMESTAMP.replace(rest, "").trim().split(SPACES).filter { it.isNotEmpty() }.joinToString(" ")
            stamps.forEach { timed += Timed(it, order, lineText) }
        }
        return timed.sortedWith(compareBy({ it.timeMs }, { it.order }))
            .map { Line((it.timeMs - offsetMs).coerceAtLeast(0), it.text) }
    }

    /** O índice da linha que toca em [positionMs], ou -1 antes da primeira. */
    fun lineIndexAt(lines: List<Line>, positionMs: Long): Int {
        if (lines.isEmpty()) return -1
        // A última linha cujo tempo é menor ou igual à posição (bisect_right - 1).
        var low = 0
        var high = lines.size
        while (low < high) {
            val middle = (low + high) ushr 1
            if (lines[middle].timeMs <= positionMs) low = middle + 1 else high = middle
        }
        return low - 1
    }

    /** A letra como texto simples, uma linha por linha com tempo, sem os tempos. */
    fun plainText(lines: List<Line>): String = lines.joinToString("\n") { it.text }

    private fun timestampMs(minutes: String, seconds: String, fraction: String): Long {
        var value = minutes.toLong() * 60_000 + seconds.toLong() * 1000
        if (fraction.isNotEmpty()) {
            // "5" é um décimo, "12" centésimos, "123" milésimos.
            var scale = 1
            repeat(fraction.length) { scale *= 10 }
            value += fraction.toLong() * 1000 / scale
        }
        return value
    }
}
