package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.text.format.DateUtils
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.HistoryDays
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.MediaKind
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.Retrospective
import io.github.edfe.keytune.playback.MediaItems
import java.time.Instant
import java.time.LocalDate
import java.time.Month
import java.time.DayOfWeek
import java.time.ZoneId
import java.time.format.TextStyle
import java.util.Locale

/**
 * As listas da biblioteca inteligente do Windows: Continuar ouvindo (`Ctrl+Shift+R`),
 * Favoritas, Mais bem avaliadas, Mais tocadas e o Histórico de reprodução
 * (`Ctrl+Shift+H` e o botão Histórico da barra do alto), com as três vistas (Recentes, Todas
 * as reproduções e Mais tocadas), o filtro e a Retrospectiva do ano. Em Recentes e em Todas
 * as reproduções, cada dia é um cabeçalho (Hoje, Ontem, o dia da semana, a data), para o
 * TalkBack pular de um dia para o outro.
 *
 * Tocar numa linha toca a lista inteira dali em diante (só as mídias, sem os cabeçalhos),
 * como abrir a playlist no Windows; o menu da linha tem as ações de sempre de uma faixa.
 */
class SmartListFragment : ListScreen() {
    private val kind: String get() = arguments?.getString(ARG_KIND) ?: HISTORY
    private var historyView = HISTORY_RECENT
    private var query = ""

    /** Se esta tela é o histórico de reprodução (a barra do alto não o abre de novo por cima). */
    val isHistory: Boolean get() = kind == HISTORY

    override val screenTitle: String get() = title(requireContext(), kind)

    private val changed: () -> Unit = { refresh() }

    /** Os ids das mídias à vista (sem os cabeçalhos dos dias), para achar a vizinha de uma linha que sai. */
    private var shownIds: List<String> = emptyList()

