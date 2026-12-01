package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.LibraryMarks
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * Onde moram os favoritos, as avaliações e o histórico local de reprodução. O player e as
 * telas usam o mesmo objeto, sempre na linha principal; cada mudança grava o arquivo e
 * avisa quem está olhando (a lista das favoritas, o histórico).
 */
class LibraryMarksStore(directory: File) {
    private val file = JsonFile(directory, "library_marks.json")
    private var loaded: LibraryMarks? = null
    private val listeners = mutableListOf<() -> Unit>()

    val marks: LibraryMarks get() = loaded ?: load().also { loaded = it }

    fun addListener(listener: () -> Unit) {
        listeners += listener
    }

    fun removeListener(listener: () -> Unit) {
        listeners -= listener
    }

    /** Faz a mudança, grava e avisa. Devolve o que a mudança devolveu. */
    fun <T> change(block: (LibraryMarks) -> T): T {
        val result = block(marks)
        save()
        listeners.toList().forEach { it() }
        return result
    }

    private fun load(): LibraryMarks {
        val payload = file.read()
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
                )
            },
            history = (0 until history.length()).mapNotNull { index ->
                val item = history.optJSONObject(index) ?: return@mapNotNull null
                LibraryMarks.HistoryEntry(
                    id = item.optLong("id"),
                    location = item.optString("location"),
                    label = item.optString("label"),
                    artist = item.optString("artist"),
                    playedAt = item.optLong("played"),
                    positionMs = item.optLong("position_ms"),
                    durationMs = item.optLong("duration_ms"),
                )
            },
        )
    }

    private fun save(): Boolean {
        val current = loaded ?: return false
        val records = JSONArray()
        // Uma mídia sem marcador e sem reprodução no histórico não precisa ser guardada.
        val inHistory = current.allHistory.mapTo(HashSet()) { it.location }
        current.allRecords
            .filter { it.favorite || it.rating > 0 || it.playCount > 0 || it.location in inHistory }
            .forEach { record ->
                records.put(
                    JSONObject()
                        .put("location", record.location)
                        .put("label", record.label)
                        .put("artist", record.artist)
                        .put("duration_ms", record.durationMs)
                        .put("favorite", record.favorite)
                        .put("rating", record.rating)
                        .put("play_count", record.playCount)
                        .put("last_played", record.lastPlayedAt),
                )
            }
        val history = JSONArray()
        current.allHistory.forEach { entry ->
            history.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("location", entry.location)
                    .put("label", entry.label)
                    .put("artist", entry.artist)
                    .put("played", entry.playedAt)
                    .put("position_ms", entry.positionMs)
                    .put("duration_ms", entry.durationMs),
            )
        }
        return file.write(JSONObject().put("media", records).put("history", history))
    }
}
