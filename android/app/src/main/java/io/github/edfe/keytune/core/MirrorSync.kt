package io.github.edfe.keytune.core

import kotlin.math.abs

/**
 * As regras do player principal enquanto ele só espelha, calado, a faixa que outro player toca
 * depois de um crossfade (ver `Crossfader`): até onde os dois podem se afastar antes de o
 * principal ser levado de novo ao ponto do outro, e quando a faixa anterior ainda pode tocar o
 * último pedaço depois que o principal já passou para a seguinte.
 */
object MirrorSync {
    /** A diferença entre os dois players a partir da qual o principal, calado, é acertado. */
    const val DRIFT_MS = 700L

    /** O intervalo mínimo entre dois acertos: o principal precisa de um tempo para carregar depois do salto. */
    const val RESYNC_INTERVAL_MS = 5_000L

    /** Quantos acertos uma mesma faixa pode ter (numa rede lenta, cada salto atrasa de novo). */
    const val MAX_RESYNCS = 4

    /** O máximo que a faixa anterior ainda toca, descendo, depois que o principal passou para a seguinte. */
    const val DRAIN_MAX_MS = 1_500L

    /** Se o principal, calado, precisa ser levado ao ponto do player que dá o som. */
    fun needsResync(mainPositionMs: Long, leadPositionMs: Long, sinceLastResyncMs: Long, resyncs: Int): Boolean =
        resyncs < MAX_RESYNCS &&
            sinceLastResyncMs >= RESYNC_INTERVAL_MS &&
            abs(mainPositionMs - leadPositionMs) > DRIFT_MS

    /**
     * Se a faixa anterior, com [remainingMs] por tocar (null se não se sabe), segue soando até
     * acabar, descendo, depois que o principal já começou a seguinte; senão, ela para na hora.
     */
    fun shouldDrain(remainingMs: Long?): Boolean = remainingMs != null && remainingMs in 1..DRAIN_MAX_MS

    /** O volume da faixa anterior que acaba de tocar: desce em linha reta de [startLevel] até zero. */
    fun drainLevel(startLevel: Float, elapsedMs: Long, totalMs: Long): Float {
        if (totalMs <= 0) return 0f
        val left = 1f - elapsedMs.toFloat() / totalMs
        return startLevel * left.coerceIn(0f, 1f)
    }
}
