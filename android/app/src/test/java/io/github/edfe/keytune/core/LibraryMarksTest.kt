package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset

class LibraryMarksTest {
    private val zone: ZoneId = ZoneOffset.UTC

    private fun at(year: Int, month: Int, day: Int, hour: Int = 12): Long =
        LocalDateTime.of(year, month, day, hour, 0).toInstant(ZoneOffset.UTC).toEpochMilli()

    @Test
    fun favoriteTogglesAndKeepsTheName() {
        val marks = LibraryMarks()
        assertEquals(true, marks.toggleFavorite("a", "Música A"))
        assertTrue(marks.isFavorite("a"))
        assertEquals(false, marks.toggleFavorite("a"))
        assertEquals("Música A", marks.record("a")?.label)
        assertNull(marks.toggleFavorite(""))
    }

    @Test
    fun ratingIsClampedToFiveStars() {
        val marks = LibraryMarks()
        marks.setRating("a", 9)
        marks.setRating("b", -1)
        assertEquals(5, marks.rating("a"))
        assertEquals(0, marks.rating("b"))
        marks.setRating("c", 3)
        assertEquals(listOf("a", "c"), marks.rated().map { it.location })
    }

    @Test
    fun favoritesComeBestRatedFirst() {
        val marks = LibraryMarks()
        marks.setFavorite("b", true, "Beta")
        marks.setFavorite("a", true, "Alfa")
        marks.setRating("b", 4)
        assertEquals(listOf("b", "a"), marks.favorites().map { it.location })
    }

    @Test
    fun historyThresholdIsTwentySecondsOrAQuarter() {
        assertEquals(20_000L, LibraryMarks.historyThresholdMs(0))
        assertEquals(15_000L, LibraryMarks.historyThresholdMs(60_000))
        assertEquals(20_000L, LibraryMarks.historyThresholdMs(600_000))
    }

    @Test
    fun recordPlayCountsAndTrims() {
        val marks = LibraryMarks()
        marks.recordPlay("a", "A", playedAt = 1, limit = 2)
        marks.recordPlay("b", "B", playedAt = 2, limit = 2)
        marks.recordPlay("a", playedAt = 3, limit = 2)
        assertEquals(listOf("a", "b"), marks.recent().map { it.location })
        assertEquals(2, marks.record("a")?.playCount)
        assertEquals(3L, marks.record("a")?.lastPlayedAt)
        assertEquals("A", marks.recent().first().label)
    }

    @Test
    fun groupedAndMostPlayed() {
        val marks = LibraryMarks()
        marks.recordPlay("a", "Alfa", playedAt = 1)
        marks.recordPlay("a", "Alfa", playedAt = 2)
        marks.recordPlay("b", "Beta", playedAt = 3)
        assertEquals(listOf("b", "a"), marks.grouped().map { it.location })
        val most = marks.grouped(mostPlayedFirst = true)
        assertEquals(listOf("a", "b"), most.map { it.location })
        assertEquals(2, most.first().playCount)
        assertEquals(listOf("a"), marks.grouped("alf").map { it.location })
    }

    @Test
    fun recentShowsEachMediaOnceAndPlayingAgainMovesItToTheTop() {
        val marks = LibraryMarks()
        marks.recordPlay("a", "Alfa", playedAt = 1, kind = MediaKind.LOCAL)
        marks.recordPlay("b", "Beta", playedAt = 2, kind = MediaKind.RADIO)
        marks.recordPlay("c", "Gama", playedAt = 3, kind = MediaKind.PODCAST)
        assertEquals(listOf("c", "b", "a"), marks.grouped().map { it.location })
        marks.recordPlay("a", "Alfa", playedAt = 4, kind = MediaKind.LOCAL)
        val recent = marks.grouped()
        assertEquals(listOf("a", "c", "b"), recent.map { it.location })
        assertEquals(listOf(2, 1, 1), recent.map { it.playCount })
        assertEquals(4L, recent.first().lastPlayedAt)
        assertEquals(listOf(MediaKind.LOCAL, MediaKind.PODCAST, MediaKind.RADIO), recent.map { it.kind })
        // Todas as reproduções continuam lá, uma linha por vez que tocou.
        assertEquals(listOf("a", "c", "b", "a"), marks.recent().map { it.location })
        // Remover em Recentes tira todas as reproduções da mídia.
        assertTrue(marks.removeMedia("a"))
        assertEquals(listOf("c", "b"), marks.grouped().map { it.location })
        assertEquals(listOf("c", "b"), marks.recent().map { it.location })
    }

