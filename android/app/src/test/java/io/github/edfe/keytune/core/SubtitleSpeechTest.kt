package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class SubtitleSpeechTest {
    @Test
    fun sameLineIsSpokenOnceWhileShown() {
        val speech = SubtitleSpeech()
        assertEquals("Olá", speech.take("Olá"))
        assertEquals("", speech.take("Olá"))
    }

    @Test
    fun gapEndsTheLine() {
        val speech = SubtitleSpeech()
        speech.take("Olá")
        assertEquals("", speech.take(""))
        assertEquals("Olá", speech.take("Olá"))
    }

    @Test
    fun seekForcesTheLine() {
        val speech = SubtitleSpeech()
        speech.take("Olá")
        speech.noteSeek()
        assertEquals("Olá", speech.take("Olá"))
        assertEquals("", speech.take("Olá"))
    }

    @Test
    fun resetForgets() {
        val speech = SubtitleSpeech()
        speech.take("Olá")
        speech.reset()
        assertEquals("Olá", speech.take("Olá"))
    }

    @Test
    fun cleansStyleMarks() {
        assertEquals("Oi\nTudo bem", SubtitleSpeech.clean("{\\an8}<i>Oi</i>\\N  Tudo   bem "))
        assertEquals("", SubtitleSpeech.clean("  \n "))
    }
}
