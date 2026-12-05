package io.github.edfe.keytune.keytube

import org.junit.Assert.assertEquals
import org.junit.Test

class DownloadVideoChoiceTest {
    private val low = DownloadVideoChoice.Candidate("low", 360, false, "mp4", 30, 500)
    private val muxed = DownloadVideoChoice.Candidate("muxed", 720, false, "mp4", 30, 1500)
    private val adaptive720 = DownloadVideoChoice.Candidate("adaptive720", 720, true, "webm", 60, 2300)
    private val adaptive1080 = DownloadVideoChoice.Candidate("adaptive1080", 1080, true, "mp4", 30, 3000)
    private val candidates = listOf(low, muxed, adaptive720, adaptive1080)

    @Test fun prefersMuxedAtSameHeightAndAdaptiveForHigherQuality() {
        assertEquals(muxed, DownloadVideoChoice.select(candidates, 720))
        assertEquals(adaptive1080, DownloadVideoChoice.select(candidates, 0))
    }

    @Test fun fallsBackBelowCapFirstOrToBestIfAllAreAbove() {
        assertEquals(muxed, DownloadVideoChoice.select(candidates, 900))
        assertEquals(adaptive1080, DownloadVideoChoice.select(candidates, 144))
    }
}
