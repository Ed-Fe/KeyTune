package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/**
 * As contas do crossfade e do fade ao pausar, iguais às do KeyTune para Windows: a faixa que
 * entra sobe pelo seno e a que sai desce pelo cosseno, e um fade curto de 180 ms, em 8 passos,
 * antes de pausar ou parar.
 *
 * O Windows passa o seno e o cosseno ao volume do MPV, que é cúbico (o ganho é o volume ao
 * cubo, `softvol` do MPV). Por isso aqui a amplitude é o seno e o cosseno ao cubo: a que entra
 * fica quase inaudível no primeiro terço e a que sai some no último, e no meio as duas ficam
 * em cerca de -9 dB. Com seno e cosseno puros (potência igual), as duas soavam altas juntas
 * por quase todo o crossfade, e a passagem não era a mesma do Windows.
 */
object CrossfadeCurve {
    /** O maior crossfade, em segundos (0 desliga). */
    const val MAX_SECONDS = 12

    /** O fade curto antes de pausar ou parar. */
    const val SHORT_FADE_MS = 180L
    const val SHORT_FADE_STEPS = 8

    /** Quanto antes do crossfade a faixa que entra começa a carregar no segundo player. */
    const val LOCAL_LEAD_MS = 1_200L
    const val STREAM_LEAD_MS = 3_000L

    /** Quanto o crossfade espera o segundo player ficar pronto antes de desistir. */
    const val LOCAL_TIMEOUT_MS = 5_000L
    const val STREAM_TIMEOUT_MS = 15_000L

    /** O volume da faixa que entra, com [progress] de 0 a 1. */
    fun incoming(progress: Double, volume: Float = 1f): Float =
        (volume * mpvGain(sin(PI / 2 * progress.coerceIn(0.0, 1.0)))).toFloat()

    /** O volume da faixa que sai, com [progress] de 0 a 1. */
    fun outgoing(progress: Double, volume: Float = 1f): Float =
        (volume * mpvGain(cos(PI / 2 * progress.coerceIn(0.0, 1.0)))).toFloat()

    /**
     * A amplitude que o MPV dá a um volume de 0 a 1: o volume ao cubo. É o que o Windows ouve
     * quando põe o seno ou o cosseno do crossfade no volume do player.
     */
    fun mpvGain(volume: Double): Double {
        val level = volume.coerceIn(0.0, 1.0)
        return level * level * level
    }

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

    /**
     * A folga do crossfade automático, como `_crossfade_startup_headroom_ms` no Windows: ele
     * começa este tanto antes do ponto exato, metade do crossfade entre 0,3 s e 1,2 s, para
     * que a faixa que sai termine de descer antes de acabar, mesmo que a próxima demore um
     * pouco a sair no alto-falante.
     */
    fun startupHeadroomMs(crossfadeMs: Long): Long =
        if (crossfadeMs <= 0) 0L else (crossfadeMs / 2).coerceIn(MIN_HEADROOM_MS, MAX_HEADROOM_MS)

    /** No crossfade automático, o ponto da faixa que sai onde as duas começam a tocar juntas. */
    fun startPosition(durationMs: Long, crossfadeMs: Long): Long =
        (durationMs - crossfadeMs - startupHeadroomMs(crossfadeMs)).coerceAtLeast(0L)

    /** Se já é hora de carregar a próxima faixa no segundo player. */
    fun shouldPrepare(positionMs: Long, durationMs: Long, crossfadeMs: Long, leadMs: Long): Boolean =
        fits(durationMs, crossfadeMs) &&
            durationMs - positionMs <= crossfadeMs + startupHeadroomMs(crossfadeMs) + leadMs

    /** Os volumes das duas faixas num instante do crossfade, e se ele já terminou. */
    data class Volumes(val incoming: Float, val outgoing: Float, val done: Boolean)

    /**
     * Os volumes num instante de um crossfade de [lengthMs].
     *
     * [incomingElapsedMs] é quanto a faixa que entra já tocou desde que o som dela saiu, ou
     * null enquanto ela ainda carrega: aí ela fica em silêncio e a que sai segue inteira.
     *
     * [outgoingRemainingMs] é quanto falta da faixa que sai, em tempo real, ou null se não se
     * sabe. Ela desce pelo relógio, mas nunca mais devagar do que o que sobra dela: chega ao
     * silêncio exatamente quando acaba, em vez de acabar ainda alta (o corte).
     */
    fun volumes(incomingElapsedMs: Long?, outgoingRemainingMs: Long?, lengthMs: Long): Volumes {
        val incoming = if (incomingElapsedMs == null) 0.0 else progress(incomingElapsedMs, lengthMs)
        val byEnd = when {
            outgoingRemainingMs == null -> 0.0
            lengthMs <= 0 -> 1.0
            else -> 1.0 - outgoingRemainingMs.toDouble() / lengthMs
        }
        val outgoing = maxOf(incoming, byEnd).coerceIn(0.0, 1.0)
        return Volumes(incoming(incoming), outgoing(outgoing), done = incoming >= 1.0)
    }

    private const val MIN_HEADROOM_MS = 300L
    private const val MAX_HEADROOM_MS = 1_200L
}
