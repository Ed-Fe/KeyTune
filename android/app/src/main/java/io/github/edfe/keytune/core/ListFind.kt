package io.github.edfe.keytune.core

import java.text.Normalizer
import java.util.Locale

/**
 * O Localizar das listas, como o `Ctrl+F`, o `F3` e o `Shift+F3` do Windows: acha o texto
 * em qualquer parte do nome, sem ligar para acentos nem maiúsculas, e dá a volta na lista.
 */
object ListFind {
    private val MARKS = Regex("\\p{Mn}+")

    /** O texto sem acentos e em minúsculas, como o `normalize_search_text` do Windows. */
    fun fold(text: String): String =
        MARKS.replace(Normalizer.normalize(text, Normalizer.Form.NFKD), "").lowercase(Locale.ROOT).trim()

    /** Se algum dos textos (o título ou o detalhe da linha) contém [query]. */
    fun matches(texts: List<String>, query: String): Boolean {
        val needle = fold(query)
        if (needle.isEmpty()) return false
        return texts.any { fold(it).contains(needle) }
    }

    /**
     * A próxima linha (ou a anterior, sem [forward]) em que [matches] vale, entre [count]
     * linhas, a partir de [start]. Com [includeStart], a própria linha de partida conta (é a
     * primeira busca, como no Windows); sem linha de partida, começa pelo início ou pelo fim.
     * Dá a volta na lista e, se só a linha de partida combina, volta a ela. Null sem resultado.
     */
    fun next(count: Int, start: Int?, forward: Boolean, includeStart: Boolean, matches: (Int) -> Boolean): Int? {
        if (count <= 0) return null
        val from = start?.takeIf { it in 0 until count }
        val origin = from ?: if (forward) 0 else count - 1
        val first = if (includeStart || from == null) 0 else 1
        val step = if (forward) 1 else -1
        for (offset in first until count + first) {
            val index = Math.floorMod(origin + step * offset, count)
            if (matches(index)) return index
        }
        return null
    }
}
