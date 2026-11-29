package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BookmarksTest {
    private val marks = listOf(
        Bookmark("c", 60_000),
        Bookmark("a", 10_000),
        Bookmark("b", 30_000),
    )

    @Test
    fun sortsAndNumbersByPosition() {
        assertEquals(listOf("a", "b", "c"), Bookmarks.sorted(marks).map { it.id })
        assertEquals(2, Bookmarks.number(marks, marks[2]))
    }

    @Test
    fun nextSkipsTheOneRightAhead() {
        assertEquals("b", Bookmarks.next(marks, 10_000)?.id)
        assertEquals("b", Bookmarks.next(marks, 29_400)?.id)
        assertEquals("c", Bookmarks.next(marks, 29_600)?.id)
        assertNull(Bookmarks.next(marks, 60_000))
    }

    @Test
    fun previousSkipsTheOneJustPlayed() {
        assertEquals("a", Bookmarks.previous(marks, 31_000)?.id)
        assertEquals("b", Bookmarks.previous(marks, 32_000)?.id)
        assertNull(Bookmarks.previous(marks, 11_000))
    }

    @Test
    fun nearAndCleanName() {
        assertEquals("b", Bookmarks.near(marks, 30_900)?.id)
        assertNull(Bookmarks.near(marks, 31_000))
        assertEquals("Refrão final", Bookmarks.cleanName("  Refrão \n  final "))
    }
}
