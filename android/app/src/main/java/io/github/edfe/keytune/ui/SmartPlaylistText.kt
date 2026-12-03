package io.github.edfe.keytune.ui

import android.content.Context
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists

/** Os nomes das ordens e o resumo de uma regra, numa frase, como `describe_rule` no Windows. */
object SmartPlaylistText {
    fun sortLabel(context: Context, sort: SmartPlaylists.Sort): String = context.getString(
        when (sort) {
            SmartPlaylists.Sort.RECENTLY_PLAYED -> R.string.smart_sort_recent
            SmartPlaylists.Sort.LEAST_RECENTLY_PLAYED -> R.string.smart_sort_least_recent
            SmartPlaylists.Sort.MOST_PLAYED -> R.string.smart_sort_most_played
            SmartPlaylists.Sort.HIGHEST_RATED -> R.string.smart_sort_rated
            SmartPlaylists.Sort.TITLE -> R.string.smart_sort_title
            SmartPlaylists.Sort.RANDOM -> R.string.smart_sort_random
        },
    )

    private fun counted(context: Context, count: Int, one: Int, many: Int): String =
        if (count == 1) context.getString(one, count) else context.getString(many, count)

    fun describe(context: Context, rule: SmartPlaylists.Rule): String {
        val parts = buildList {
            if (rule.favoritesOnly) add(context.getString(R.string.smart_rule_favorites))
            if (rule.minimumRating > 0) add(counted(context, rule.minimumRating, R.string.smart_rule_rating_one, R.string.smart_rule_rating_many))
            if (rule.folder.isNotEmpty()) add(context.getString(R.string.smart_rule_folder, rule.folder))
            if (rule.notPlayedForDays > 0) add(counted(context, rule.notPlayedForDays, R.string.smart_rule_days_one, R.string.smart_rule_days_many))
            if (rule.minimumPlayCount > 0) add(counted(context, rule.minimumPlayCount, R.string.smart_rule_plays_one, R.string.smart_rule_plays_many))
            if (!rule.includeNeverPlayed) add(context.getString(R.string.smart_rule_no_never_played))
            if (!rule.excludeRemote) add(context.getString(R.string.smart_rule_remote))
        }.ifEmpty { listOf(context.getString(R.string.smart_rule_whole_library)) }
        val locale = context.resources.configuration.locales[0]
        return context.getString(
            R.string.smart_rule_summary,
            parts.joinToString(", "),
            sortLabel(context, rule.sort).lowercase(locale),
            rule.limit,
        )
    }
}
