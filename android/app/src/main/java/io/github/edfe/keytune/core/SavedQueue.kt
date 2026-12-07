package io.github.edfe.keytune.core

/**
 * Uma faixa da fila guardada para voltar na próxima vez que o app abre: o endereço e o
 * que as telas mostram dela. [mediaType] é o tipo do Media3 (música, rádio, episódio...).
 */
data class SavedQueueItem(
    val location: String,
    val mediaType: Int,
    val mimeType: String? = null,
    val title: String? = null,
    val displayTitle: String? = null,
    val artist: String? = null,
    val album: String? = null,
    val station: String? = null,
    val artwork: String? = null,
    val playlistId: String? = null,
    /** Rádio e transmissão ao vivo: voltam do começo, não de uma posição. */
    val live: Boolean = false,
    val externalWeb: Boolean = false,
    val externalWebPage: Boolean = false,
)

/** A fila, a faixa atual e onde ela estava, como a sessão que o Windows restaura ao iniciar. */
data class SavedQueue(val items: List<SavedQueueItem>, val index: Int, val positionMs: Long)

object QueueRestore {
    /** Uma fila maior guarda só as faixas em volta da atual. */
    const val MAX_ITEMS = 1000

    /** Espera tranquilizar a fila antes de gravar, para uma mudança grande gravar uma vez. */
    const val SAVE_DELAY_MS = 2_000L

    /** Tocando, a posição é gravada de tempos em tempos (um desligamento não espera). */
    const val POSITION_INTERVAL_MS = 15_000L

    /**
     * O que gravar da fila [items], com a atual em [index] na posição [positionMs];
     * `null` para uma fila vazia, que não volta.
     */
    fun snapshot(items: List<SavedQueueItem>, index: Int, positionMs: Long, max: Int = MAX_ITEMS): SavedQueue? {
        if (items.isEmpty()) return null
        val current = index.coerceIn(0, items.lastIndex)
        val window = window(items.size, current, max)
        val kept = items.subList(window.first, window.last + 1)
        val keptIndex = current - window.first
        return SavedQueue(kept.toList(), keptIndex, positionOf(kept[keptIndex], positionMs))
    }

    /**
     * A fila lida do arquivo, pronta para pôr no player: sem as linhas sem endereço, com a
     * atual dentro da fila e a posição que faz sentido; `null` quando não sobra nada.
     */
    fun restorePoint(saved: SavedQueue): SavedQueue? {
        if (saved.items.isEmpty()) return null
        val wanted = saved.index.coerceIn(0, saved.items.lastIndex)
        val kept = mutableListOf<SavedQueueItem>()
        var index = -1
        saved.items.forEachIndexed { position, item ->
            if (item.location.isBlank()) return@forEachIndexed
            if (position <= wanted || index < 0) index = kept.size
            kept += item
        }
        if (kept.isEmpty()) return null
        // A atual sem endereço some: fica a anterior a ela, ou a primeira.
        val currentKept = saved.items[wanted].location.isNotBlank()
        val position = if (currentKept) positionOf(kept[index], saved.positionMs) else 0L
        return SavedQueue(kept, index, position)
    }

    /** As posições da fila que cabem em [max], com a atual no meio quando dá. */
    fun window(size: Int, index: Int, max: Int = MAX_ITEMS): IntRange {
        if (size <= max) return 0 until size
        val before = max / 2
        val start = (index - before).coerceIn(0, size - max)
        return start until start + max
    }

    private fun positionOf(item: SavedQueueItem, positionMs: Long): Long = if (item.live) 0L else positionMs.coerceAtLeast(0L)
}
