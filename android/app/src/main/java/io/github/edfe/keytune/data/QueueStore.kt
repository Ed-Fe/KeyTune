package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.SavedQueue
import io.github.edfe.keytune.core.SavedQueueItem
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** A última fila do player (`queue.json`), para voltar pausada quando o app abre de novo. */
class QueueStore(directory: File) {
    private val file = JsonFile(directory, "queue.json")

    @Synchronized
    fun read(): SavedQueue? {
        val payload = file.read()
        val array = payload.optJSONArray("items") ?: return null
        val items = (0 until array.length()).mapNotNull { index ->
            val item = array.optJSONObject(index) ?: return@mapNotNull null
            SavedQueueItem(
                location = item.optString("location"),
                mediaType = item.optInt("type", 0),
                mimeType = item.text("mime"),
                title = item.text("title"),
                displayTitle = item.text("display_title"),
                artist = item.text("artist"),
                album = item.text("album"),
                station = item.text("station"),
                artwork = item.text("artwork"),
                playlistId = item.text("playlist"),
                live = item.optBoolean("live", false),
                externalWeb = item.optBoolean("external_web", false),
                externalWebPage = item.optBoolean("external_web_page", false),
            )
        }
        return SavedQueue(items, payload.optInt("index", 0), payload.optLong("position_ms", 0L))
    }

    /** Grava a fila; `null` apaga a que havia (uma fila vazia não volta). */
    @Synchronized
    fun write(queue: SavedQueue?) {
        val payload = JSONObject()
        if (queue != null) {
            val array = JSONArray()
            for (item in queue.items) {
                array.put(
                    JSONObject().apply {
                        put("location", item.location)
                        put("type", item.mediaType)
                        item.mimeType?.let { put("mime", it) }
                        item.title?.let { put("title", it) }
                        item.displayTitle?.let { put("display_title", it) }
                        item.artist?.let { put("artist", it) }
                        item.album?.let { put("album", it) }
                        item.station?.let { put("station", it) }
                        item.artwork?.let { put("artwork", it) }
                        item.playlistId?.let { put("playlist", it) }
                        if (item.live) put("live", true)
                        if (item.externalWeb) put("external_web", true)
                        if (item.externalWebPage) put("external_web_page", true)
                    },
                )
            }
            payload.put("items", array)
            payload.put("index", queue.index)
            payload.put("position_ms", queue.positionMs)
        }
        file.write(payload)
    }

    private fun JSONObject.text(name: String): String? = if (has(name) && !isNull(name)) optString(name).ifEmpty { null } else null
}
