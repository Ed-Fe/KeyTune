package io.github.edfe.keytune.core

/**
 * O equalizador de uma playlist, como o equalizador próprio de uma aba do KeyTune para
 * Windows: ligado ou desligado e o preset. Uma playlist sem escolha própria segue o
 * equalizador geral. Fica guardado no aparelho, não no arquivo M3U8, como no Windows,
 * em que fica no estado da aba e não na playlist.
 */
data class EqualizerChoice(val enabled: Boolean, val presetId: String) {
    fun encode(): String = (if (enabled) ON else OFF) + SEPARATOR + presetId

    companion object {
        private const val ON = "on"
        private const val OFF = "off"
        private const val SEPARATOR = ":"

        /** Lê "on:builtin:flat" ou "off:custom:abc"; qualquer outra coisa é null (sem escolha própria). */
        fun decode(text: String?): EqualizerChoice? {
            if (text.isNullOrBlank()) return null
            val state = text.substringBefore(SEPARATOR)
            val preset = text.substringAfter(SEPARATOR, "")
            if (preset.isBlank()) return null
            return when (state) {
                ON -> EqualizerChoice(true, preset)
                OFF -> EqualizerChoice(false, preset)
                else -> null
            }
        }

        /** A escolha que vale agora: a da playlist, quando ela tem uma, ou a geral. */
        fun effective(global: EqualizerChoice, own: EqualizerChoice?): EqualizerChoice = own ?: global
    }
}

/**
 * A ordem aleatória e a repetição de uma playlist, como as de cada aba do Windows.
 * [repeatMode] é um dos [RepeatModes]: 0 desligado, 1 só esta mídia, 2 a fila toda e
 * 3 "Tocar apenas esta faixa", que o Windows também guarda por aba (repeat_mode "stop").
 */
data class PlaybackModes(val shuffle: Boolean, val repeatMode: Int) {
    fun encode(): String = (if (shuffle) "1" else "0") + SEPARATOR + repeatMode

    companion object {
        private const val SEPARATOR = ":"

        fun decode(text: String?): PlaybackModes? {
            if (text.isNullOrBlank()) return null
            val shuffle = when (text.substringBefore(SEPARATOR)) {
                "1" -> true
                "0" -> false
                else -> return null
            }
            val repeat = text.substringAfter(SEPARATOR, "").toIntOrNull()?.takeIf { it in RepeatModes.ORDER } ?: return null
            return PlaybackModes(shuffle, repeat)
        }

        fun effective(global: PlaybackModes, own: PlaybackModes?): PlaybackModes = own ?: global
    }
}
