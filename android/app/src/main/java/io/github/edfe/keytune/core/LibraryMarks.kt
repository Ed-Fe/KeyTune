package io.github.edfe.keytune.core

import java.time.Instant
import java.time.ZoneId

/**
 * A biblioteca inteligente do KeyTune para Windows: favoritos, avaliações de zero a cinco
 * estrelas e o histórico local de reprodução, com as mesmas regras.
 *
 * Cada mídia é guardada pelo endereço (o arquivo da biblioteca, o link do KeyTube, o
 * episódio, a rádio) e pelo [MediaKind]. O histórico guarda uma linha por reprodução e é
 * aparado ao limite, como no Windows; agrupado, vira uma linha por mídia com quantas vezes
 * tocou (as vistas Recentes e Mais tocadas).
 */
class LibraryMarks(
    records: Collection<MediaRecord> = emptyList(),
    history: List<HistoryEntry> = emptyList(),
) {
    data class MediaRecord(
        val location: String,
        val label: String = "",
        val artist: String = "",
        val durationMs: Long = 0,
        val favorite: Boolean = false,
        val rating: Int = 0,
        val playCount: Int = 0,
        val lastPlayedAt: Long = 0,
        /** `null` enquanto a mídia não tocou com o tipo guardado; aí vale o palpite pelo endereço. */
        val kind: MediaKind? = null,
    )

    data class HistoryEntry(
        val id: Long,
        val location: String,
        val label: String,
        val artist: String,
        /** Em milissegundos desde 1970, como `System.currentTimeMillis()`. */
        val playedAt: Long,
        val positionMs: Long,
        val durationMs: Long,
        val kind: MediaKind = MediaKind.infer(location),
    )

    data class HistorySummary(
        val location: String,
        val label: String,
        val artist: String,
        val playCount: Int,
        val lastPlayedAt: Long,
        val kind: MediaKind,
    )

    private val byLocation = LinkedHashMap<String, MediaRecord>()
    private val entries = ArrayList<HistoryEntry>()
    private var nextId = 1L

    init {
        records.forEach { if (it.location.isNotEmpty()) byLocation[it.location] = it.copy(rating = clampRating(it.rating)) }
        // Da mais recente para a mais antiga, como a lista mostra.
        entries += history.filter { it.location.isNotEmpty() }.sortedWith(NEWEST_FIRST)
        nextId = (entries.maxOfOrNull { it.id } ?: 0L) + 1
    }

    val allRecords: List<MediaRecord> get() = byLocation.values.toList()
    val allHistory: List<HistoryEntry> get() = entries.toList()

    fun record(location: String): MediaRecord? = byLocation[location]

    fun isFavorite(location: String): Boolean = byLocation[location]?.favorite == true

    fun rating(location: String): Int = byLocation[location]?.rating ?: 0

    /** O tipo guardado da mídia, ou o palpite pelo endereço. */
    fun kind(location: String): MediaKind = byLocation[location]?.kind ?: MediaKind.infer(location)

    /** Guarda o nome, a duração e o tipo mais novos sem mexer nos marcadores. */
    fun register(
        location: String,
        label: String = "",
        artist: String = "",
        durationMs: Long = 0,
        kind: MediaKind? = null,
    ): MediaRecord? {
        if (location.isEmpty()) return null
        val old = byLocation[location] ?: MediaRecord(location)
        val updated = old.copy(
            label = label.ifBlank { old.label },
            artist = artist.ifBlank { old.artist },
            durationMs = if (durationMs > 0) durationMs else old.durationMs,
            kind = kind ?: old.kind,
        )
        byLocation[location] = updated
        return updated
    }

    fun setFavorite(location: String, favorite: Boolean, label: String = "", artist: String = ""): Boolean {
        val current = register(location, label, artist) ?: return false
        byLocation[location] = current.copy(favorite = favorite)
        return true
    }

    /** Inverte o favorito e devolve o novo estado, ou null sem endereço. */
    fun toggleFavorite(location: String, label: String = "", artist: String = ""): Boolean? {
        val current = register(location, label, artist) ?: return null
        val now = !current.favorite
        byLocation[location] = current.copy(favorite = now)
        return now
    }

    fun setRating(location: String, rating: Int, label: String = "", artist: String = ""): Boolean {
        val current = register(location, label, artist) ?: return false
        byLocation[location] = current.copy(rating = clampRating(rating))
        return true
    }

    /** As favoritas, as mais bem avaliadas primeiro e depois pelo nome. */
    fun favorites(): List<MediaRecord> =
        byLocation.values.filter { it.favorite }.sortedWith(compareByDescending<MediaRecord> { it.rating }.thenBy { it.label.lowercase() })

    /** As avaliadas, das cinco estrelas para baixo. */
    fun rated(minimum: Int = 1): List<MediaRecord> =
        byLocation.values.filter { it.rating >= minimum }.sortedWith(compareByDescending<MediaRecord> { it.rating }.thenBy { it.label.lowercase() })

    /** Registra uma reprodução e apara o histórico ao [limit]. */
    fun recordPlay(
        location: String,
        label: String = "",
        artist: String = "",
        playedAt: Long,
        positionMs: Long = 0,
        durationMs: Long = 0,
        kind: MediaKind? = null,
        limit: Int = DEFAULT_HISTORY_LIMIT,
    ): HistoryEntry? {
        val current = register(location, label, artist, durationMs, kind) ?: return null
        byLocation[location] = current.copy(playCount = current.playCount + 1, lastPlayedAt = playedAt)
        val entry = HistoryEntry(
            id = nextId++,
            location = location,
            label = current.label,
            artist = current.artist,
            playedAt = playedAt,
            positionMs = positionMs.coerceAtLeast(0),
            durationMs = durationMs.coerceAtLeast(0),
            kind = current.kind ?: MediaKind.infer(location),
        )
        entries.add(0, entry)
        trim(limit)
        return entry
    }

    fun trim(limit: Int) {
        val kept = normalizeLimit(limit)
        while (entries.size > kept) entries.removeAt(entries.lastIndex)
    }

    /** Todas as reproduções, da mais recente para a mais antiga; o filtro é como a busca do Windows. */
    fun recent(query: String = ""): List<HistoryEntry> {
        val terms = searchTerms(query)
        return entries.filter { matches(it.label, it.artist, terms) }
    }

    /**
     * Uma linha por mídia, com quantas vezes tocou e quando foi a última: a mais recente em
     * cima, e tocar de novo a sobe em vez de repetir a linha (a vista "Recentes", como o
     * histórico do YouTube). Com [mostPlayedFirst], as mais tocadas primeiro (a vista "Mais
     * tocadas"). O tipo é o da reprodução mais recente.
     */
    fun grouped(query: String = "", mostPlayedFirst: Boolean = false): List<HistorySummary> {
        val terms = searchTerms(query)
        val summaries = LinkedHashMap<String, HistorySummary>()
        for (entry in entries) {
            if (!matches(entry.label, entry.artist, terms)) continue
            val old = summaries[entry.location]
            summaries[entry.location] = if (old == null) {
                val record = byLocation[entry.location]
                HistorySummary(
                    entry.location,
                    record?.label?.ifEmpty { null } ?: entry.label,
                    record?.artist?.ifEmpty { null } ?: entry.artist,
                    1,
                    entry.playedAt,
                    entry.kind,
                )
            } else {
                old.copy(playCount = old.playCount + 1, lastPlayedAt = maxOf(old.lastPlayedAt, entry.playedAt))
            }
        }
        val order = if (mostPlayedFirst) {
            compareByDescending<HistorySummary> { it.playCount }.thenByDescending { it.lastPlayedAt }
        } else {
            compareByDescending<HistorySummary> { it.lastPlayedAt }
        }
        return summaries.values.sortedWith(order.thenBy { it.label.lowercase() })
    }

    fun removeEntry(id: Long): Boolean = entries.removeAll { it.id == id }

    /** Apaga todas as reproduções de uma mídia (o Remover em Recentes e em Mais tocadas). */
    fun removeMedia(location: String): Boolean = entries.removeAll { it.location == location }

    /** Apaga o histórico e zera as contagens; favoritos e avaliações ficam. */
    fun clearHistory() {
        entries.clear()
        for ((key, record) in byLocation) byLocation[key] = record.copy(playCount = 0, lastPlayedAt = 0)
    }

    fun clearMarks() {
        for ((key, record) in byLocation) byLocation[key] = record.copy(favorite = false, rating = 0)
    }

    private fun matches(label: String, artist: String, terms: List<String>): Boolean {
        if (terms.isEmpty()) return true
        val text = "$label $artist".lowercase()
        return terms.all { it in text }
    }

    companion object {
        const val DEFAULT_HISTORY_LIMIT = 500
        const val MIN_HISTORY_LIMIT = 50
        const val MAX_HISTORY_LIMIT = 20_000
        const val MAX_RATING = 5

        /** Uma faixa conta como ouvida depois de 20 segundos ou de um quarto dela, o que vier antes. */
        const val HISTORY_MINIMUM_MS = 20_000L
        const val HISTORY_PROGRESS_FRACTION = 0.25

        private val NEWEST_FIRST = compareByDescending<HistoryEntry> { it.playedAt }.thenByDescending { it.id }

        fun clampRating(rating: Int): Int = rating.coerceIn(0, MAX_RATING)

        fun normalizeLimit(limit: Int): Int = limit.coerceIn(1, MAX_HISTORY_LIMIT)

        fun historyThresholdMs(durationMs: Long): Long {
            if (durationMs <= 0) return HISTORY_MINIMUM_MS
            val fraction = Math.round(durationMs * HISTORY_PROGRESS_FRACTION)
            return minOf(HISTORY_MINIMUM_MS, maxOf(1L, fraction))
        }

        fun searchTerms(query: String): List<String> = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    }
}

