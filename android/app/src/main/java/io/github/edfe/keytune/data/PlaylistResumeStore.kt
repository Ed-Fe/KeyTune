package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.PlaylistResumePoint
import org.json.JSONObject
import java.io.File

/**
 * Onde cada playlist parou (a faixa e a posição), como cada aba do KeyTune para Windows:
 * "Tocar" numa playlist volta dali. O [io.github.edfe.keytune.playback.PlaybackService]
 * grava enquanto toca um item que veio de uma playlist. Usado só na linha principal.
 */
class PlaylistResumeStore(directory: File) {
    private val file = JsonFile(directory, "playlist_resume.json")
    private var points: LinkedHashMap<String, PlaylistResumePoint>? = null

    private fun load(): LinkedHashMap<String, PlaylistResumePoint> {
        points?.let { return it }
        val loaded = LinkedHashMap<String, PlaylistResumePoint>()
        val payload = file.read().optJSONObject(KEY_PLAYLISTS) ?: JSONObject()
        for (id in payload.keys()) {
            val entry = payload.optJSONObject(id) ?: continue
            val media = entry.optString(KEY_MEDIA)
            if (id.isEmpty() || media.isEmpty()) continue
            loaded[id] = PlaylistResumePoint(
                mediaId = media,
                index = entry.optInt(KEY_INDEX, -1),
                positionMs = entry.optLong(KEY_POSITION, 0L).coerceAtLeast(0L),
            )
        }
        points = loaded
        return loaded
    }

    /** Onde a playlist [playlistId] parou, ou null se ela nunca tocou (ou recomeçou do início). */
    fun get(playlistId: String): PlaylistResumePoint? = load()[playlistId]

    fun put(playlistId: String, point: PlaylistResumePoint) {
        val map = load()
        if (map[playlistId] == point) return
        map.remove(playlistId)
        map[playlistId] = point
        while (map.size > MAX_ENTRIES) map.remove(map.keys.first())
        save()
    }

    /** Esquece onde a playlist parou: "Recomeçar do início", ou a playlist foi excluída. */
    fun remove(playlistId: String) {
        if (load().remove(playlistId) != null) save()
    }

    private fun save() {
        val payload = JSONObject()
        for ((id, point) in load()) {
            payload.put(
                id,
                JSONObject()
                    .put(KEY_MEDIA, point.mediaId)
                    .put(KEY_INDEX, point.index)
                    .put(KEY_POSITION, point.positionMs),
            )
        }
        file.write(JSONObject().put(KEY_PLAYLISTS, payload))
    }

    private companion object {
        const val MAX_ENTRIES = 500
        const val KEY_PLAYLISTS = "playlists"
        const val KEY_MEDIA = "media"
        const val KEY_INDEX = "index"
        const val KEY_POSITION = "position"
    }
}
