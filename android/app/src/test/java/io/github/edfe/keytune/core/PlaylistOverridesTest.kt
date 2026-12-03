package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlaylistOverridesTest {
    @Test
    fun equalizerChoiceRoundTrips() {
        val on = EqualizerChoice(true, "builtin:rock")
        val off = EqualizerChoice(false, "custom:abc")
        assertEquals(on, EqualizerChoice.decode(on.encode()))
        assertEquals(off, EqualizerChoice.decode(off.encode()))
        assertEquals("on:builtin:rock", on.encode())
    }

    @Test
    fun equalizerChoiceRejectsGarbage() {
        assertNull(EqualizerChoice.decode(null))
        assertNull(EqualizerChoice.decode(""))
        assertNull(EqualizerChoice.decode("on"))
        assertNull(EqualizerChoice.decode("on:"))
        assertNull(EqualizerChoice.decode("maybe:builtin:flat"))
    }

    @Test
    fun playlistChoiceWinsOverGlobal() {
        val global = EqualizerChoice(false, "builtin:flat")
        val own = EqualizerChoice(true, "builtin:bass")
        assertEquals(own, EqualizerChoice.effective(global, own))
        assertEquals(global, EqualizerChoice.effective(global, null))
    }

    @Test
    fun playbackModesRoundTrip() {
        val modes = PlaybackModes(shuffle = true, repeatMode = 2)
        assertEquals("1:2", modes.encode())
        assertEquals(modes, PlaybackModes.decode(modes.encode()))
        assertEquals(PlaybackModes(false, 0), PlaybackModes.decode("0:0"))
        // "Tocar apenas esta faixa" também é da playlist, como o repeat_mode "stop" do Windows.
        val stop = PlaybackModes(shuffle = false, repeatMode = RepeatModes.STOP)
        assertEquals("0:3", stop.encode())
        assertEquals(stop, PlaybackModes.decode("0:3"))
    }

    @Test
    fun playbackModesRejectGarbage() {
        assertNull(PlaybackModes.decode(null))
        assertNull(PlaybackModes.decode("1"))
        assertNull(PlaybackModes.decode("1:7"))
        assertNull(PlaybackModes.decode("1:4"))
        assertNull(PlaybackModes.decode("1:-1"))
        assertNull(PlaybackModes.decode("yes:1"))
    }

    @Test
    fun playlistModesWinOverGlobal() {
        val global = PlaybackModes(false, 0)
        val own = PlaybackModes(true, 1)
        assertEquals(own, PlaybackModes.effective(global, own))
        assertEquals(global, PlaybackModes.effective(global, null))
    }
}
