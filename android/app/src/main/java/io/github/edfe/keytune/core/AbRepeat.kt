package io.github.edfe.keytune.core

/** Um trecho para repetir, do início ao fim, em milissegundos. */
data class AbRange(val startMs: Long, val endMs: Long)

/**
 * Repetição A-B: os limites do trecho, como no KeyTune do Windows. Quem repete é
 * o player; aqui só se decide de onde a onde.
 */
object AbRepeat {
    /** Um trecho mais curto que isto não dá para ouvir; vira engano de toque. */
    const val MIN_LENGTH_MS = 500L

    /** Os dois pontos em ordem, ou `null` se o trecho for curto demais. */
    fun ordered(firstMs: Long, secondMs: Long): AbRange? {
        val first = firstMs.coerceAtLeast(0L)
        val second = secondMs.coerceAtLeast(0L)
        val start = minOf(first, second)
        val end = maxOf(first, second)
        if (end - start < MIN_LENGTH_MS) return null
        return AbRange(start, end)
    }

    /**
     * O trecho entre os marcadores em volta de [positionMs]: do último marcador até a
     * posição (ou do começo, se não houver nenhum antes) até o primeiro marcador depois.
     * `null` quando não há marcador depois.
     */
    fun betweenBookmarks(bookmarks: Collection<Bookmark>, positionMs: Long): AbRange? {
        val position = positionMs.coerceAtLeast(0L)
        val ordered = Bookmarks.sorted(bookmarks)
        var start = 0L
        for (bookmark in ordered) {
            if (bookmark.positionMs <= position) start = bookmark.positionMs else break
        }
        val end = ordered.firstOrNull { it.positionMs > position && it.positionMs - start >= MIN_LENGTH_MS }
            ?: return null
        return AbRange(start, end.positionMs)
    }
}

/**
 * O botão de repetição A-B: o primeiro toque marca o início, o segundo marca o fim
 * e liga a repetição, o terceiro desliga.
 */
class AbLoopState {
    sealed interface Result {
        data class StartMarked(val positionMs: Long) : Result
        data class LoopOn(val range: AbRange) : Result
        data object TooShort : Result
        data object Off : Result
    }

    var pendingStartMs: Long? = null
        private set
    var range: AbRange? = null
        private set

    val isLooping: Boolean get() = range != null

    fun press(positionMs: Long): Result {
        if (range != null) {
            clear()
            return Result.Off
        }
        val start = pendingStartMs
        if (start == null) {
            pendingStartMs = positionMs.coerceAtLeast(0L)
            return Result.StartMarked(pendingStartMs!!)
        }
        val ordered = AbRepeat.ordered(start, positionMs) ?: return Result.TooShort
        pendingStartMs = null
        range = ordered
        return Result.LoopOn(ordered)
    }

    fun set(newRange: AbRange) {
        pendingStartMs = null
        range = newRange
    }

    fun clear() {
        pendingStartMs = null
        range = null
    }
}
