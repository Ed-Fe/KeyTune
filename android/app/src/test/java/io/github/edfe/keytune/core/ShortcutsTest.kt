package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.Shortcuts.Action
import io.github.edfe.keytune.core.Shortcuts.Chord
import io.github.edfe.keytune.core.Shortcuts.Key
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ShortcutsTest {
    @Test
    fun noChordIsUsedTwice() {
        val chords = Shortcuts.ALL.map { it.chord }
        assertEquals(chords.size, chords.toSet().size)
        val actions = Shortcuts.ALL.map { it.action }
        assertEquals(actions.size, actions.toSet().size)
    }

    @Test
    fun everyActionHasAKey() {
        assertEquals(Action.entries.toSet(), Shortcuts.ALL.map { it.action }.toSet())
    }

    @Test
    fun plainKeysOnlyOnThePlayer() {
        assertEquals(Action.PLAY_PAUSE, Shortcuts.find(Chord(Key.SPACE), onPlayer = true))
        assertNull(Shortcuts.find(Chord(Key.SPACE), onPlayer = false))
        assertNull(Shortcuts.find(Chord(Key.T), onPlayer = false))
        assertEquals(Action.HELP, Shortcuts.find(Chord(Key.F1), onPlayer = false))
        assertEquals(Action.FIND, Shortcuts.find(Chord(Key.F, ctrl = true), onPlayer = false))
        assertEquals(Action.FIND_NEXT, Shortcuts.find(Chord(Key.F3), onPlayer = false))
        assertEquals(Action.FIND_PREVIOUS, Shortcuts.find(Chord(Key.F3, shift = true), onPlayer = false))
        assertEquals(Action.BOOKMARK_ADD, Shortcuts.find(Chord(Key.M, ctrl = true), onPlayer = false))
        assertEquals(Action.BOOKMARK_LIST, Shortcuts.find(Chord(Key.M, ctrl = true, alt = true), onPlayer = false))
        assertEquals(Action.PITCH_UP, Shortcuts.find(Chord(Key.RIGHT_BRACKET, shift = true), onPlayer = true))
        assertNull(Shortcuts.find(Chord(Key.M, ctrl = true, shift = true), onPlayer = true))
    }

    @Test
    fun speedStepsLikeWindows() {
        assertEquals(1.25f, Shortcuts.stepSpeed(1f, up = true))
        assertEquals(0.75f, Shortcuts.stepSpeed(1f, up = false))
        assertEquals(1.25f, Shortcuts.stepSpeed(1.1f, up = true))
        assertEquals(3f, Shortcuts.stepSpeed(3f, up = true))
        assertEquals(0.25f, Shortcuts.stepSpeed(0.25f, up = false))
    }

    @Test
    fun pitchInSemitones() {
        assertEquals(12, Shortcuts.stepPitch(12, up = true))
        assertEquals(-1, Shortcuts.stepPitch(0, up = false))
        assertEquals(2f, Shortcuts.pitchScale(12), 0.0001f)
        assertEquals(1f, Shortcuts.pitchScale(0), 0.0001f)
        for (semitones in -12..12) assertEquals(semitones, Shortcuts.semitones(Shortcuts.pitchScale(semitones)))
    }
}
