package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SavedQueueTest {
    private fun item(location: String, live: Boolean = false) = SavedQueueItem(location = location, mediaType = 1, live = live)

    @Test
    fun emptyQueueIsNotSaved() {
        assertNull(QueueRestore.snapshot(emptyList(), 0, 0))
    }

    @Test
    fun keepsTheCurrentTrackAndPosition() {
        val saved = QueueRestore.snapshot(listOf(item("a"), item("b"), item("c")), 1, 42_000)!!
        assertEquals(3, saved.items.size)
        assertEquals(1, saved.index)
        assertEquals(42_000L, saved.positionMs)
    }

    @Test
    fun liveTracksComeBackFromTheStart() {
        val saved = QueueRestore.snapshot(listOf(item("radio", live = true)), 0, 90_000)!!
        assertEquals(0L, saved.positionMs)
    }

    @Test
    fun aLongQueueKeepsAWindowAroundTheCurrentTrack() {
        val items = (0 until 50).map { item("t$it") }
        val saved = QueueRestore.snapshot(items, 40, 5, max = 10)!!
        assertEquals(10, saved.items.size)
        assertEquals("t40", saved.items[saved.index].location)
        assertEquals(0 until 10, QueueRestore.window(50, 2, 10))
        assertEquals(40 until 50, QueueRestore.window(50, 49, 10))
        assertEquals(0 until 5, QueueRestore.window(5, 3, 10))
    }

    @Test
    fun restoreDropsBlankLinesAndKeepsTheCurrentTrack() {
        val saved = SavedQueue(listOf(item(""), item("a"), item(""), item("b"), item("c")), 3, 7_000)
        val restored = QueueRestore.restorePoint(saved)!!
        assertEquals(listOf("a", "b", "c"), restored.items.map { it.location })
        assertEquals(1, restored.index)
        assertEquals(7_000L, restored.positionMs)
    }

    @Test
    fun aBlankCurrentTrackFallsBackToTheOneBeforeFromTheStart() {
        val saved = SavedQueue(listOf(item("a"), item(""), item("b")), 1, 7_000)
        val restored = QueueRestore.restorePoint(saved)!!
        assertEquals(0, restored.index)
        assertEquals(0L, restored.positionMs)
        val first = QueueRestore.restorePoint(SavedQueue(listOf(item(""), item("b")), 0, 7_000))!!
        assertEquals(0, first.index)
        assertEquals("b", first.items[0].location)
    }

    @Test
    fun outOfRangeIndexAndNegativePositionAreFixed() {
        val restored = QueueRestore.restorePoint(SavedQueue(listOf(item("a"), item("b")), 9, -5))!!
        assertEquals(1, restored.index)
        assertEquals(0L, restored.positionMs)
        assertNull(QueueRestore.restorePoint(SavedQueue(listOf(item(" ")), 0, 0)))
        assertNull(QueueRestore.restorePoint(SavedQueue(emptyList(), 0, 0)))
    }
}