    /** A linha que recebe o foco na próxima vez que a lista for refeita: a vizinha da que saiu. */
    private var pendingFocusId: String? = null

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
        val artist: String = "",
        val kind: MediaKind? = null,
        /** Quando tocou (a última vez, em Recentes): diz em que dia a linha fica. */
        val playedAt: Long = 0,
    )

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val focusId = pendingFocusId
        pendingFocusId = null
        val listed = when (kind) {
            CONTINUE -> continueEntries()
            FAVORITES -> marks.favorites().map { recordEntry(it) }
            RATED -> marks.rated().map { recordEntry(it) }
            MOST_PLAYED -> marks.grouped(mostPlayedFirst = true).map { summaryEntry(it) }
            else -> historyEntries()
        }
        // Os dias viram cabeçalhos; as mídias seguem a ordem em que aparecem na tela.
        val days: List<Pair<Row?, List<Entry>>> = if (showsDays()) {
            val zone = ZoneId.systemDefault()
            HistoryDays.group(listed, { it.playedAt }, Instant.now(), zone).map { dayRow(it, zone) to it.items }
        } else {
            listOf(null to listed)
        }
        val entries = days.flatMap { it.second }
        val items = entries.map { item(it) }
        setHeading(heading(entries.size))
        setActions(screenActions(entries, items))
        var index = 0
        val rows = buildList {
            for ((dayHeading, dayEntries) in days) {
                if (dayHeading != null) add(dayHeading)
                for (entry in dayEntries) add(mediaRow(entry, items, index++))
            }
        }
        shownIds = entries.map { it.id }
        // Ao trocar de vista ou de filtro, o foco vai para a primeira mídia: os cabeçalhos dos dias
        // não recebem foco pelo teclado.
        val focus = focusIndex?.let { if (it == 0) rows.indexOfFirst { row -> !row.heading }.coerceAtLeast(0) else it }
            ?: focusId?.let { id -> rows.indexOfFirst { it.id == id }.takeIf { it >= 0 } }
        showRows(rows, emptyText(), focus)
    }

    /** A linha de uma mídia; [index] é a posição dela entre as mídias da lista, sem os cabeçalhos. */
    private fun mediaRow(entry: Entry, items: List<MediaItem>, index: Int) = Row(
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

    private fun showsDays(): Boolean = kind == HISTORY && historyView != HISTORY_MOST_PLAYED

    private fun dayRow(group: HistoryDays.Group<Entry>, zone: ZoneId) = Row(
        id = "day_${group.date}",
        title = dayText(group.label, group.date.atStartOfDay(zone).toInstant().toEpochMilli()),
        heading = true,
    )

    private fun dayText(label: HistoryDays.Label, startOfDay: Long): String {
        val locale = locale(requireContext())
        return when (label) {
            HistoryDays.Label.Today -> getString(R.string.history_today)
            HistoryDays.Label.Yesterday -> getString(R.string.history_yesterday)
            is HistoryDays.Label.Weekday -> capitalized(label.day.getDisplayName(TextStyle.FULL, locale), locale)
            is HistoryDays.Label.Date -> DateUtils.formatDateTime(
                requireContext(),
                startOfDay,
                DateUtils.FORMAT_SHOW_DATE or (if (label.showYear) DateUtils.FORMAT_SHOW_YEAR else DateUtils.FORMAT_NO_YEAR),
            )
        }
    }

    /**
     * Antes de tirar a linha [id]: o foco do TalkBack vai para a mídia que tomar o lugar dela
     * (ou a anterior, se era a última), e não para o topo da lista nem para o cabeçalho de um dia.
     */
    private fun keepFocusAfterRemoving(id: String) {
        val index = shownIds.indexOf(id)
        if (index >= 0) pendingFocusId = shownIds.getOrNull(index + 1) ?: shownIds.getOrNull(index - 1)
    }

    private fun item(entry: Entry): MediaItem = MediaItems.fromHistory(entry.location, entry.label, entry.artist, entry.kind)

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
                artist = record?.artist.orEmpty(),
                kind = record?.kind,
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
        artist = record.artist,
        kind = record.kind,
    )

    // --- Histórico -------------------------------------------------------------

    private fun historyEntries(): List<Entry> = when (historyView) {
        HISTORY_MOST_PLAYED -> marks.grouped(query, mostPlayedFirst = true).map { summaryEntry(it) }
        HISTORY_ALL -> marks.recent(query).map { playEntry(it) }
        else -> marks.grouped(query).map { recentEntry(it) }
    }

    /** Uma reprodução, em Todas as reproduções: o artista, o tipo e a hora. */
    private fun playEntry(entry: LibraryMarks.HistoryEntry): Entry = Entry(
        id = "history_${entry.id}",
        location = entry.location,
        label = entry.label.ifEmpty { entry.location },
        detail = listOfNotNull(entry.artist.ifEmpty { null }, kindText(entry.kind), timeOf(entry.playedAt)).joinToString(", "),
        extraActions = listOf(removeAction("history_${entry.id}", getString(R.string.history_remove)) { it.removeEntry(entry.id) }),
        artist = entry.artist,
        kind = entry.kind,
        playedAt = entry.playedAt,
    )

    /** Uma mídia, em Recentes: o artista, o tipo, a hora da última vez e quantas vezes tocou. */
    private fun recentEntry(summary: LibraryMarks.HistorySummary): Entry = Entry(
        id = "summary_${summary.location}",
        location = summary.location,
        label = summary.label.ifEmpty { summary.location },
        detail = listOfNotNull(
            summary.artist.ifEmpty { null },
            kindText(summary.kind),
            timeOf(summary.lastPlayedAt),
            getString(R.string.history_times, summary.playCount).takeIf { summary.playCount > 1 },
        ).joinToString(", "),
        extraActions = listOf(
            removeAction("summary_${summary.location}", getString(R.string.history_remove_all)) { it.removeMedia(summary.location) },
        ),
        artist = summary.artist,
        kind = summary.kind,
        playedAt = summary.lastPlayedAt,
    )

    /** Uma mídia, em Mais tocadas: quantas vezes tocou e quando foi a última. */
    private fun summaryEntry(summary: LibraryMarks.HistorySummary): Entry = Entry(
        id = "summary_${summary.location}",
        location = summary.location,
        label = summary.label.ifEmpty { summary.location },
        detail = listOfNotNull(
            summary.artist.ifEmpty { null },
            kindText(summary.kind),
            getString(R.string.history_plays_last, summary.playCount, playedAt(summary.lastPlayedAt)),
        ).joinToString(", "),
        extraActions = listOf(
            removeAction("summary_${summary.location}", getString(R.string.history_remove_all)) { it.removeMedia(summary.location) },
        ),
        artist = summary.artist,
        kind = summary.kind,
        playedAt = summary.lastPlayedAt,
    )

    private fun removeAction(id: String, label: String, remove: (LibraryMarks) -> Boolean) = RowAction(label) {
        keepFocusAfterRemoving(id)
        app.libraryMarks.change(remove)
        // Sem mudança (já não estava lá), nada refaz a lista: o foco guardado não fica para depois.
        pendingFocusId = null
        announce(getString(R.string.history_removed))
    }

    private fun kindText(kind: MediaKind): String = getString(
        when (kind) {
            MediaKind.LOCAL -> R.string.history_kind_local
            MediaKind.YOUTUBE_VIDEO -> R.string.history_kind_youtube_video
            MediaKind.YOUTUBE_MUSIC -> R.string.history_kind_youtube_music
            MediaKind.PODCAST -> R.string.history_kind_podcast
            MediaKind.RADIO -> R.string.history_kind_radio
            MediaKind.LINK -> R.string.history_kind_link
        },
    )

    /** A hora, no formato de 12 ou 24 horas do aparelho; o dia está no cabeçalho. */
    private fun timeOf(epochMs: Long): String = DateUtils.formatDateTime(requireContext(), epochMs, DateUtils.FORMAT_SHOW_TIME)

    private fun playedAt(epochMs: Long): String =
        DateUtils.formatDateTime(
            requireContext(),
            epochMs,
            DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_SHOW_YEAR,
        )

    private fun viewLabel(value: String): String = getString(
        when (value) {
            HISTORY_ALL -> R.string.history_view_all
            HISTORY_MOST_PLAYED -> R.string.history_view_most_played
            else -> R.string.history_view_recent
        },
    )

    /**
     * Tocar, aleatório e fila, como em toda lista, depois as ações próprias desta lista. O
     * Localizar fica nas listas sem a caixa de filtro (o histórico tem a dele), antes de Limpar.
     */
    private fun screenActions(entries: List<Entry>, items: List<MediaItem>): List<ScreenAction> = buildList {
        if (entries.isNotEmpty()) addAll(ListPlay.screenActions(this@SmartListFragment, ListPlay.now(items)))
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
        val values = listOf(HISTORY_RECENT, HISTORY_ALL, HISTORY_MOST_PLAYED)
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
        private const val HISTORY_RECENT = "recent"
        private const val HISTORY_ALL = "all"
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

        /**
         * As mídias de uma lista, na ordem em que ela as mostra (o histórico, como a vista
         * Recentes: uma vez cada mídia, da tocada por último), com o tipo guardado.
         */
        fun items(app: KeyTuneApp, kind: String): List<MediaItem> {
            val marks = app.libraryMarks.marks
            fun record(location: String): MediaItem =
                marks.record(location).let { MediaItems.fromHistory(location, it?.label, it?.artist, it?.kind) }
            fun summary(media: LibraryMarks.HistorySummary): MediaItem =
                MediaItems.fromHistory(media.location, media.label, media.artist, media.kind)
            return when (kind) {
                CONTINUE -> app.resume.keysNewestFirst().filter { app.resume.get(it) != null }.map(::record)
                FAVORITES -> marks.favorites().map { record(it.location) }
                RATED -> marks.rated().map { record(it.location) }
                MOST_PLAYED -> marks.grouped(mostPlayedFirst = true).map(::summary)
                else -> marks.grouped().map(::summary)
            }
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
