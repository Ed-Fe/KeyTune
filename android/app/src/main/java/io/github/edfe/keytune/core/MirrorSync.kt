package io.github.edfe.keytune.core

import kotlin.math.abs

/**
 * As regras do player principal enquanto ele só espelha, calado, a faixa que outro player toca
 * depois de um crossfade (ver `Crossfader`): até onde os dois podem se afastar antes de o
 * principal ser levado de novo ao ponto do outro, quanto à frente ele vai (o tempo que ele leva
 * para voltar a tocar depois do salto), quanto o outro pode ficar travado antes de o som voltar
 * ao principal, e quando a faixa anterior ainda pode tocar o último pedaço depois que o
 * principal já passou para a seguinte.
 */
object MirrorSync {
    /** A diferença entre os dois players a partir da qual o principal, calado, é acertado. */
    const val DRIFT_MS = 300L

    /** O intervalo mínimo entre dois acertos: o principal precisa de um tempo para carregar depois do salto. */
    const val RESYNC_INTERVAL_MS = 5_000L

    /** Quantos acertos uma mesma faixa pode ter (numa rede lenta, cada salto atrasa de novo). */
    const val MAX_RESYNCS = 6

    /** O máximo que o principal vai à frente no salto, para compensar o tempo que ele leva para voltar a tocar. */
    const val MAX_LAG_MS = 3_000L

    /** Quanto tempo depois de um acerto o atraso do principal é medido (ele já voltou a tocar). */
    const val LAG_SETTLE_MS = 1_500L

    /** Quanto o player que dá o som pode ficar carregando, com o principal tocando, antes de o som voltar ao principal. */
    const val STALL_MS = 1_500L

    /** Quanto o principal pode demorar a deixar a faixa depois de levado ao fim dela, antes de o som voltar a ele. */
    const val END_WAIT_MS = 1_500L

    /** O máximo que a faixa anterior ainda toca, descendo, depois que o principal passou para a seguinte. */
    const val DRAIN_MAX_MS = 1_500L

    /** Se o principal, calado, precisa ser levado ao ponto do player que dá o som. */
    fun needsResync(mainPositionMs: Long, leadPositionMs: Long, sinceLastResyncMs: Long, resyncs: Int): Boolean =
        resyncs < MAX_RESYNCS &&
            sinceLastResyncMs >= RESYNC_INTERVAL_MS &&
            abs(mainPositionMs - leadPositionMs) > DRIFT_MS

    /**
     * O avanço do próximo salto do principal: o de agora mais o quanto ele ainda ficou atrás
     * ([behindMs], negativo se ficou à frente) depois do último salto, dentro de 0 a [MAX_LAG_MS].
     */
    fun nextLag(currentLagMs: Long, behindMs: Long): Long = (currentLagMs + behindMs).coerceIn(0L, MAX_LAG_MS)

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
