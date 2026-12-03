package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MirrorSyncTest {
    @Test
    fun resyncsOnlyWhenFarApartAndNotTooOften() {
        val wait = MirrorSync.RESYNC_INTERVAL_MS
        // Perto um do outro: o principal, calado, fica onde está.
        assertFalse(MirrorSync.needsResync(60_000, 60_000 + MirrorSync.DRIFT_MS, wait, 0))
        assertFalse(MirrorSync.needsResync(60_000 + MirrorSync.DRIFT_MS, 60_000, wait, 0))
        // Longe, para qualquer lado: é levado ao ponto do outro.
        assertTrue(MirrorSync.needsResync(60_000, 61_000, wait, 0))
        assertTrue(MirrorSync.needsResync(61_000, 60_000, wait, 0))
        // Mas não logo depois de outro acerto, nem sem fim numa rede lenta.
        assertFalse(MirrorSync.needsResync(60_000, 61_000, wait - 1, 0))
        assertFalse(MirrorSync.needsResync(60_000, 61_000, wait, MirrorSync.MAX_RESYNCS))
    }

    @Test
    fun theJumpAheadLearnsHowLongTheMainPlayerTakes() {
        // Ficou 400 ms atrás depois do salto: o próximo vai 400 ms à frente.
        assertEquals(400L, MirrorSync.nextLag(0, 400))
        // Ainda 100 ms atrás: mais um pouco; 150 ms à frente: um pouco menos.
        assertEquals(500L, MirrorSync.nextLag(400, 100))
        assertEquals(350L, MirrorSync.nextLag(500, -150))
        // Nunca para trás, nem longe demais.
        assertEquals(0L, MirrorSync.nextLag(100, -500))
        assertEquals(MirrorSync.MAX_LAG_MS, MirrorSync.nextLag(2_500, 4_000))
    }

    @Test
    fun onlyAShortTailKeepsPlaying() {
        assertTrue(MirrorSync.shouldDrain(400))
        assertTrue(MirrorSync.shouldDrain(MirrorSync.DRAIN_MAX_MS))
        // Muito para o fim, ou sem saber: para na hora, para não tocar por cima da seguinte.
        assertFalse(MirrorSync.shouldDrain(MirrorSync.DRAIN_MAX_MS + 1))
        assertFalse(MirrorSync.shouldDrain(null))
        assertFalse(MirrorSync.shouldDrain(0))
    }

    @Test
    fun theTailFadesToSilence() {
        assertEquals(0.8f, MirrorSync.drainLevel(0.8f, 0, 1_000), 1e-6f)
        assertEquals(0.4f, MirrorSync.drainLevel(0.8f, 500, 1_000), 1e-6f)
        assertEquals(0f, MirrorSync.drainLevel(0.8f, 1_000, 1_000), 0f)
        assertEquals(0f, MirrorSync.drainLevel(0.8f, 2_000, 1_000), 0f)
        assertEquals(0f, MirrorSync.drainLevel(0.8f, 0, 0), 0f)
    }
}
