package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaylistResumeTest {
    private val ids = listOf("a", "b", "c", "b")

    @Test
    fun startsWhereItStopped() {
        assertEquals(3, PlaylistResume.startIndex(PlaylistResumePoint("b", 3, 1_000), ids))
        assertEquals(0, PlaylistResume.startIndex(PlaylistResumePoint("a", 0, 0), ids))
    }

    @Test
    fun findsTheTrackWhenThePlaylistMoved() {
        assertEquals(1, PlaylistResume.startIndex(PlaylistResumePoint("b", 0, 1_000), ids))
        assertEquals(2, PlaylistResume.startIndex(PlaylistResumePoint("c", 9, 1_000), ids))
    }

    @Test
    fun nothingWhenTheTrackLeft() {
        assertNull(PlaylistResume.startIndex(PlaylistResumePoint("z", 1, 1_000), ids))
    }

    @Test
    fun savesOnlyWhatChangedEnough() {
        val first = PlaylistResumePoint("a", 0, 10_000)
        assertTrue(PlaylistResume.shouldSave(null, first, force = false))
        assertFalse(PlaylistResume.shouldSave(first, first, force = true))
        assertFalse(PlaylistResume.shouldSave(first, first.copy(positionMs = 12_000), force = false))
        assertTrue(PlaylistResume.shouldSave(first, first.copy(positionMs = 12_000), force = true))
        assertTrue(PlaylistResume.shouldSave(first, first.copy(positionMs = 40_000), force = false))
        assertTrue(PlaylistResume.shouldSave(first, PlaylistResumePoint("b", 1, 0), force = false))
    }
}
