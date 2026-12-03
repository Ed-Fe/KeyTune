package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.log10

class CrossfadeCurveTest {
    @Test
    fun windowsCurve() {
        assertEquals(0f, CrossfadeCurve.incoming(0.0), 1e-6f)
        assertEquals(1f, CrossfadeCurve.outgoing(0.0), 1e-6f)
        assertEquals(1f, CrossfadeCurve.incoming(1.0), 1e-6f)
        assertEquals(0f, CrossfadeCurve.outgoing(1.0), 1e-6f)
        // O seno e o cosseno no volume cúbico do MPV: no meio, as duas em cerca de -9 dB.
        val inMid = CrossfadeCurve.incoming(0.5)
        val outMid = CrossfadeCurve.outgoing(0.5)
        assertEquals(inMid, outMid, 1e-6f)
        assertEquals(-9.03, 20 * log10(inMid.toDouble()), 0.01)
        // No primeiro terço, a que entra ainda quase não se ouve; no último, a que sai.
        assertTrue(CrossfadeCurve.incoming(1.0 / 3) < 0.13f)
        assertTrue(CrossfadeCurve.outgoing(2.0 / 3) < 0.13f)
        // Mesmo volume que o Windows com o volume do MPV em 50: a amplitude é 0,5 ao cubo.
        assertEquals(0.125, CrossfadeCurve.mpvGain(0.5), 1e-9)
        assertEquals(0.5f, CrossfadeCurve.incoming(1.0, volume = 0.5f), 1e-6f)
    }

    @Test
    fun curvesNeverGoBackwards() {
        var lastIn = 0f
        var lastOut = 1f
        for (step in 0..100) {
            val progress = step / 100.0
            val incoming = CrossfadeCurve.incoming(progress)
            val outgoing = CrossfadeCurve.outgoing(progress)
            assertTrue(incoming >= lastIn && outgoing <= lastOut)
            lastIn = incoming
            lastOut = outgoing
        }
    }

    @Test
    fun progressIsClamped() {
        assertEquals(0.0, CrossfadeCurve.progress(-5, 1000), 0.0)
        assertEquals(0.5, CrossfadeCurve.progress(500, 1000), 1e-9)
        assertEquals(1.0, CrossfadeCurve.progress(5000, 1000), 0.0)
        assertEquals(1.0, CrossfadeCurve.progress(0, 0), 0.0)
    }

    @Test
    fun shortFadeGoesToSilenceInEightSteps() {
        assertEquals(1f, CrossfadeCurve.shortFadeVolume(0), 0f)
        assertEquals(0.5f, CrossfadeCurve.shortFadeVolume(4), 1e-6f)
        assertEquals(0f, CrossfadeCurve.shortFadeVolume(CrossfadeCurve.SHORT_FADE_STEPS), 0f)
    }

    @Test
    fun preparesOnlyNearTheEndOfLongEnoughTracks() {
        val minute = 60_000L
        assertFalse(CrossfadeCurve.shouldPrepare(0, 3 * minute, 0, 1_200))
        assertFalse(CrossfadeCurve.shouldPrepare(minute, 3 * minute, 6_000, 1_200))
        assertTrue(CrossfadeCurve.shouldPrepare(3 * minute - 7_000, 3 * minute, 6_000, 1_200))
        assertFalse(CrossfadeCurve.fits(10_000, 6_000))
        assertFalse(CrossfadeCurve.fits(-1, 6_000))
        assertTrue(CrossfadeCurve.fits(12_000, 6_000))
    }

    @Test
    fun automaticCrossfadeStartsWithTheWindowsHeadroom() {
        // Metade do crossfade, entre 0,3 s e 1,2 s, como no Windows.
        assertEquals(1_200L, CrossfadeCurve.startupHeadroomMs(3_000))
        assertEquals(300L, CrossfadeCurve.startupHeadroomMs(500))
        assertEquals(1_200L, CrossfadeCurve.startupHeadroomMs(12_000))
        assertEquals(0L, CrossfadeCurve.startupHeadroomMs(0))
        assertEquals(175_800L, CrossfadeCurve.startPosition(180_000, 3_000))
        // O fim da faixa começa a carregar antes da folga e do crossfade.
        assertFalse(CrossfadeCurve.shouldPrepare(180_000 - 5_500, 180_000, 3_000, 1_200))
        assertTrue(CrossfadeCurve.shouldPrepare(180_000 - 5_400, 180_000, 3_000, 1_200))
    }

    /** Um passo do crossfade simulado: o instante, em ms desde o ponto de início, e os volumes. */
    private data class Tick(val atMs: Long, val outgoingRemainingMs: Long, val volumes: CrossfadeCurve.Volumes)