    @Test
    fun playKeepsTheKindAndGuessesItWhenUnknown() {
        val marks = LibraryMarks()
        val radio = marks.recordPlay("https://radio.example/stream", "Rádio", playedAt = 1, kind = MediaKind.RADIO)!!
        assertEquals(MediaKind.RADIO, radio.kind)
        assertEquals(MediaKind.RADIO, marks.record("https://radio.example/stream")?.kind)
        assertEquals(MediaKind.RADIO, marks.kind("https://radio.example/stream"))
        // Sem tipo, a reprodução seguinte da mesma mídia fica com o que foi guardado.
        assertEquals(MediaKind.RADIO, marks.recordPlay("https://radio.example/stream", playedAt = 2)?.kind)
        val video = marks.recordPlay("https://www.youtube.com/watch?v=abcdefghijk", playedAt = 3)!!
        assertEquals(MediaKind.YOUTUBE_VIDEO, video.kind)
        assertEquals(MediaKind.LOCAL, marks.kind("content://media/external/audio/media/1"))
    }

    @Test
    fun removeAndClear() {
        val marks = LibraryMarks()
        val first = marks.recordPlay("a", "A", playedAt = 1)!!
        marks.recordPlay("a", "A", playedAt = 2)
        marks.recordPlay("b", "B", playedAt = 3)
        marks.setFavorite("a", true)
        assertTrue(marks.removeEntry(first.id))
        assertEquals(2, marks.recent().size)
        assertTrue(marks.removeMedia("a"))
        assertEquals(listOf("b"), marks.recent().map { it.location })
        marks.clearHistory()
        assertTrue(marks.recent().isEmpty())
        assertEquals(0, marks.record("b")?.playCount)
        assertTrue(marks.isFavorite("a"))
        marks.clearMarks()
        assertFalse(marks.isFavorite("a"))
    }

    @Test
    fun restoredHistoryKeepsOrderAndIds() {
        val marks = LibraryMarks(
            history = listOf(
                LibraryMarks.HistoryEntry(1, "a", "A", "", 10, 0, 0),
                LibraryMarks.HistoryEntry(2, "b", "B", "", 20, 0, 0),
            ),
        )
        assertEquals(listOf("b", "a"), marks.recent().map { it.location })
        assertEquals(3L, marks.recordPlay("c", playedAt = 30)?.id)
    }

    @Test
    fun retrospectiveOfTheYear() {
        val entries = listOf(
            LibraryMarks.HistoryEntry(1, "x", "Banda - Um", "", at(2025, 12, 31), 0, 180_000),
            LibraryMarks.HistoryEntry(2, "a", "Banda - Um", "", at(2026, 3, 2), 0, 180_000),
            LibraryMarks.HistoryEntry(3, "a", "Banda - Um", "", at(2026, 3, 9), 0, 180_000),
            LibraryMarks.HistoryEntry(4, "b", "Outra", "Cantora", at(2026, 5, 3), 0, 0),
        )
        assertEquals(listOf(2026, 2025), Retrospective.years(entries, zone))
        val report = Retrospective.build(entries, 2026, zone)
        assertEquals(3, report.totalPlays)
        assertEquals(360_000L, report.durationMs)
        assertEquals(listOf("Banda - Um" to 2, "Outra" to 1), report.topTracks)
        assertEquals(listOf("Banda" to 2, "Cantora" to 1), report.topArtists)
        assertEquals(3, report.favoriteMonth)
        assertEquals(1, report.favoriteWeekday)
        assertEquals("Banda - Um", report.firstTrack)
        assertEquals(0, Retrospective.build(entries, 2024, zone).totalPlays)
    }
}
