package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CrossfadeCurveTest {
    @Test
    fun equalPowerCurve() {
        assertEquals(0f, CrossfadeCurve.incoming(0.0), 1e-6f)
        assertEquals(1f, CrossfadeCurve.outgoing(0.0), 1e-6f)
        assertEquals(1f, CrossfadeCurve.incoming(1.0), 1e-6f)
        assertEquals(0f, CrossfadeCurve.outgoing(1.0), 1e-6f)
        val inMid = CrossfadeCurve.incoming(0.5)
        val outMid = CrossfadeCurve.outgoing(0.5)
        // A potência somada fica igual no meio: nada de buraco no volume.
        assertEquals(1f, inMid * inMid + outMid * outMid, 1e-5f)
        assertEquals(0.5f, CrossfadeCurve.incoming(1.0, volume = 0.5f), 1e-6f)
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
}
