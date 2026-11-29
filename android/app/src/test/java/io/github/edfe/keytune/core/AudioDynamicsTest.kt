package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AudioDynamicsTest {
    private val tags = AudioDynamics.replayGainTags(
        listOf(
            "replaygain_track_gain" to "-6.21 dB",
            "REPLAYGAIN_TRACK_PEAK" to "0.988",
            "REPLAYGAIN_ALBUM_GAIN" to "-7,5 dB",
            "COMMENT" to "nada",
        ),
    )

    @Test
    fun readsTheTags() {
        assertEquals(-6.21, tags.trackGainDb!!, 1e-9)
        assertEquals(0.988, tags.trackPeak!!, 1e-9)
        assertEquals(-7.5, tags.albumGainDb!!, 1e-9)
        assertNull(tags.albumPeak)
    }

    @Test
    fun modesPickTheRightGain() {
        assertNull(AudioDynamics.replayGainDb(tags, AudioDynamics.REPLAYGAIN_OFF))
        assertEquals(-6.21, AudioDynamics.replayGainDb(tags, AudioDynamics.REPLAYGAIN_TRACK)!!, 1e-9)
        assertEquals(-7.5, AudioDynamics.replayGainDb(tags, AudioDynamics.REPLAYGAIN_ALBUM)!!, 1e-9)
    }

    @Test
    fun albumWithoutAlbumGainUsesTheTrack() {
        val trackOnly = AudioDynamics.ReplayGainTags(trackGainDb = -3.0)
        assertEquals(-3.0, AudioDynamics.replayGainDb(trackOnly, "album")!!, 1e-9)
    }

    @Test
    fun albumGainAloneIsIgnoredLikeMpv() {
        val albumOnly = AudioDynamics.ReplayGainTags(albumGainDb = -3.0)
        assertNull(AudioDynamics.replayGainDb(albumOnly, "album"))
    }

    @Test
    fun peakKeepsAPositiveGainFromClipping() {
        val loudPeak = AudioDynamics.ReplayGainTags(trackGainDb = 6.0, trackPeak = 0.8)
        val gain = AudioDynamics.replayGainDb(loudPeak, "track")!!
        assertEquals(1.94, gain, 0.01)
        assertTrue(gain < 6.0)
    }

    @Test
    fun opusR128UsesTheMpvReference() {
        val opus = AudioDynamics.replayGainTags(listOf("R128_TRACK_GAIN" to "-512"))
        assertEquals(3.0, opus.trackGainDb!!, 1e-9)
    }
}
