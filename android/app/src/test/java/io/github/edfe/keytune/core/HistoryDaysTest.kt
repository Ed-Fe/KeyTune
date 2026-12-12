package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId

class HistoryDaysTest {
    private val zone: ZoneId = ZoneId.of("America/Sao_Paulo")

    private fun at(year: Int, month: Int, day: Int, hour: Int, minute: Int = 0): Long =
        LocalDateTime.of(year, month, day, hour, minute).atZone(zone).toInstant().toEpochMilli()

    @Test
    fun labelsTodayYesterdayWeekdayAndDate() {
        // Sábado, 12 de dezembro de 2026.
        val today = LocalDate.of(2026, 12, 12)
        assertEquals(HistoryDays.Label.Today, HistoryDays.label(today, today))
        assertEquals(HistoryDays.Label.Yesterday, HistoryDays.label(today.minusDays(1), today))
        assertEquals(HistoryDays.Label.Weekday(DayOfWeek.THURSDAY), HistoryDays.label(today.minusDays(2), today))
        assertEquals(HistoryDays.Label.Weekday(DayOfWeek.SUNDAY), HistoryDays.label(today.minusDays(6), today))
        assertEquals(HistoryDays.Label.Date(today.minusDays(7), showYear = false), HistoryDays.label(today.minusDays(7), today))
        val lastYear = LocalDate.of(2025, 12, 31)
        assertEquals(HistoryDays.Label.Date(lastYear, showYear = true), HistoryDays.label(lastYear, today))
        // O relógio do aparelho voltou: uma data no futuro fica em Hoje.
        assertEquals(HistoryDays.Label.Today, HistoryDays.label(today.plusDays(1), today))
    }

    @Test
    fun yesterdayAcrossTheYear() {
        val today = LocalDate.of(2027, 1, 1)
        assertEquals(HistoryDays.Label.Yesterday, HistoryDays.label(LocalDate.of(2026, 12, 31), today))
        assertEquals(
            HistoryDays.Label.Date(LocalDate.of(2026, 12, 20), showYear = true),
            HistoryDays.label(LocalDate.of(2026, 12, 20), today),
        )
    }

    @Test
    fun groupsByLocalDayInTheZone() {
        val now = LocalDateTime.of(2026, 12, 12, 9, 0).atZone(zone).toInstant()
        val plays = listOf(
            "manhã" to at(2026, 12, 12, 8, 30),
            "madrugada" to at(2026, 12, 12, 0, 5),
            "noite de ontem" to at(2026, 12, 11, 23, 55),
            "quinta" to at(2026, 12, 10, 15),
            "mês passado" to at(2026, 11, 3, 10),
        )
        val groups = HistoryDays.group(plays, { it.second }, now, zone)
        assertEquals(
            listOf(
                HistoryDays.Label.Today,
                HistoryDays.Label.Yesterday,
                HistoryDays.Label.Weekday(DayOfWeek.THURSDAY),
                HistoryDays.Label.Date(LocalDate.of(2026, 11, 3), showYear = false),
            ),
            groups.map { it.label },
        )
        assertEquals(listOf(listOf("manhã", "madrugada"), listOf("noite de ontem"), listOf("quinta"), listOf("mês passado")),
            groups.map { group -> group.items.map { it.first } })
        // 23h55 de ontem em São Paulo já é hoje em UTC: o dia é o do fuso de quem ouve.
        val utcGroups = HistoryDays.group(plays, { it.second }, now, ZoneId.of("UTC"))
        assertEquals(listOf("manhã", "madrugada", "noite de ontem"), utcGroups.first().items.map { it.first })
    }

    @Test
    fun eachDayAppearsOnceEvenWithARowOutOfOrder() {
        val now = LocalDateTime.of(2026, 12, 12, 20, 0).atZone(zone).toInstant()
        val plays = listOf(at(2026, 12, 12, 10), at(2026, 12, 11, 10), at(2026, 12, 12, 9))
        val groups = HistoryDays.group(plays, { it }, now, zone)
        assertEquals(2, groups.size)
        assertEquals(2, groups.first().items.size)
        assertEquals(LocalDate.of(2026, 12, 12), groups.first().date)
    }

    @Test
    fun emptyListHasNoDays() {
        assertEquals(emptyList<HistoryDays.Group<Long>>(), HistoryDays.group(emptyList<Long>(), { it }, java.time.Instant.EPOCH, zone))
    }
}
