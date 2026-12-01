package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class LibrarySortTest {
    private val folderB = LibrarySort.Key(isFolder = true, name = "B", modifiedMs = 50, size = 0)
    private val folderA = LibrarySort.Key(isFolder = true, name = "a", modifiedMs = 90, size = 0)
    private val track10 = LibrarySort.Key(isFolder = false, name = "Faixa 10.mp3", modifiedMs = 10, size = 300)
    private val track2 = LibrarySort.Key(isFolder = false, name = "Faixa 2.flac", modifiedMs = 30, size = 100)
    private val list = LibrarySort.Key(isFolder = false, name = "Lista.m3u8", modifiedMs = 20, size = 200)
    private val all = listOf(track10, list, folderB, track2, folderA)

    private fun names(sortBy: String, descending: Boolean = false) =
        LibrarySort.sorted(all, sortBy, descending) { it }.map { it.name }

    @Test
    fun nameKeepsFoldersFirstInNaturalOrder() {
        assertEquals(listOf("a", "B", "Faixa 2.flac", "Faixa 10.mp3", "Lista.m3u8"), names(LibrarySort.NAME))
    }

    @Test
    fun descendingReversesEachGroupButKeepsFoldersFirst() {
        assertEquals(listOf("B", "a", "Lista.m3u8", "Faixa 10.mp3", "Faixa 2.flac"), names(LibrarySort.NAME, descending = true))
    }

    @Test
    fun modifiedSortsByDate() {
        assertEquals(listOf("B", "a", "Faixa 10.mp3", "Lista.m3u8", "Faixa 2.flac"), names(LibrarySort.MODIFIED))
    }

    @Test
    fun typeSortsByExtensionThenName() {
        assertEquals(listOf("a", "B", "Faixa 2.flac", "Lista.m3u8", "Faixa 10.mp3"), names(LibrarySort.TYPE))
    }

    @Test
    fun sizeSortsFilesBySize() {
        assertEquals(listOf("a", "B", "Faixa 2.flac", "Lista.m3u8", "Faixa 10.mp3"), names(LibrarySort.SIZE))
        assertEquals(listOf("B", "a", "Faixa 10.mp3", "Lista.m3u8", "Faixa 2.flac"), names(LibrarySort.SIZE, descending = true))
    }

    @Test
    fun unknownValueFallsBackToName() {
        assertEquals(LibrarySort.NAME, LibrarySort.normalize("created"))
        assertEquals(LibrarySort.NAME, LibrarySort.normalize(null))
        assertEquals(names(LibrarySort.NAME), names("created"))
    }
}
