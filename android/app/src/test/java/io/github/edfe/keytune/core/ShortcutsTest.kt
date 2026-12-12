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
        assertNull(Shortcuts.find(Chord(Key.T, ctrl = true, shift = true), onPlayer = true))
    }

    @Test
    fun windowsKeysForTheCurrentMedia() {
        assertEquals(Action.YT_LIKE, Shortcuts.find(Chord(Key.L, ctrl = true), onPlayer = false))
        assertEquals(Action.YT_DISLIKE, Shortcuts.find(Chord(Key.L, ctrl = true, shift = true), onPlayer = false))
        assertEquals(Action.LYRICS, Shortcuts.find(Chord(Key.L, ctrl = true, alt = true), onPlayer = false))
        assertEquals(Action.COMMENTS, Shortcuts.find(Chord(Key.M, ctrl = true, shift = true), onPlayer = false))
        assertEquals(Action.COPY_LINK, Shortcuts.find(Chord(Key.C, ctrl = true, shift = true), onPlayer = false))
        assertEquals(Action.SAVE_EFFECT_COPY, Shortcuts.find(Chord(Key.S, ctrl = true, alt = true), onPlayer = false))
        // O S simples continua sendo o status, só no player.
        assertEquals(Action.ANNOUNCE_STATUS, Shortcuts.find(Chord(Key.S), onPlayer = true))
        assertEquals(Action.EQ_PRESET_NEXT, Shortcuts.find(Chord(Key.PERIOD, ctrl = true, alt = true), onPlayer = false))
        assertEquals(Action.EQ_PRESET_PREVIOUS, Shortcuts.find(Chord(Key.COMMA, ctrl = true, alt = true), onPlayer = false))
        // As teclas antigas continuam onde estavam.
        assertEquals(Action.STOP, Shortcuts.find(Chord(Key.PERIOD, ctrl = true), onPlayer = false))
        assertEquals(Action.PREFERENCES, Shortcuts.find(Chord(Key.COMMA, ctrl = true), onPlayer = false))
        // Alt+Seta é a navegação do TalkBack.
        assertNull(Shortcuts.find(Chord(Key.LEFT, alt = true), onPlayer = true))
        assertNull(Shortcuts.find(Chord(Key.RIGHT, alt = true), onPlayer = true))
    }

    @Test
    fun speedChoicesLikeWindows() {
        assertEquals(12, Shortcuts.SPEED_CHOICES.size)
        assertEquals(0.25f, Shortcuts.SPEED_CHOICES.first())
        assertEquals(3f, Shortcuts.SPEED_CHOICES.last())
        assertEquals(3, Shortcuts.speedChoiceIndex(1f))
        assertEquals(11, Shortcuts.speedChoiceIndex(3f))
        assertEquals(-1, Shortcuts.speedChoiceIndex(1.1f))
        assertEquals(-1, Shortcuts.speedChoiceIndex(0.9f))
    }

    @Test
    fun equalizerDialTurnsAround() {
        val ids = listOf("a", "b", "c")
        assertEquals(1, Shortcuts.dialIndex(ids, "a", enabled = true, step = 1))
        assertEquals(0, Shortcuts.dialIndex(ids, "c", enabled = true, step = 1))
        assertEquals(2, Shortcuts.dialIndex(ids, "a", enabled = true, step = -1))
        // Desligado, o primeiro giro liga no preset escolhido, sem andar.
        assertEquals(2, Shortcuts.dialIndex(ids, "c", enabled = false, step = 1))
        assertEquals(0, Shortcuts.dialIndex(ids, "sumiu", enabled = true, step = -1))
        assertEquals(-1, Shortcuts.dialIndex(emptyList(), "a", enabled = true, step = 1))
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
