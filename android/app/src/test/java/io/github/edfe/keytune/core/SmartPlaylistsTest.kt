package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.SmartPlaylists.Candidate
import io.github.edfe.keytune.core.SmartPlaylists.Rule
import io.github.edfe.keytune.core.SmartPlaylists.Sort
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SmartPlaylistsTest {
    private val day = 86_400_000L
    private val now = 1_000 * day

    private val songs = listOf(
        Candidate("a", "Alpha", "Rock/80s", isRemote = false, favorite = true, rating = 5, playCount = 10, lastPlayedAt = now - 40 * day),
        Candidate("b", "beta", "Rock", isRemote = false, rating = 3, playCount = 2, lastPlayedAt = now - 2 * day),
        Candidate("c", "Gamma", "Jazz", isRemote = false),
        Candidate("d", "Delta", null, isRemote = true, favorite = true, rating = 4, playCount = 1, lastPlayedAt = now - day),
    )

    private fun names(rule: Rule) = SmartPlaylists.query(rule, songs, now).map { it.location }

    @Test
    fun defaultsKeepLocalMediaByLastPlay() {
        assertEquals(listOf("b", "a", "c"), names(Rule("Tudo")))
    }

    @Test
    fun favoritesAndRating() {
        assertEquals(listOf("a"), names(Rule("Fav", favoritesOnly = true)))
        assertEquals(listOf("d", "a"), names(Rule("4+", minimumRating = 4, excludeRemote = false)))
    }

    @Test
    fun notPlayedForDaysWithAndWithoutNeverPlayed() {
        assertEquals(listOf("a", "c"), names(Rule("Esquecidas", notPlayedForDays = 30)))
        assertEquals(listOf("a"), names(Rule("Esquecidas", notPlayedForDays = 30, includeNeverPlayed = false)))
        assertEquals(listOf("b", "a"), names(Rule("Tocadas", includeNeverPlayed = false)))
    }

    @Test
    fun folderMatchesItselfAndBelowOnly() {
        assertEquals(listOf("b", "a"), names(Rule("Rock", folder = "rock/")))
        assertEquals(listOf("a"), names(Rule("80s", folder = "Rock\\80s")))
        assertFalse(SmartPlaylists.inFolder(songs[0], "Roc"))
        assertTrue(SmartPlaylists.inFolder(songs[2], ""))
        assertFalse(SmartPlaylists.inFolder(songs[3], "Rock"))
    }

    @Test
    fun sortsAndLimit() {
        assertEquals(listOf("a", "b"), names(Rule("Mais", sort = Sort.MOST_PLAYED, limit = 2)))
        assertEquals(listOf("a", "b", "c"), names(Rule("Nome", sort = Sort.TITLE)))
        assertEquals(listOf("c", "a", "b"), names(Rule("Antigas", sort = Sort.LEAST_RECENTLY_PLAYED)))
        assertEquals(listOf("a", "b", "c"), names(Rule("Notas", sort = Sort.HIGHEST_RATED)))
        assertEquals(3, names(Rule("Sorte", sort = Sort.RANDOM)).size)
    }

    @Test
    fun normalizesValues() {
        val rule = Rule(" X ", minimumRating = 9, limit = 0, notPlayedForDays = -1, folder = " /a//b/ ").normalized()
        assertEquals("X", rule.name)
        assertEquals(5, rule.minimumRating)
        assertEquals(1, rule.limit)
        assertEquals(0, rule.notPlayedForDays)
        assertEquals("a/b", rule.folder)
        assertEquals(Sort.RECENTLY_PLAYED, Sort.fromKey("nope"))
        assertEquals(Sort.TITLE, Sort.fromKey("title"))
    }
}
