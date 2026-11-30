package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.AudioFormats.Candidate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AudioFormatsTest {
    private fun c(itag: Int, mime: String, bitrate: Int, url: String? = "https://x/$itag", default: Boolean? = null, drc: Boolean = false) =
        Candidate(itag, mime, bitrate, url, default, drc)

    @Test
    fun picksHighestBitrateAudioOnly() {
        val list = listOf(c(18, "video/mp4", 500_000), c(140, "audio/mp4", 130_000), c(251, "audio/webm", 140_000), c(249, "audio/webm", 60_000))
        assertEquals(251, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun skipsFormatsWithoutUrl() {
        val list = listOf(c(251, "audio/webm", 140_000, url = null), c(140, "audio/mp4", 130_000))
        assertEquals(140, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun prefersTheOriginalTrackOverDubs() {
        val list = listOf(c(251, "audio/webm", 160_000, default = false), c(140, "audio/mp4", 130_000, default = true))
        assertEquals(140, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun prefersPlainVolumeOverDrc() {
        val list = listOf(c(251, "audio/webm", 160_000, drc = true), c(250, "audio/webm", 80_000))
        assertEquals(250, AudioFormats.pick(list)?.itag)
        assertEquals(251, AudioFormats.pick(listOf(c(251, "audio/webm", 160_000, drc = true)))?.itag)
    }

    @Test
    fun noAudioGivesNull() {
        assertNull(AudioFormats.pick(listOf(c(18, "video/mp4", 500_000))))
        assertNull(AudioFormats.pick(emptyList()))
    }
}
