package io.github.edfe.keytune.download

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DownloadMilestonesTest {
    @Test fun speaksEachQuarterOnceAndNeverTheEnd() {
        val milestones = DownloadMilestones(lastAt = 0, gapMs = 3_000)
        val spoken = (0..100).mapNotNull { milestones.next(it, 4_000L * (it + 1)) }
        assertEquals(listOf(25, 50, 75), spoken)
    }

    @Test fun waitsBetweenAnnouncementsAndSkipsToTheLatestQuarter() {
        val milestones = DownloadMilestones(lastAt = 0, gapMs = 3_000)
        assertNull(milestones.next(30, 1_000))
        assertEquals(25, milestones.next(40, 3_000))
        assertNull(milestones.next(55, 4_000))
        assertEquals(75, milestones.next(80, 6_000))
        // Outra tentativa recomeça do zero: não volta a falar o que já falou.
        assertNull(milestones.next(25, 20_000))
    }
}
