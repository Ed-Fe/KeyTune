package io.github.edfe.keytune.core

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SpeechCueTest {
    @Test
    fun playsWhenTheSoundIsReadyBeforeTheMusicIsDown() {
        val cue = SpeechCue()
        assertFalse(cue.soundReady())
        assertTrue(cue.musicLowered())
    }

    @Test
    fun playsWhenTheMusicIsDownBeforeTheSoundIsReady() {
        val cue = SpeechCue()
        assertFalse(cue.musicLowered())
        assertTrue(cue.soundReady())
    }

    @Test
    fun playsOnlyOnce() {
        val cue = SpeechCue()
        cue.soundReady()
        assertTrue(cue.musicLowered())
        assertFalse(cue.musicLowered())
        assertFalse(cue.soundReady())
    }

    @Test
    fun resetForgetsTheLastSpeech() {
        val cue = SpeechCue()
        cue.soundReady()
        cue.reset()
        assertFalse(cue.musicLowered())
        assertTrue(cue.soundReady())
    }
}
