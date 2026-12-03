package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RepeatModesTest {
    @Test
    fun theKeyGoesThroughTheWindowsOrder() {
        assertEquals(RepeatModes.ONE, RepeatModes.next(RepeatModes.OFF))
        assertEquals(RepeatModes.ALL, RepeatModes.next(RepeatModes.ONE))
        assertEquals(RepeatModes.STOP, RepeatModes.next(RepeatModes.ALL))
        assertEquals(RepeatModes.OFF, RepeatModes.next(RepeatModes.STOP))
        assertEquals(RepeatModes.ONE, RepeatModes.next(42))
    }

    @Test
    fun stopWinsOverThePlayerMode() {
        assertEquals(RepeatModes.STOP, RepeatModes.of(RepeatModes.OFF, stop = true))
        assertEquals(RepeatModes.ALL, RepeatModes.of(RepeatModes.ALL, stop = false))
        assertEquals(RepeatModes.OFF, RepeatModes.of(7, stop = false))
        assertEquals(RepeatModes.ONE, RepeatModes.of(RepeatModes.ONE, stop = false))
        // O que vem guardado já como STOP continua STOP.
        assertEquals(RepeatModes.STOP, RepeatModes.of(RepeatModes.STOP, stop = false))
    }

    @Test
    fun theStopModeLeavesThePlayerWithoutRepeat() {
        assertEquals(RepeatModes.OFF, RepeatModes.playerMode(RepeatModes.STOP))
        assertEquals(RepeatModes.ALL, RepeatModes.playerMode(RepeatModes.ALL))
        assertEquals(RepeatModes.OFF, RepeatModes.playerMode(9))
    }

    @Test
    fun stopsAtTheEndLikeWindows() {
        assertTrue(RepeatModes.stopsAtEnd(RepeatModes.OFF, stop = true, autoplayNext = true, autoDjSession = false))
        assertFalse(RepeatModes.stopsAtEnd(RepeatModes.ALL, stop = false, autoplayNext = true, autoDjSession = false))
        // Sem reprodução automática, para; repetir a faixa atual ainda repete.
        assertTrue(RepeatModes.stopsAtEnd(RepeatModes.ALL, stop = false, autoplayNext = false, autoDjSession = false))
        assertFalse(RepeatModes.stopsAtEnd(RepeatModes.ONE, stop = false, autoplayNext = false, autoDjSession = false))
        // A sessão AutoDJ segue sozinha.
        assertFalse(RepeatModes.stopsAtEnd(RepeatModes.OFF, stop = true, autoplayNext = false, autoDjSession = true))
    }
}
