package io.github.edfe.keytune.core

import kotlin.random.Random

/**
 * Playlists inteligentes, como no Windows: uma regra salva que vira uma lista na hora em
 * que abre, então acompanha as avaliações e o histórico. Esta parte só valida a regra e
 * escolhe as mídias; quem guarda é a camada de dados, e quem mostra é a tela.
 */
object SmartPlaylists {
    enum class Sort(val key: String) {
        RECENTLY_PLAYED("recently_played"),
        LEAST_RECENTLY_PLAYED("least_recently_played"),
        MOST_PLAYED("most_played"),
        HIGHEST_RATED("highest_rated"),
        TITLE("title"),
        RANDOM("random"),
        ;

        companion object {
            fun fromKey(key: String?): Sort = entries.firstOrNull { it.key == key } ?: RECENTLY_PLAYED
        }
    }

    const val DEFAULT_LIMIT = 100
    const val MIN_LIMIT = 1
    const val MAX_LIMIT = 5000
    const val MAX_NOT_PLAYED_DAYS = 3650
    const val MAX_PLAY_COUNT = 100_000
    private const val DAY_MS = 86_400_000L

    /** Os critérios, com os mesmos nomes e padrões do Windows. */
    data class Rule(
        val name: String = "",
        val favoritesOnly: Boolean = false,
        val minimumRating: Int = 0,
        /** Uma pasta da biblioteca ("Rock/Anos 80"), com tudo o que está abaixo dela; vazio é a biblioteca toda. */
        val folder: String = "",
        val notPlayedForDays: Int = 0,
        val minimumPlayCount: Int = 0,
        val includeNeverPlayed: Boolean = true,
        val excludeRemote: Boolean = true,
        val sort: Sort = Sort.RECENTLY_PLAYED,
        val limit: Int = DEFAULT_LIMIT,
    ) {
        fun normalized(): Rule = copy(
            name = name.trim(),
            minimumRating = minimumRating.coerceIn(0, 5),
            folder = normalizeFolder(folder),
            notPlayedForDays = notPlayedForDays.coerceIn(0, MAX_NOT_PLAYED_DAYS),
            minimumPlayCount = minimumPlayCount.coerceIn(0, MAX_PLAY_COUNT),
            limit = limit.coerceIn(MIN_LIMIT, MAX_LIMIT),
        )
    }

    /** Uma mídia que a regra pode escolher, com o que a biblioteca sabe dela. */
    data class Candidate(
        val location: String,
        val label: String,
        /** A pasta dentro da biblioteca ("Rock/Album"; "" na raiz); nulo fora dela. */
        val folder: String?,
        val isRemote: Boolean,
        val favorite: Boolean = false,
        val rating: Int = 0,
        val playCount: Int = 0,
        val lastPlayedAt: Long = 0,
    )

    fun normalizeFolder(folder: String): String =
        folder.trim().replace('\\', '/').split('/').filter { it.isNotBlank() }.joinToString("/")

    /** Se [candidate] está em [folder] ou abaixo dela, sem diferença de maiúsculas. */
    fun inFolder(candidate: Candidate, folder: String): Boolean {
        val wanted = normalizeFolder(folder).lowercase()
        if (wanted.isEmpty()) return true
        val own = candidate.folder?.let(::normalizeFolder)?.lowercase() ?: return false
        return own == wanted || own.startsWith("$wanted/")
    }

    fun matches(rule: Rule, candidate: Candidate, nowMs: Long): Boolean {
        if (rule.favoritesOnly && !candidate.favorite) return false
        if (rule.minimumRating > 0 && candidate.rating < rule.minimumRating) return false
        if (rule.folder.isNotEmpty() && !inFolder(candidate, rule.folder)) return false
        if (rule.excludeRemote && candidate.isRemote) return false
        if (rule.minimumPlayCount > 0 && candidate.playCount < rule.minimumPlayCount) return false
        val neverPlayed = candidate.lastPlayedAt <= 0
        if (rule.notPlayedForDays > 0) {
            val cutoff = nowMs - rule.notPlayedForDays * DAY_MS
            return if (neverPlayed) rule.includeNeverPlayed else candidate.lastPlayedAt <= cutoff
        }
        return !neverPlayed || rule.includeNeverPlayed
    }

    /** As mídias que atendem à regra, já ordenadas e cortadas no limite. */
    fun query(rule: Rule, candidates: List<Candidate>, nowMs: Long, random: Random = Random.Default): List<Candidate> {
        val normalized = rule.normalized()
        val found = candidates.distinctBy { it.location }.filter { matches(normalized, it, nowMs) }
        val byTitle = compareBy<Candidate> { it.label.lowercase() }
        val sorted = when (normalized.sort) {
            Sort.RECENTLY_PLAYED -> found.sortedWith(compareByDescending<Candidate> { it.lastPlayedAt }.then(byTitle))
            Sort.LEAST_RECENTLY_PLAYED -> found.sortedWith(compareBy<Candidate> { it.lastPlayedAt }.then(byTitle))
            Sort.MOST_PLAYED -> found.sortedWith(
                compareByDescending<Candidate> { it.playCount }.thenByDescending { it.lastPlayedAt }.then(byTitle),
            )
            Sort.HIGHEST_RATED -> found.sortedWith(
                compareByDescending<Candidate> { it.rating }.thenByDescending { it.favorite }.then(byTitle),
            )
            Sort.TITLE -> found.sortedWith(byTitle)
            Sort.RANDOM -> found.shuffled(random)
        }
        return sorted.take(normalized.limit)
    }
}
