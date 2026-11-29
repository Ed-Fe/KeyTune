package io.github.edfe.keytune.core

/** Uma posição dentro de uma mídia, com um nome opcional. */
data class Bookmark(
    val id: String,
    val positionMs: Long,
    val name: String = "",
    val createdEpochSeconds: Long = 0,
)

/**
 * As regras dos marcadores, as mesmas do KeyTune do Windows: ordem, duplicatas,
 * próximo e anterior. Nada aqui depende do Android.
 */
object Bookmarks {
    /** Um marcador novo a menos disto de um que já existe é o mesmo marcador. */
    const val DUPLICATE_WINDOW_MS = 1_000L

    /** "Próximo marcador" ignora o que está logo à frente, para não ficar parado nele. */
    const val NEXT_MARGIN_MS = 500L

    /** "Marcador anterior" pula o que acabou de tocar, senão o botão repetido não sai do lugar. */
    const val PREVIOUS_MARGIN_MS = 1_500L

    const val MAX_NAME_LENGTH = 200

    fun cleanName(name: String?): String =
        name.orEmpty().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ").take(MAX_NAME_LENGTH)

    fun sorted(bookmarks: Collection<Bookmark>): List<Bookmark> =
        bookmarks.sortedWith(compareBy<Bookmark>({ it.positionMs }, { it.createdEpochSeconds }, { it.id }))

    /** O número do marcador na ordem da faixa, a partir de 1; 0 se ele não estiver na lista. */
    fun number(bookmarks: Collection<Bookmark>, bookmark: Bookmark): Int =
        sorted(bookmarks).indexOfFirst { it.id == bookmark.id } + 1

    fun near(bookmarks: Collection<Bookmark>, positionMs: Long, windowMs: Long = DUPLICATE_WINDOW_MS): Bookmark? =
        sorted(bookmarks).firstOrNull { kotlin.math.abs(it.positionMs - positionMs) < windowMs }

    fun next(bookmarks: Collection<Bookmark>, positionMs: Long): Bookmark? {
        val threshold = positionMs.coerceAtLeast(0L) + NEXT_MARGIN_MS
        return sorted(bookmarks).firstOrNull { it.positionMs > threshold }
    }

    fun previous(bookmarks: Collection<Bookmark>, positionMs: Long): Bookmark? {
        val threshold = positionMs.coerceAtLeast(0L) - PREVIOUS_MARGIN_MS
        return sorted(bookmarks).lastOrNull { it.positionMs < threshold }
    }
}