/**
 * A retrospectiva do ano, como no Windows: quantas reproduções, as dez faixas e os cinco
 * artistas mais ouvidos, o mês e o dia da semana com mais reproduções e a primeira faixa.
 */
object Retrospective {
    data class Report(
        val year: Int,
        val totalPlays: Int,
        val durationMs: Long?,
        val topTracks: List<Pair<String, Int>>,
        val topArtists: List<Pair<String, Int>>,
        /** De 1 (janeiro) a 12. */
        val favoriteMonth: Int?,
        /** De 1 (segunda-feira) a 7 (domingo). */
        val favoriteWeekday: Int?,
        val firstTrack: String?,
    )

    fun years(entries: List<LibraryMarks.HistoryEntry>, zone: ZoneId): List<Int> =
        entries.map { Instant.ofEpochMilli(it.playedAt).atZone(zone).year }.distinct().sortedDescending()

    fun build(entries: List<LibraryMarks.HistoryEntry>, year: Int, zone: ZoneId): Report {
        val tracks = LinkedHashMap<String, Int>()
        val trackLabels = HashMap<String, String>()
        val artists = LinkedHashMap<String, Int>()
        val artistLabels = HashMap<String, String>()
        val months = HashMap<Int, Int>()
        val weekdays = HashMap<Int, Int>()
        var duration = 0L
        var first: String? = null
        var total = 0
        for (entry in entries.sortedWith(compareBy<LibraryMarks.HistoryEntry> { it.playedAt }.thenBy { it.id })) {
            val played = Instant.ofEpochMilli(entry.playedAt).atZone(zone)
            if (played.year != year) continue
            total++
            val title = entry.label.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ").ifEmpty { entry.location }
            if (first == null) first = title
            tracks[entry.location] = (tracks[entry.location] ?: 0) + 1
            trackLabels[entry.location] = title
            // O artista vem da faixa (KeyTube, etiquetas) ou do nome "Artista - Música", como no Windows.
            val artist = entry.artist.trim().ifEmpty {
                val parts = title.split(" - ", limit = 2)
                if (parts.size == 2 && parts[0].isNotBlank() && parts[1].isNotBlank()) parts[0].trim() else ""
            }
            if (artist.isNotEmpty()) {
                val key = artist.lowercase()
                artists[key] = (artists[key] ?: 0) + 1
                artistLabels.putIfAbsent(key, artist)
            }
            months.merge(played.monthValue, 1, Int::plus)
            weekdays.merge(played.dayOfWeek.value, 1, Int::plus)
            duration += entry.durationMs.coerceAtLeast(0)
        }
        return Report(
            year = year,
            totalPlays = total,
            durationMs = duration.takeIf { it > 0 },
            topTracks = rank(tracks, trackLabels, 10),
            topArtists = rank(artists, artistLabels, 5),
            favoriteMonth = favorite(months),
            favoriteWeekday = favorite(weekdays),
            firstTrack = first,
        )
    }

    private fun rank(counts: Map<String, Int>, labels: Map<String, String>, limit: Int): List<Pair<String, Int>> =
        counts.keys
            .sortedWith(compareByDescending<String> { counts.getValue(it) }.thenBy { labels.getValue(it).lowercase() }.thenBy { it })
            .take(limit)
            .map { labels.getValue(it) to counts.getValue(it) }

    private fun favorite(counts: Map<Int, Int>): Int? =
        counts.keys.minWithOrNull(compareByDescending<Int> { counts.getValue(it) }.thenBy { it })
}
