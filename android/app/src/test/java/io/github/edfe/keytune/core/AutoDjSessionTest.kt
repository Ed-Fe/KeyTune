package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AutoDjSessionTest {
    private val tracks = listOf("a", "b", "c", "d", "e", "f", "g", "h")

    @Test
    fun startsAtTheChosenTrackAndWrapsTheRest() {
        val pool = AutoDjSessionPool(tracks, 3)
        assertEquals("d", pool.seed)
        assertEquals(listOf("e", "f", "g", "h", "a", "b", "c"), pool.remaining())
    }

    @Test
    fun anInvalidStartFallsBackToTheFirstTrack() {
        val pool = AutoDjSessionPool(tracks, 42)
        assertEquals("a", pool.seed)
        assertEquals(7, pool.remainingCount)
    }

    @Test
    fun keepsFivePreparedAhead() {
        val pool = AutoDjSessionPool(tracks, 0)
        assertEquals(listOf("b", "c", "d", "e", "f"), pool.topUp(0))
        assertEquals(emptyList<String>(), pool.topUp(5))
        assertEquals(listOf("g"), pool.topUp(4))
        assertEquals(listOf("h"), pool.topUp(2))
        assertEquals(emptyList<String>(), pool.topUp(0))
    }

    @Test
    fun pausedPreparationAddsNothing() {
        val pool = AutoDjSessionPool(tracks, 0)
        pool.paused = true
        assertEquals(emptyList<String>(), pool.topUp(0))
        pool.paused = false
        assertEquals(5, pool.topUp(0).size)
    }

    @Test
    fun replacingTheNextSendsItToTheEnd() {
        val pool = AutoDjSessionPool(tracks, 0)
        pool.topUp(0)
        assertTrue(pool.replaceNext("b"))
        assertEquals(listOf("g", "h", "b"), pool.remaining())
        assertEquals(listOf("g"), pool.topUp(4))
    }

    @Test
    fun replacingNeedsAnotherTrack() {
        val pool = AutoDjSessionPool(listOf("a", "b"), 0)
        pool.topUp(0)
        assertFalse(pool.replaceNext("b"))
        assertEquals(emptyList<String>(), pool.remaining())
    }

    @Test
    fun recalculatingReturnsPreparedTracksWithoutRepeats() {
        val pool = AutoDjSessionPool(tracks, 0)
        pool.topUp(0)
        assertTrue(pool.recalculate(listOf("b", "c", "g")))
        assertEquals(listOf("g", "h", "b", "c"), pool.remaining())
        assertEquals(listOf("g", "h", "b", "c"), pool.topUp(0))
        assertFalse(pool.recalculate(emptyList()))
    }

    @Test
    fun marksFollowTheCurrentTrack() {
        assertEquals(AutoDjSessionMark.PLAYED, AutoDjSessionView.mark(0, 2))
        assertEquals(AutoDjSessionMark.PLAYING, AutoDjSessionView.mark(2, 2))
        assertEquals(AutoDjSessionMark.NEXT, AutoDjSessionView.mark(3, 2))
        assertEquals(AutoDjSessionMark.PREPARED, AutoDjSessionView.mark(4, 2))
    }

    @Test
    fun plannerReasonsMapToTheWindowsWording() {
        val planner = AutoDjPlanner()
        val weak = AutoDjAnalysis(bpm = 120.0, beatsMs = listOf(0L), confidence = 0.05, energy = 0.5, entryMs = 0, exitMs = 0)
        val plan = planner.plan(weak, weak)
        assertTrue(plan.fallbackCrossfade)
        assertEquals(AutoDjFallbackReason.LOW_CONFIDENCE, AutoDjSessionView.fallbackReason(plan.reason))
        assertEquals(AutoDjFallbackReason.TEMPO, AutoDjSessionView.fallbackReason("ajuste de tempo excederia o limite"))
        assertEquals(AutoDjFallbackReason.INCOMPATIBLE, AutoDjSessionView.fallbackReason("outra coisa"))
    }

    @Test
    fun tempoIsInPercentagePoints() {
        assertEquals(2.0, AutoDjSessionView.tempoPercent(1.02), 1e-9)
        assertEquals(-1.5, AutoDjSessionView.tempoPercent(0.985), 1e-9)
        assertEquals(0.0, AutoDjSessionView.tempoPercent(1.0), 1e-9)
    }
}
