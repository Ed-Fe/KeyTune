package io.github.edfe.keytune.data

import android.content.Context
import androidx.core.content.edit
import io.github.edfe.keytune.core.SmartPlaylists
import org.json.JSONArray
import org.json.JSONObject

/**
 * As playlists inteligentes salvas, na ordem em que aparecem, com os mesmos campos do
 * `smart_playlists` das Preferências do Windows.
 */
class SmartPlaylistStore(context: Context) {
    private val prefs = context.getSharedPreferences("keytune", Context.MODE_PRIVATE)

    fun all(): List<SmartPlaylists.Rule> {
        val raw = prefs.getString(KEY, null) ?: return emptyList()
        val array = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
        return (0 until array.length()).mapNotNull { index ->
            array.optJSONObject(index)?.let(::fromJson)?.takeIf { it.name.isNotEmpty() }
        }.distinctBy { it.name.lowercase() }
    }

    fun find(name: String): SmartPlaylists.Rule? = all().firstOrNull { it.name.equals(name, ignoreCase = true) }

    /** Grava [rule] no lugar de [previousName] (ou no fim, se for nova). */
    fun save(rule: SmartPlaylists.Rule, previousName: String? = null) {
        val clean = rule.normalized()
        // Outra regra com o mesmo nome sai; a editada fica no lugar dela.
        val rules = all().filterNot {
            it.name.equals(clean.name, ignoreCase = true) && !it.name.equals(previousName.orEmpty(), ignoreCase = true)
        }.toMutableList()
        val at = previousName?.let { old -> rules.indexOfFirst { it.name.equals(old, ignoreCase = true) } } ?: -1
        if (at >= 0) rules[at] = clean else rules += clean
        write(rules)
    }

    fun delete(name: String) = write(all().filterNot { it.name.equals(name, ignoreCase = true) })

    private fun write(rules: List<SmartPlaylists.Rule>) {
        val array = JSONArray()
        rules.forEach { array.put(toJson(it)) }
        prefs.edit { putString(KEY, array.toString()) }
    }

    private fun toJson(rule: SmartPlaylists.Rule): JSONObject = JSONObject()
        .put("name", rule.name)
        .put("favorites_only", rule.favoritesOnly)
        .put("minimum_rating", rule.minimumRating)
        .put("folder_path", rule.folder)
        .put("not_played_for_days", rule.notPlayedForDays)
        .put("minimum_play_count", rule.minimumPlayCount)
        .put("include_never_played", rule.includeNeverPlayed)
        .put("exclude_remote", rule.excludeRemote)
        .put("sort_order", rule.sort.key)
        .put("limit", rule.limit)

    private fun fromJson(json: JSONObject): SmartPlaylists.Rule = SmartPlaylists.Rule(
        name = json.optString("name"),
        favoritesOnly = json.optBoolean("favorites_only", false),
        minimumRating = json.optInt("minimum_rating", 0),
        folder = json.optString("folder_path"),
        notPlayedForDays = json.optInt("not_played_for_days", 0),
        minimumPlayCount = json.optInt("minimum_play_count", 0),
        includeNeverPlayed = json.optBoolean("include_never_played", true),
        excludeRemote = json.optBoolean("exclude_remote", true),
        sort = SmartPlaylists.Sort.fromKey(json.optString("sort_order")),
        limit = json.optInt("limit", SmartPlaylists.DEFAULT_LIMIT),
    ).normalized()

    private companion object {
        const val KEY = "smart_playlists"
    }
}
