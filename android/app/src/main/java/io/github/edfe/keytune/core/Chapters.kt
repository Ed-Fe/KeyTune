package io.github.edfe.keytune.core

/**
 * Os capítulos de uma mídia e as contas para andar entre eles, como em
 * `src/player/chapters/models.py` do KeyTune para Windows.
 *
 * Os capítulos vêm do arquivo (MP3 com quadros CHAP, M4B e M4A), do vídeo do YouTube ou
 * do feed do podcast. Aqui eles viram uma lista só, em ordem, e as funções dizem em qual
 * capítulo uma posição está e para onde as teclas de próximo e anterior levam.
 */
data class Chapter(val title: String, val startMs: Long)

object Chapters {
    /** "Capítulo anterior" logo depois do início vai ao de trás; mais adiante, volta ao começo do atual. */
    const val RESTART_CURRENT_AFTER_MS = 3_000L

    /** O próximo capítulo não pode cair no mesmo por causa de um arredondamento da posição. */
    private const val NEXT_MARGIN_MS = 250L

    private fun clean(title: String?): String = title.orEmpty().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

    /** Em ordem de início, sem repetidos e sem posições negativas; no mesmo ponto vale o que tem título. */
    fun normalize(chapters: List<Chapter>): List<Chapter> {
        val byStart = LinkedHashMap<Long, Chapter>()
        for (chapter in chapters) {
            val start = chapter.startMs.coerceAtLeast(0)
            val title = clean(chapter.title)
            val existing = byStart[start]
            if (existing == null || (existing.title.isEmpty() && title.isNotEmpty())) byStart[start] = Chapter(title, start)
        }
        val sorted = byStart.values.sortedBy { it.startMs }
        // Um capítulo só não ajuda a andar: é a mídia inteira.
        return if (sorted.size < 2) emptyList() else sorted
    }

    /** Pares de título e início em segundos, como os do YouTube e os dos feeds de podcast. */
    fun fromSeconds(entries: List<Pair<String?, Double>>): List<Chapter> =
        normalize(entries.filter { !it.second.isNaN() }.map { Chapter(clean(it.first), Math.round(it.second * 1000)) })

    /** Índice do capítulo que contém [positionMs]; -1 antes do primeiro. */
    fun indexAt(chapters: List<Chapter>, positionMs: Long): Int {
        val position = positionMs.coerceAtLeast(0)
        var current = -1
        for ((index, chapter) in chapters.withIndex()) {
            if (chapter.startMs <= position) current = index else break
        }
        return current
    }

    /** Para onde "próximo" leva; null no último. */
    fun nextIndex(chapters: List<Chapter>, positionMs: Long): Int? {
        val position = positionMs.coerceAtLeast(0) + NEXT_MARGIN_MS
        return chapters.indexOfFirst { it.startMs > position }.takeIf { it >= 0 }
    }

    /** Para onde "anterior" leva; null quando não há para onde voltar. */
    fun previousIndex(chapters: List<Chapter>, positionMs: Long, restartAfterMs: Long = RESTART_CURRENT_AFTER_MS): Int? {
        if (chapters.isEmpty()) return null
        val position = positionMs.coerceAtLeast(0)
        val current = indexAt(chapters, position)
        if (current < 0) return null
        if (position - chapters[current].startMs > restartAfterMs) return current
        return if (current > 0) current - 1 else null
    }
}
