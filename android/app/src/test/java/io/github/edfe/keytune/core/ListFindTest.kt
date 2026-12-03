package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ListFindTest {
    private val names = listOf("Ação", "Canção do mar", "Pássaro", "CANCAO nova", "Fim")

    private fun find(start: Int?, forward: Boolean, includeStart: Boolean, query: String): Int? =
        ListFind.next(names.size, start, forward, includeStart) { ListFind.matches(listOf(names[it]), query) }

    @Test
    fun ignoresAccentsAndCase() {
        assertEquals("cancao do mar", ListFind.fold("  Canção do MAR "))
        assertTrue(ListFind.matches(listOf("Canção do mar"), "CANCAO"))
        assertTrue(ListFind.matches(listOf("Pássaro"), "assa"))
        assertTrue(ListFind.matches(listOf("Título", "Tocando. MP3"), "mp3"))
        assertFalse(ListFind.matches(listOf("Fim"), "mar"))
        assertFalse(ListFind.matches(listOf("Fim"), "   "))
    }

    @Test
    fun firstSearchCountsTheStartRow() {
        assertEquals(1, find(start = 1, forward = true, includeStart = true, query = "cancao"))
        assertEquals(1, find(start = null, forward = true, includeStart = false, query = "cancao"))
        assertEquals(3, find(start = null, forward = false, includeStart = false, query = "cancao"))
    }

    @Test
    fun nextAndPreviousWrapAround() {
        assertEquals(3, find(start = 1, forward = true, includeStart = false, query = "cancao"))
        assertEquals(1, find(start = 3, forward = true, includeStart = false, query = "cancao"))
        assertEquals(1, find(start = 3, forward = false, includeStart = false, query = "cancao"))
        assertEquals(3, find(start = 1, forward = false, includeStart = false, query = "cancao"))
    }

    @Test
    fun onlyTheStartRowMatchesSoItComesBack() {
        assertEquals(4, find(start = 4, forward = true, includeStart = false, query = "fim"))
    }

    @Test
    fun nothingFound() {
        assertNull(find(start = 0, forward = true, includeStart = true, query = "jazz"))
        assertNull(ListFind.next(0, null, true, true) { true })
    }
}
