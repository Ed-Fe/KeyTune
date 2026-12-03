package io.github.edfe.keytune.core

/**
 * A hora de a voz do locutor tocar: quando o som da fala já está pronto e a música já
 * desceu, o que vier por último. A fala é preparada enquanto a música ainda está cheia,
 * para entrar sem espera assim que ela fica baixa; se a preparação demorar, a voz entra
 * quando ela termina. Cada fala toca uma vez só.
 */
class SpeechCue {
    private var soundReady = false
    private var musicLowered = false
    private var fired = false

    /** Uma fala nova (ou nenhuma): esquece a de antes. */
    fun reset() {
        soundReady = false
        musicLowered = false
        fired = false
    }

    /** O som da fala ficou pronto. Devolve true se é a hora de tocá-lo. */
    fun soundReady(): Boolean {
        soundReady = true
        return fire()
    }

    /** A música terminou de descer. Devolve true se é a hora de tocar a fala. */
    fun musicLowered(): Boolean {
        musicLowered = true
        return fire()
    }

    private fun fire(): Boolean {
        if (fired || !soundReady || !musicLowered) return false
        fired = true
        return true
    }
}
