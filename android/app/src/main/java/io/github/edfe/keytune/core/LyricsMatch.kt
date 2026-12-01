package io.github.edfe.keytune.core

import kotlin.math.abs
import kotlin.math.roundToLong

/**
 * As regras da busca de letras que não dependem da rede, iguais às do `lyrics/lrclib.py`
 * do Windows: limpar o título de um vídeo, escolher o melhor resultado do LRCLIB e saber
 * se uma duração serve para a busca exata.
 */
object LyricsMatch {
    /** Um registro do LRCLIB. [durationSeconds] é 0 quando ele não diz. */
    data class Record(
        val trackName: String,
        val artistName: String,
        val plainLyrics: String = "",
        val syncedLyrics: String = "",
        val instrumental: Boolean = false,
        val durationSeconds: Double = 0.0,
    ) {
        val hasLyrics: Boolean get() = syncedLyrics.isNotBlank() || plainLyrics.isNotBlank()
    }

    /** A tolerância do próprio LRCLIB no `/api/get`, usada também para ordenar a busca. */
    const val DURATION_TOLERANCE_SECONDS = 2.0
    private const val MAX_DURATION_SECONDS = 3600.0

    // Enfeites comuns de títulos de vídeo que nunca são parte do nome da música.
    private val TITLE_NOISE = Regex(
        """\s*[(\[][^)\]]*\b(official|oficial|video|v[ií]deo|lyrics?|letra|audio|[aá]udio|clipe|clip|""" +
            """visualizer|hd|4k|remaster(?:ed)?|live|ao vivo|en vivo)\b[^)\]]*[)\]]""",
        RegexOption.IGNORE_CASE,
    )
    private val SPACES = Regex("""\s+""")

    /** Tira enfeites como "(Official Video)" ou "[Lyrics]". */
    fun cleanTitle(title: String?): String {
        val cleaned = TITLE_NOISE.replace(title.orEmpty(), "")
        return cleaned.trim().split(SPACES).filter { it.isNotEmpty() }.joinToString(" ").trim(' ', '-')
    }

    /** A duração em segundos, quando está entre 1 segundo e 1 hora; senão `null`. */
    fun validDurationSeconds(durationMs: Long?): Double? {
        val seconds = (durationMs ?: return null) / 1000.0
        return if (seconds in 1.0..MAX_DURATION_SECONDS) seconds else null
    }

    /** A duração arredondada que vai no `/api/get`. */
    fun roundedSeconds(seconds: Double): Long = seconds.roundToLong()

    /**
     * O resultado da busca a mostrar, ou `null` se nenhum tem letra. A ordem: duração que
     * bate, depois letra sincronizada, depois a ordem do próprio LRCLIB. Os instrumentais
     * ficam de fora: um resultado de busca não é certo o bastante para dizer que não há letra.
     */
    fun chooseBest(records: List<Record?>, durationSeconds: Double?): Record? =
        records.withIndex()
            .filter { (_, record) -> record != null && !record.instrumental && record.hasLyrics }
            .minWithOrNull(
                compareBy<IndexedValue<Record?>>(
                    { if (durationMatches(it.value!!, durationSeconds)) 0 else 1 },
                    { if (it.value!!.syncedLyrics.isNotBlank()) 0 else 1 },
                    { it.index },
                ),
            )?.value

    fun durationMatches(record: Record, durationSeconds: Double?): Boolean {
        if (durationSeconds == null || durationSeconds <= 0 || record.durationSeconds <= 0) return false
        return abs(record.durationSeconds - durationSeconds) <= DURATION_TOLERANCE_SECONDS
    }

    /**
     * O artista e o título de quem toca. Sem artista (uma rádio manda só "Artista - Música"
     * no título), o título é dividido no primeiro " - ".
     */
    fun artistAndTitle(artist: String?, title: String?): Pair<String, String> {
        val cleanArtist = artist.orEmpty().trim()
        val cleanTitle = title.orEmpty().trim()
        if (cleanArtist.isNotEmpty() || !cleanTitle.contains(" - ")) return cleanArtist to cleanTitle
        return cleanTitle.substringBefore(" - ").trim() to cleanTitle.substringAfter(" - ").trim()
    }
}
