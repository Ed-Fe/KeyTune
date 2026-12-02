package io.github.edfe.keytune.playback

import io.github.edfe.keytune.core.DuckCurve

/**
 * Quanto a música está abaixada pelo locutor, valendo para todos os players do app (o
 * principal e o segundo player do crossfade): os dois passam pelo [EffectsAudioProcessor],
 * que lê daqui a rampa e a aplica no próprio som, quadro a quadro.
 *
 * O locutor não pede mais o foco de áudio "com abaixamento": com ele, o sistema (ou o
 * Media3) baixava só o player principal, de uma vez, para 20%, e o devolvia de uma vez. No
 * crossfade, a faixa que entra caía e a que saía não, o que soava como um corte.
 */
object MusicDuck {
    /** Uma ordem de rampa: de [from] (no instante [startedAtNanos]) até [target] em [durationMs]. */
    class Command(
        val serial: Long,
        val from: Float,
        val target: Float,
        val durationMs: Long,
        val startedAtNanos: Long,
    ) {
        /** Onde a rampa estaria agora, pelo relógio: para um player que começa no meio dela. */
        fun levelAt(nowNanos: Long): Float = DuckCurve.level(from, target, elapsedMs(nowNanos), durationMs)

        /** Quanto da rampa ainda falta, pelo relógio. */
        fun remainingMs(nowNanos: Long): Long = (durationMs - elapsedMs(nowNanos)).coerceAtLeast(0)

        private fun elapsedMs(nowNanos: Long): Long = (nowNanos - startedAtNanos) / 1_000_000
    }

    /** A ordem de agora; o processador de cada player a lê na linha de áudio dele. */
    @Volatile
    var command: Command = Command(0, 1f, 1f, 0, 0)
        private set

    /** Quem pediu a música abaixada (o locutor do serviço, o exemplo das Preferências). */
    private val holders = mutableSetOf<Any>()

    /** [owner] vai falar: a música desce até o nível do locutor. */
    @Synchronized
    fun lower(owner: Any) {
        holders += owner
        if (command.target != DuckCurve.DUCK_GAIN) move(DuckCurve.DUCK_GAIN, DuckCurve.LOWER_MS)
    }

    /**
     * [owner] parou de falar: sem mais ninguém falando, a música volta, aos poucos ou, com
     * [immediate] (uma faixa nova sem crossfade, que já começa no volume cheio), de uma vez.
     */
    @Synchronized
    fun restore(owner: Any, immediate: Boolean = false) {
        holders -= owner
        if (holders.isNotEmpty()) return
        val current = command
        if (current.target == 1f && (!immediate || current.remainingMs(System.nanoTime()) == 0L)) return
        move(1f, if (immediate) 0L else DuckCurve.RESTORE_MS)
    }

    private fun move(target: Float, durationMs: Long) {
        val now = System.nanoTime()
        val current = command
        command = Command(current.serial + 1, current.levelAt(now), target, durationMs, now)
    }
}
