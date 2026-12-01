package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class RadioStreamTitleTest {
    private val url = "https://example.com/live/stream.aac"

    @Test
    fun keepsTheSongLikeWindows() {
        assertEquals("Artista - Música", RadioStreamTitle.clean(" Artista - Música ", url, "Rádio X"))
    }

    @Test
    fun ignoresWhatIsNotASong() {
        assertEquals("", RadioStreamTitle.clean("stream.aac", url, "Rádio X"))
        assertEquals("", RadioStreamTitle.clean("rádio x", url, "Rádio X"))
        assertEquals("", RadioStreamTitle.clean(" - ", url, "Rádio X"))
        assertEquals("", RadioStreamTitle.clean(null, url, "Rádio X"))
        assertEquals("", RadioStreamTitle.clean("", url, null))
    }

    @Test
    fun stripsDashesAtTheEnds() {
        assertEquals("Artista - Música", RadioStreamTitle.clean("— Artista - Música -", url, "Rádio X"))
    }

    @Test
    fun worksWithoutAnAddressOrStation() {
        assertEquals("Música", RadioStreamTitle.clean("Música", null, null))
    }
}
