package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class LyricsMatchTest {
    private fun record(name: String, plain: String = "letra", synced: String = "", duration: Double = 0.0, instrumental: Boolean = false) =
        LyricsMatch.Record(name, "Artista", plain, synced, instrumental, duration)

    @Test
    fun prefersMatchingDurationThenSynced() {
        val far = record("longe", synced = "[00:01.00]a", duration = 300.0)
        val plainNear = record("perto", duration = 201.0)
        val syncedNear = record("perto sincronizada", synced = "[00:01.00]a", duration = 199.0)
        assertSame(syncedNear, LyricsMatch.chooseBest(listOf(far, plainNear, syncedNear), 200.0))
        assertSame(far, LyricsMatch.chooseBest(listOf(plainNear, far), null))
    }

    @Test
    fun keepsLrclibOrderWhenEqual() {
        val first = record("a")
        val second = record("b")
        assertSame(first, LyricsMatch.chooseBest(listOf(first, second), null))
    }

    @Test
    fun skipsInstrumentalAndEmptyRecords() {
        val instrumental = record("i", instrumental = true)
        val empty = record("e", plain = "")
        assertNull(LyricsMatch.chooseBest(listOf(instrumental, empty, null), 100.0))
    }

    @Test
    fun cleanTitleDropsVideoDecorations() {
        assertEquals("Yellow", LyricsMatch.cleanTitle("Yellow (Official Video)"))
        assertEquals("Evidências", LyricsMatch.cleanTitle("Evidências [Áudio Oficial]"))
        assertEquals("Song", LyricsMatch.cleanTitle("Song (Lyrics) [4K]"))
        assertEquals("Song (feat. Someone)", LyricsMatch.cleanTitle("Song (feat. Someone)"))
    }

    @Test
    fun durationLimits() {
        assertNull(LyricsMatch.validDurationSeconds(null))
        assertNull(LyricsMatch.validDurationSeconds(500))
        assertNull(LyricsMatch.validDurationSeconds(4_000_000))
        assertEquals(200.5, LyricsMatch.validDurationSeconds(200_500)!!, 0.001)
        assertEquals(201L, LyricsMatch.roundedSeconds(200.5))
        assertTrue(LyricsMatch.durationMatches(record("x", duration = 202.0), 200.0))
    }

    @Test
    fun artistAndTitleSplitsRadioTitles() {
        assertEquals("Queen" to "Bohemian Rhapsody", LyricsMatch.artistAndTitle(null, "Queen - Bohemian Rhapsody"))
        assertEquals("Queen" to "A - B", LyricsMatch.artistAndTitle("Queen", "A - B"))
        assertEquals("" to "Só título", LyricsMatch.artistAndTitle("", "Só título"))
    }
}
