package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.text.format.DateUtils
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.Retrospective
import io.github.edfe.keytune.playback.MediaItems
import java.time.LocalDate
import java.time.Month
import java.time.DayOfWeek
import java.time.ZoneId
import java.time.format.TextStyle
import java.util.Locale

/**
 * As listas da biblioteca inteligente do Windows: Continuar ouvindo (`Ctrl+Shift+R`),
 * Favoritas, Mais bem avaliadas, Mais tocadas e o Histórico de reprodução
 * (`Ctrl+Shift+H`), com as três vistas do Windows, o filtro e a Retrospectiva do ano.
 *
 * Tocar numa linha toca a lista inteira dali em diante, como abrir a playlist no Windows;
 * o menu da linha tem as ações de sempre de uma faixa.
 */
class SmartListFragment : ListScreen() {
    private val kind: String get() = arguments?.getString(ARG_KIND) ?: HISTORY
    private var historyView = HISTORY_ALL
    private var query = ""

    override val screenTitle: String get() = title(requireContext(), kind)

    private val changed: () -> Unit = { refresh() }

    /** Os ids das linhas à vista, para achar onde estava uma linha que sai. */
    private var shownIds: List<String> = emptyList()

    /** Onde pôr o foco na próxima vez que a lista for refeita: na vizinha da linha que saiu. */
    private var pendingFocus: Int? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        app.libraryMarks.addListener(changed)
        if (kind == HISTORY) {
            enableSearch(getString(R.string.history_filter_hint)) { text ->
                query = text
                refresh(focusIndex = 0)
            }
        }
        refresh()
    }

    override fun onDestroyView() {
        app.libraryMarks.removeListener(changed)
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    private val marks: LibraryMarks get() = app.libraryMarks.marks

    private data class Entry(
        val id: String,
        val location: String,
        val label: String,
        val detail: String,
        val extraActions: List<RowAction> = emptyList(),
    )

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val focus = focusIndex ?: pendingFocus
        pendingFocus = null
        val entries = when (kind) {
            CONTINUE -> continueEntries()
            FAVORITES -> marks.favorites().map { recordEntry(it) }
            RATED -> marks.rated().map { recordEntry(it) }
            MOST_PLAYED -> marks.grouped(mostPlayedFirst = true).map { summaryEntry(it) }
            else -> historyEntries()
        }
        setHeading(heading(entries.size))
        setActions(screenActions(entries))
        val items = entries.map { item(it) }
        val rows = entries.mapIndexed { index, entry ->
            Row(
                id = entry.id,
                title = entry.label,
                detail = entry.detail,
                clickLabel = getString(R.string.play_from_here),
                onClick = { main.hub.play(items, index) },
                actions = buildList {
                    addAll(TrackActions.base(this@SmartListFragment, items[index], play = { main.hub.play(items, index) }))
                    addAll(entry.extraActions)
                },
            )
        }
        shownIds = rows.map { it.id }
        showRows(rows, emptyText(), focus)
    }

    /**
     * Antes de tirar a linha [id]: o foco do TalkBack vai para a que tomar o lugar dela (ou a
     * anterior, se era a última), e não para o topo da lista.
     */
    private fun keepFocusAfterRemoving(id: String) {
        val index = shownIds.indexOf(id)
        if (index >= 0) pendingFocus = index.coerceAtMost(shownIds.size - 2).coerceAtLeast(0)
    }

    private fun item(entry: Entry): MediaItem = MediaItems.fromLocation(entry.location, entry.label.ifEmpty { null })

    private fun heading(count: Int): String = when {
        kind == HISTORY -> getString(R.string.history_view_heading, viewLabel(historyView), count)
        // Como o de uma playlist: o nome da lista e quantos itens ela tem.
        else -> getString(R.string.playlist_heading, title(requireContext(), kind), count)
    }

    private fun emptyText(): String = getString(
        when (kind) {
            CONTINUE -> R.string.smart_continue_empty
            FAVORITES -> R.string.smart_favorites_empty
            RATED -> R.string.smart_rated_empty
            else -> if (app.settings.historyEnabled) R.string.history_empty else R.string.history_disabled
        },
    )

    // --- Continuar ouvindo ----------------------------------------------------

    private fun continueEntries(): List<Entry> {
        val resume = app.resume
        return resume.keysNewestFirst().mapNotNull { location ->
            val position = resume.get(location) ?: return@mapNotNull null
            val record = marks.record(location)
            val label = record?.label?.ifEmpty { null } ?: MediaItems.label(MediaItems.fromLocation(location, null).mediaMetadata)
            val stopped = if ((record?.durationMs ?: 0L) > 0) {
                getString(R.string.smart_stopped_at_of, PositionText.format(position), PositionText.format(record!!.durationMs))
            } else {
                getString(R.string.smart_stopped_at, PositionText.format(position))
            }
            Entry(
                id = "resume_$location",
                location = location,
                label = label,
                detail = stopped,
                extraActions = listOf(
                    RowAction(getString(R.string.smart_forget_position)) {
                        keepFocusAfterRemoving("resume_$location")
                        resume.remove(location)
                        announce(getString(R.string.smart_position_forgotten))
                        refresh()
                    },
                ),
            )
        }
    }

    // --- Favoritas e avaliadas ------------------------------------------------

    private fun recordEntry(record: LibraryMarks.MediaRecord): Entry = Entry(
        id = "media_${record.location}",
        location = record.location,
        label = record.label.ifEmpty { MediaItems.label(MediaItems.fromLocation(record.location, null).mediaMetadata) },
        detail = listOfNotNull(
            record.artist.ifEmpty { null },
            getString(R.string.info_favorite).takeIf { record.favorite && kind != FAVORITES },
            LibraryMarkActions.ratingText(requireContext(), record.rating).takeIf { record.rating > 0 },
        ).joinToString(", "),
    )

    // --- Histórico -------------------------------------------------------------

    private fun historyEntries(): List<Entry> = when (historyView) {
        HISTORY_GROUPED -> marks.grouped(query).map { summaryEntry(it) }
        HISTORY_MOST_PLAYED -> marks.grouped(query, mostPlayedFirst = true).map { summaryEntry(it) }
        else -> marks.recent(query).map { entry ->
            Entry(
                id = "history_${entry.id}",
                location = entry.location,
                label = entry.label.ifEmpty { entry.location },
                detail = listOfNotNull(entry.artist.ifEmpty { null }, playedAt(entry.playedAt)).joinToString(", "),
                extraActions = listOf(
                    RowAction(getString(R.string.history_remove)) {
                        keepFocusAfterRemoving("history_${entry.id}")
                        app.libraryMarks.change { it.removeEntry(entry.id) }
                        // Sem mudança (já não estava lá), nada refaz a lista: o foco guardado não fica para depois.
                        pendingFocus = null
                        announce(getString(R.string.history_removed))
                    },
                ),
            )
        }
    }

    private fun summaryEntry(summary: LibraryMarks.HistorySummary): Entry = Entry(
        id = "summary_${summary.location}",
        location = summary.location,
        label = summary.label.ifEmpty { summary.location },
        detail = listOfNotNull(
            summary.artist.ifEmpty { null },
            getString(R.string.history_plays_last, summary.playCount, playedAt(summary.lastPlayedAt)),
        ).joinToString(", "),
        extraActions = listOf(
            RowAction(getString(R.string.history_remove_all)) {
                keepFocusAfterRemoving("summary_${summary.location}")
                app.libraryMarks.change { it.removeMedia(summary.location) }
                // Sem mudança (já não estava lá), nada refaz a lista: o foco guardado não fica para depois.
                pendingFocus = null
                announce(getString(R.string.history_removed))
            },
        ),
    )

    private fun playedAt(epochMs: Long): String =
        DateUtils.formatDateTime(
            requireContext(),
            epochMs,
            DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_SHOW_YEAR,
        )

    private fun viewLabel(value: String): String = getString(
        when (value) {
            HISTORY_GROUPED -> R.string.history_view_grouped
            HISTORY_MOST_PLAYED -> R.string.history_view_most_played
            else -> R.string.history_view_all
        },
    )

    /**
     * Tocar, aleatório e fila, como em toda lista, depois as ações próprias desta lista. O
     * Localizar fica nas listas sem a caixa de filtro (o histórico tem a dele), antes de Limpar.
     */
    private fun screenActions(entries: List<Entry>): List<ScreenAction> = buildList {
        if (entries.isNotEmpty()) addAll(ListPlay.screenActions(this@SmartListFragment, ListPlay.now(entries.map { item(it) })))
        if (kind != HISTORY) add(findAction())
        when (kind) {
            HISTORY -> {
                add(ScreenAction(getString(R.string.history_change_view)) { chooseView() })
                add(ScreenAction(getString(R.string.retrospective_title)) { showRetrospective(requireContext(), app, ::announce) })
                if (marks.allHistory.isNotEmpty()) add(ScreenAction(getString(R.string.history_clear)) { clearHistory() })
            }
            CONTINUE -> if (entries.isNotEmpty()) add(ScreenAction(getString(R.string.settings_clear_resume)) { clearPositions() })
        }
    }

    private fun chooseView() {
        val values = listOf(HISTORY_ALL, HISTORY_GROUPED, HISTORY_MOST_PLAYED)
        Dialogs.choose(requireContext(), getString(R.string.history_change_view), values.map(::viewLabel), values.indexOf(historyView)) { index ->
            historyView = values[index]
            refresh(focusIndex = 0)
        }
    }

    private fun clearHistory() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.history_clear),
            getString(R.string.history_clear_message),
            getString(R.string.history_clear),
        ) {
            app.libraryMarks.change { it.clearHistory() }
            announce(getString(R.string.history_cleared))
        }
    }

    private fun clearPositions() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.settings_clear_resume),
            getString(R.string.settings_clear_resume_message),
            getString(R.string.settings_clear_resume_confirm),
        ) {
            app.resume.clear()
            announce(getString(R.string.settings_resume_cleared))
            refresh()
        }
    }

    companion object {
        private const val ARG_KIND = "kind"
        const val CONTINUE = "continue"
        const val FAVORITES = "favorites"
        const val RATED = "rated"
        const val MOST_PLAYED = "most_played"
        const val HISTORY = "history"
        private const val HISTORY_ALL = "all"
        private const val HISTORY_GROUPED = "grouped"
        private const val HISTORY_MOST_PLAYED = "most_played"

        fun create(kind: String) = SmartListFragment().apply { arguments = bundleOf(ARG_KIND to kind) }

        fun title(context: Context, kind: String): String = context.getString(
            when (kind) {
                CONTINUE -> R.string.smart_continue
                FAVORITES -> R.string.smart_favorites
                RATED -> R.string.smart_rated
                MOST_PLAYED -> R.string.smart_most_played
                else -> R.string.smart_history
            },
        )

        private val KINDS = listOf(CONTINUE, FAVORITES, RATED, MOST_PLAYED, HISTORY)

        /**
         * As linhas que abrem cada lista, no grupo Biblioteca inteligente da aba Playlists,
         * com as mesmas ações de tocar das playlists.
         */
        fun rows(screen: ListScreen, open: (SmartListFragment) -> Unit): List<Row> {
            val context = screen.requireContext()
            val app = context.applicationContext as KeyTuneApp
            return listOf(Row(id = "smart_heading", title = context.getString(R.string.smart_heading), heading = true)) +
                KINDS.map { kind ->
                    Row(
                        id = "smart_$kind",
                        title = title(context, kind),
                        clickLabel = context.getString(R.string.open),
                        onClick = { open(create(kind)) },
                        actions = ListPlay.rowActions(screen, { deliver -> deliver(items(app, kind)) }),
                    )
                }
        }

        /** As mídias de uma lista, na ordem em que ela as mostra (o histórico, do mais recente). */
        fun items(app: KeyTuneApp, kind: String): List<MediaItem> {
            val marks = app.libraryMarks.marks
            val found: List<Pair<String, String>> = when (kind) {
                CONTINUE -> app.resume.keysNewestFirst().filter { app.resume.get(it) != null }.map { it to marks.record(it)?.label.orEmpty() }
                FAVORITES -> marks.favorites().map { it.location to it.label }
                RATED -> marks.rated().map { it.location to it.label }
                MOST_PLAYED -> marks.grouped(mostPlayedFirst = true).map { it.location to it.label }
                else -> marks.recent().map { it.location to it.label }
            }
            return found.map { (location, label) -> MediaItems.fromLocation(location, label.ifEmpty { null }) }
        }

        /** A Retrospectiva do ano, como no Windows: escolhe o ano quando há mais de um. */
        fun showRetrospective(context: Context, app: KeyTuneApp, announce: (String) -> Unit) {
            val zone = ZoneId.systemDefault()
            val entries = app.libraryMarks.marks.allHistory
            val thisYear = LocalDate.now(zone).year
            val years = (Retrospective.years(entries, zone) + thisYear).distinct().sortedDescending()
            fun show(year: Int) {
                ReadingDialog.show(
                    context,
                    context.getString(R.string.retrospective_of, year),
                    retrospectiveLines(context, Retrospective.build(entries, year, zone)),
                )
            }
            if (years.size == 1) {
                show(thisYear)
                return
            }
            Dialogs.choose(context, context.getString(R.string.retrospective_choose_year), years.map(Int::toString), years.indexOf(thisYear)) {
                show(years[it])
            }
        }

        private fun locale(context: Context): Locale = context.resources.configuration.locales[0]

        private fun capitalized(text: String, locale: Locale) = text.replaceFirstChar { it.titlecase(locale) }

        private fun plays(context: Context, count: Int): String =
            if (count == 1) context.getString(R.string.retro_play_one) else context.getString(R.string.retro_play_many, count)

        /** Horas e minutos por extenso: o leitor de tela lê "1:02:03" como um horário. */
        private fun listeningTime(context: Context, durationMs: Long): String {
            val total = maxOf(1L, Math.round(durationMs / 60_000.0))
            val hours = (total / 60).toInt()
            val minutes = (total % 60).toInt()
            val hoursText = if (hours == 1) context.getString(R.string.retro_one_hour) else context.getString(R.string.retro_hours, hours)
            val minutesText = if (minutes == 1) context.getString(R.string.retro_one_minute) else context.getString(R.string.retro_minutes, minutes)
            return when {
                hours > 0 && minutes > 0 -> context.getString(R.string.retro_and, hoursText, minutesText)
                hours > 0 -> hoursText
                else -> minutesText
            }
        }

        /** A Retrospectiva em linhas: o título e cada grupo (faixas, artistas, quando) são cabeçalhos. */
        fun retrospectiveLines(context: Context, report: Retrospective.Report): List<ReadingDialog.Line> {
            if (report.totalPlays == 0) return listOf(ReadingDialog.Line(context.getString(R.string.retro_empty, report.year)))
            val locale = locale(context)
            val lines = mutableListOf<ReadingDialog.Line>()
            fun heading(text: String) { lines += ReadingDialog.Line(text, heading = true) }
            fun line(text: String) { lines += ReadingDialog.Line(text) }
            fun ranking(title: String, list: List<Pair<String, Int>>) {
                heading(title)
                list.forEachIndexed { index, (name, count) -> line(context.getString(R.string.retro_rank, index + 1, name, plays(context, count))) }
            }
            heading(context.getString(R.string.retro_heading, report.year))
            line(context.getString(R.string.retro_plays, plays(context, report.totalPlays)))
            report.durationMs?.let { line(context.getString(R.string.retro_time, listeningTime(context, it))) }
            ranking(context.getString(R.string.retro_tracks), report.topTracks)
            if (report.topArtists.isNotEmpty()) ranking(context.getString(R.string.retro_artists), report.topArtists)
            val month = report.favoriteMonth?.let { capitalized(Month.of(it).getDisplayName(TextStyle.FULL, locale), locale) }
            val weekday = report.favoriteWeekday?.let { capitalized(DayOfWeek.of(it).getDisplayName(TextStyle.FULL, locale), locale) }
            if (month != null || weekday != null) {
                heading(context.getString(R.string.retro_when))
                month?.let { line(context.getString(R.string.retro_month, it)) }
                weekday?.let { line(context.getString(R.string.retro_weekday, it)) }
            }
            report.firstTrack?.let {
                heading(context.getString(R.string.retro_first))
                line(it)
            }
            return lines
        }
    }
}
