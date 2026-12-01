package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/**
 * As contas do crossfade e do fade ao pausar, iguais às do KeyTune para Windows: curva de
 * potência igual (a faixa que entra sobe pelo seno, a que sai desce pelo cosseno, e o volume
 * somado não afunda no meio) e um fade curto de 180 ms, em 8 passos, antes de pausar ou parar.
 */
object CrossfadeCurve {
    /** O maior crossfade, em segundos (0 desliga). */
    const val MAX_SECONDS = 12

    /** O fade curto antes de pausar ou parar. */
    const val SHORT_FADE_MS = 180L
    const val SHORT_FADE_STEPS = 8

    /** Quanto antes do crossfade a faixa que sai começa a carregar no segundo player. */
    const val LOCAL_LEAD_MS = 1_200L
    const val STREAM_LEAD_MS = 3_000L

    /**
     * Na troca manual, o ponto da faixa atual onde as duas começam juntas fica este tanto à
     * frente: o tempo de o segundo player carregar a faixa atual (que ele já tem no cache).
     */
    const val MANUAL_LOCAL_LEAD_MS = 300L
    const val MANUAL_STREAM_LEAD_MS = 900L

    /** Quanto o crossfade espera o segundo player ficar pronto antes de desistir. */
    const val LOCAL_TIMEOUT_MS = 5_000L
    const val STREAM_TIMEOUT_MS = 15_000L

    /** O volume da faixa que entra, com [progress] de 0 a 1. */
    fun incoming(progress: Double, volume: Float = 1f): Float =
        (volume * sin(PI / 2 * progress.coerceIn(0.0, 1.0))).toFloat()

    /** O volume da faixa que sai, com [progress] de 0 a 1. */
    fun outgoing(progress: Double, volume: Float = 1f): Float =
        (volume * cos(PI / 2 * progress.coerceIn(0.0, 1.0))).toFloat()

    /** O andamento do crossfade, de 0 a 1, depois de [elapsedMs] de [lengthMs]. */
    fun progress(elapsedMs: Long, lengthMs: Long): Double =
        if (lengthMs <= 0) 1.0 else (elapsedMs.toDouble() / lengthMs).coerceIn(0.0, 1.0)

    /** O volume no passo [step] (de 1 a [SHORT_FADE_STEPS]) do fade curto. */
    fun shortFadeVolume(step: Int, volume: Float = 1f): Float =
        volume * (1f - step.coerceIn(0, SHORT_FADE_STEPS).toFloat() / SHORT_FADE_STEPS)

    /**
     * Se a faixa dá crossfade: precisa ter duração conhecida e ser mais longa que o crossfade
     * com folga, para que a entrada da próxima não comece antes da metade desta.
     */
    fun fits(durationMs: Long, crossfadeMs: Long): Boolean =
        crossfadeMs > 0 && durationMs > 0 && durationMs >= crossfadeMs * 2

    /** Se já é hora de carregar o fim da faixa no segundo player. */
    fun shouldPrepare(positionMs: Long, durationMs: Long, crossfadeMs: Long, leadMs: Long): Boolean =
        fits(durationMs, crossfadeMs) && durationMs - positionMs <= crossfadeMs + leadMs
}
