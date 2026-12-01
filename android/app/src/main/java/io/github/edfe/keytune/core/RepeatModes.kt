package io.github.edfe.keytune.core

/**
 * Os quatro modos de repetição do KeyTune para Windows, na ordem da tecla R: desligada,
 * a faixa atual, a playlist e "Tocar apenas esta faixa", que para ao fim da faixa. Os três
 * primeiros têm os números do Media3 (`Player.REPEAT_MODE_OFF`, `ONE` e `ALL`); o último é
 * só do KeyTune, e o player fica sem repetição enquanto ele vale.
 */
object RepeatModes {
    const val OFF = 0
    const val ONE = 1
    const val ALL = 2
    const val STOP = 3

    val ORDER = listOf(OFF, ONE, ALL, STOP)

    /** O modo seguinte, como a tecla R do Windows. */
    fun next(mode: Int): Int = ORDER[(ORDER.indexOf(mode).coerceAtLeast(0) + 1) % ORDER.size]

    /** O modo que a pessoa escolheu, a partir do modo do player e de "Tocar apenas esta faixa". */
    fun of(playerMode: Int, stop: Boolean): Int = if (stop) STOP else playerMode.takeIf { it in ORDER } ?: OFF

    /** O modo que fica no player: "Tocar apenas esta faixa" (e qualquer valor estranho) deixa sem repetição. */
    fun playerMode(mode: Int): Int = if (mode == ONE || mode == ALL) mode else OFF

    /**
     * Se o player para ao fim da faixa, como o `_handle_media_end` do Windows: com "Tocar
     * apenas esta faixa", ou com a reprodução automática desligada (menos quando a faixa
     * atual repete). A sessão AutoDJ segue sozinha de propósito.
     */
    fun stopsAtEnd(playerMode: Int, stop: Boolean, autoplayNext: Boolean, autoDjSession: Boolean): Boolean =
        !autoDjSession && (stop || (!autoplayNext && playerMode != ONE))
}
