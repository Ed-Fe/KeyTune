package io.github.edfe.keytune.core

/**
 * Uma posição dentro da mídia como o relógio do player mostra ("1:02:03", "4:05"),
 * igual ao KeyTune do Windows. Posições negativas contam como o início.
 */
object PositionText {
    fun format(milliseconds: Long): String {
        val totalSeconds = (milliseconds.coerceAtLeast(0L)) / 1000L
        val hours = totalSeconds / 3600
        val minutes = (totalSeconds % 3600) / 60
        val seconds = totalSeconds % 60
        return if (hours > 0) {
            "%d:%02d:%02d".format(hours, minutes, seconds)
        } else {
            "%d:%02d".format(minutes, seconds)
        }
    }
}
