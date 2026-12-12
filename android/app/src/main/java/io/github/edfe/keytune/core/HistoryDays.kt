package io.github.edfe.keytune.core

import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.ChronoUnit

/**
 * Os dias do histórico, que viram cabeçalhos na lista (o TalkBack pula de um dia para o
 * outro pela navegação por cabeçalhos): Hoje, Ontem, o dia da semana até seis dias atrás e,
 * antes disso, a data, com o ano só quando não é o ano atual.
 */
object HistoryDays {
    sealed interface Label {
        data object Today : Label
        data object Yesterday : Label
        data class Weekday(val day: DayOfWeek) : Label
        data class Date(val date: LocalDate, val showYear: Boolean) : Label
    }

    /** Um dia e as linhas dele, na ordem em que vieram. */
    data class Group<T>(val date: LocalDate, val label: Label, val items: List<T>)

    fun label(date: LocalDate, today: LocalDate): Label {
        val daysAgo = ChronoUnit.DAYS.between(date, today)
        return when {
            // Uma data no futuro (o relógio do aparelho voltou) fica em Hoje.
            daysAgo <= 0 -> Label.Today
            daysAgo == 1L -> Label.Yesterday
            daysAgo <= 6 -> Label.Weekday(date.dayOfWeek)
            else -> Label.Date(date, showYear = date.year != today.year)
        }
    }

    /**
     * Separa [items] (já do mais recente para o mais antigo) por dia, no fuso [zone]. Cada dia
     * aparece uma vez só, na ordem em que surgiu primeiro, mesmo com uma linha fora de ordem.
     */
    fun <T> group(items: List<T>, playedAt: (T) -> Long, now: Instant, zone: ZoneId): List<Group<T>> {
        val today = now.atZone(zone).toLocalDate()
        val byDate = LinkedHashMap<LocalDate, MutableList<T>>()
        for (item in items) {
            val date = Instant.ofEpochMilli(playedAt(item)).atZone(zone).toLocalDate()
            byDate.getOrPut(date) { mutableListOf() } += item
        }
        return byDate.map { (date, dayItems) -> Group(date, label(date, today), dayItems) }
    }
}