    /**
     * Simula um crossfade automático de [crossfadeMs] numa faixa de [durationMs]: o crossfade
     * começa [handOffMs] depois do ponto com folga (o passo do relógio), e o som da próxima só
     * sai [incomingDelayMs] depois disso (o tempo de ela sair no alto-falante, ou de carregar).
     */
    private fun simulate(durationMs: Long, crossfadeMs: Long, handOffMs: Long, incomingDelayMs: Long): List<Tick> {
        val startAt = CrossfadeCurve.startPosition(durationMs, crossfadeMs)
        val length = minOf(crossfadeMs, durationMs - startAt)
        val ticks = mutableListOf<Tick>()
        var at = handOffMs
        while (true) {
            val remaining = (durationMs - (startAt + at)).coerceAtLeast(0)
            val sinceIncoming = at - handOffMs - incomingDelayMs
            val volumes = CrossfadeCurve.volumes(
                incomingElapsedMs = sinceIncoming.takeIf { it >= 0 },
                outgoingRemainingMs = remaining,
                lengthMs = length,
            )
            ticks += Tick(at, remaining, volumes)
            if (volumes.done) return ticks
            at += 20
        }
    }

    private fun assertNoCut(ticks: List<Tick>) {
        // A faixa que sai nunca acaba alta: quando ela acaba (ou o crossfade termina, o que vier
        // antes), o volume dela já é zero.
        ticks.filter { it.outgoingRemainingMs == 0L }.forEach { assertEquals(0f, it.volumes.outgoing, 1e-6f) }
        assertEquals(0f, ticks.last().volumes.outgoing, 1e-6f)
        // E desce sem degrau: de um passo de 20 ms para o próximo, nunca mais de 2%.
        for (i in 1 until ticks.size) {
            val drop = ticks[i - 1].volumes.outgoing - ticks[i].volumes.outgoing
            val rise = ticks[i].volumes.incoming - ticks[i - 1].volumes.incoming
            assertTrue("a que sai caiu $drop em ${ticks[i].atMs} ms", drop in -1e-6f..0.02f)
            assertTrue("a que entra subiu $rise em ${ticks[i].atMs} ms", rise in -1e-6f..0.02f)
        }
        assertEquals(1f, ticks.last().volumes.incoming, 1e-6f)
    }

    @Test
    fun threeSecondCrossfadeOverlapsAndEndsWithoutACut() {
        // O caso do Eduardo: 3 s, com o começo da próxima levando um pouco para sair.
        val ticks = simulate(durationMs = 180_000, crossfadeMs = 3_000, handOffMs = 20, incomingDelayMs = 250)
        assertNoCut(ticks)
        // As duas tocam juntas, audíveis (acima de -26 dB), por metade do crossfade, como no Windows.
        val together = ticks.count { it.volumes.incoming > 0.05f && it.volumes.outgoing > 0.05f } * 20
        assertTrue("juntas por só $together ms", together >= 1_400)
        // Com a folga, a faixa que sai termina de descer antes de acabar.
        val silentAt = ticks.first { it.volumes.outgoing < 1e-6f }
        assertTrue(silentAt.outgoingRemainingMs > 0)
    }

    @Test
    fun aSlowNextTrackStillDoesNotCutTheOneThatEnds() {
        // Um link do KeyTube que demora 2 s para sair: a que sai desce sozinha até o fim dela.
        val ticks = simulate(durationMs = 180_000, crossfadeMs = 3_000, handOffMs = 400, incomingDelayMs = 2_000)
        assertNoCut(ticks)
        // Enquanto a próxima não sai, a que sai segue inteira até precisar descer.
        assertEquals(1f, ticks.first().volumes.outgoing, 1e-6f)
        assertEquals(0f, ticks.first().volumes.incoming, 1e-6f)
    }

    @Test
    fun theOldTimingEndedTheTrackStillLoud() {
        // Uma das causas do corte antigo: sem folga, as duas começavam a 3 s do fim e o
        // relógio do crossfade só andava quando a próxima saía. Com 300 ms de troca e 250 ms
        // para a próxima sair, a faixa que sai acabava (na curva linear de antes) a mais de
        // um quarto do volume, de uma vez.
        val endsAfterMs = 3_000L - 300 - 250
        val oldOutgoingAtEnd = cos(PI / 2 * CrossfadeCurve.progress(endsAfterMs, 3_000))
        assertTrue(oldOutgoingAtEnd > 0.25)
        // Agora, nas mesmas condições, ela chega a zero antes de acabar.
        assertNoCut(simulate(durationMs = 180_000, crossfadeMs = 3_000, handOffMs = 300, incomingDelayMs = 250))
    }

    @Test
    fun outgoingFollowsTheClockWhileTheTrackHasTimeLeft() {
        // Troca manual no meio da faixa: sobra muito, e a que sai desce pelo relógio.
        val half = CrossfadeCurve.volumes(incomingElapsedMs = 1_500, outgoingRemainingMs = 60_000, lengthMs = 3_000)
        assertEquals(CrossfadeCurve.incoming(0.5), half.incoming, 1e-6f)
        assertEquals(CrossfadeCurve.outgoing(0.5), half.outgoing, 1e-6f)
        // Sem saber quanto falta, também.
        val unknown = CrossfadeCurve.volumes(incomingElapsedMs = 1_500, outgoingRemainingMs = null, lengthMs = 3_000)
        assertEquals(half, unknown)
        // Ainda carregando: a que entra em silêncio, a que sai inteira, e não terminou.
        val loading = CrossfadeCurve.volumes(incomingElapsedMs = null, outgoingRemainingMs = 60_000, lengthMs = 3_000)
        assertEquals(CrossfadeCurve.Volumes(0f, 1f, done = false), loading)
    }
}
