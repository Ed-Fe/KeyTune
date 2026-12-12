package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.MediaKind
import org.json.JSONArray
import org.json.JSONObject

/**
 * O formato do `library_marks.json`: as mídias (`media`) e o histórico (`history`). O campo
 * `kind` é opcional; um arquivo de antes dele carrega igual, e o tipo de cada reprodução
 * vira o palpite pelo endereço ([MediaKind.infer]).
 */
object LibraryMarksJson {
    fun decode(payload: JSONObject): LibraryMarks {
        val records = payload.optJSONArray("media") ?: JSONArray()
        val history = payload.optJSONArray("history") ?: JSONArray()
        return LibraryMarks(
            records = (0 until records.length()).mapNotNull { index ->
                val item = records.optJSONObject(index) ?: return@mapNotNull null
                LibraryMarks.MediaRecord(
                    location = item.optString("location"),
                    label = item.optString("label"),
                    artist = item.optString("artist"),
                    durationMs = item.optLong("duration_ms"),
                    favorite = item.optBoolean("favorite"),
                    rating = item.optInt("rating"),
                    playCount = item.optInt("play_count"),
                    lastPlayedAt = item.optLong("last_played"),
                    kind = kindOf(item),
                )
            },
            history = (0 until history.length()).mapNotNull { index ->
                val item = history.optJSONObject(index) ?: return@mapNotNull null
                val location = item.optString("location")
                LibraryMarks.HistoryEntry(
                    id = item.optLong("id"),
                    location = location,
                    label = item.optString("label"),
                    artist = item.optString("artist"),
                    playedAt = item.optLong("played"),
                    positionMs = item.optLong("position_ms"),
                    durationMs = item.optLong("duration_ms"),
                    kind = kindOf(item) ?: MediaKind.infer(location),
                )
            },
        )
    }

    fun encode(marks: LibraryMarks): JSONObject {
        val records = JSONArray()
        // Uma mídia sem marcador e sem reprodução no histórico não precisa ser guardada.
        val inHistory = marks.allHistory.mapTo(HashSet()) { it.location }
        marks.allRecords
            .filter { it.favorite || it.rating > 0 || it.playCount > 0 || it.location in inHistory }
            .forEach { record ->
                val item = JSONObject()
                    .put("location", record.location)
                    .put("label", record.label)
                    .put("artist", record.artist)
                    .put("duration_ms", record.durationMs)
                    .put("favorite", record.favorite)
                    .put("rating", record.rating)
                    .put("play_count", record.playCount)
                    .put("last_played", record.lastPlayedAt)
                record.kind?.let { item.put("kind", it.key) }
                records.put(item)
            }
        val history = JSONArray()
        marks.allHistory.forEach { entry ->
            history.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("location", entry.location)
                    .put("label", entry.label)
                    .put("artist", entry.artist)
                    .put("played", entry.playedAt)
                    .put("position_ms", entry.positionMs)
                    .put("duration_ms", entry.durationMs)
                    .put("kind", entry.kind.key),
            )
        }
        return JSONObject().put("media", records).put("history", history)
    }

    private fun kindOf(item: JSONObject): MediaKind? =
        if (item.has("kind")) MediaKind.fromKey(item.optString("kind")) else null
}
