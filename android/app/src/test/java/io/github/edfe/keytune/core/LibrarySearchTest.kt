package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.LibrarySearch.Scope
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LibrarySearchTest {
    @Test fun queryMatchesAccentAndCaseInsensitivelyAcrossFilenameAndFolders() {
        val terms = LibrarySearch.terms("  verão MÚSICA  cafe\u0301 musica  ")
        assertEquals(listOf("verao", "musica", "cafe"), terms)
        assertTrue(LibrarySearch.matches("Música/Café/Verão.mp3", terms))
        assertFalse(LibrarySearch.matches("Música/Café/Chuva.mp3", terms))
    }

    @Test fun queryKeepsPunctuationLiteralAndAcceptsPartialTerms() {
        val terms = LibrarySearch.terms("cao 100% rem_")
        assertTrue(LibrarySearch.matches("Mix/Canção 100% rem_2.mp3", terms))
        assertFalse(LibrarySearch.matches("Mix/Canção 1000 remix.mp3", terms))
    }

    @Test fun favoriteAndRatedFiltersUseCurrentMarksOnExactLocations() {
        val marks = LibraryMarks()
        val first = "content://library/document/Music%2FA.mp3"
        val second = "content://library/document/Music%2FB.mp3"
        marks.setFavorite(first, true)
        marks.setRating(second, 5)
        assertEquals(setOf(first), LibrarySearch.markedLocations(Scope.FAVORITES, marks))
        assertEquals(setOf(second), LibrarySearch.markedLocations(Scope.RATED, marks))
        marks.setFavorite(first, false)
        marks.setRating(second, 0)
        assertTrue(LibrarySearch.markedLocations(Scope.FAVORITES, marks).isEmpty())
        assertTrue(LibrarySearch.markedLocations(Scope.RATED, marks).isEmpty())
    }

    @Test fun historyFilterUsesOnlyRetainedPlaysAndDeduplicatesRepeatedPlays() {
        val marks = LibraryMarks()
        val first = "content://library/document/Music%2FA.mp3"
        val second = "content://library/document/Music%2FB.mp3"
        marks.recordPlay(first, playedAt = 1, limit = 2)
        marks.recordPlay(second, playedAt = 2, limit = 2)
        marks.recordPlay(second, playedAt = 3, limit = 2)
        assertEquals(1, marks.record(first)?.playCount)
        assertEquals(setOf(second), LibrarySearch.markedLocations(Scope.HISTORY, marks))
        marks.clearHistory()
        assertTrue(LibrarySearch.markedLocations(Scope.HISTORY, marks).isEmpty())
    }
}
