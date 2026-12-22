package io.github.edfe.keytune.download

import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.data.JsonFile
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

/**
 * The downloads that failed and were not downloaded since, kept when the app closes, so they can
 * be tried again with the same folder, number and options. One entry per media; a later success
 * anywhere removes it.
 */
internal class FailedDownloads(directory: File) {
    data class Entry(val request: MediaDownloads.Request, val reason: String)

    private val file = JsonFile(directory, "failed_downloads.json")
    private val lock = Any()
    private var loaded: List<Entry>? = null

    /** All of them, or only those of the "Download all" that uses [folder]. */
    fun entries(folder: String? = null): List<Entry> = synchronized(lock) { read() }
        .filter { folder == null || it.request.folder == folder }

    fun record(request: MediaDownloads.Request, reason: String) = change { list ->
        if (request.key == null) list
        else (list.filter { it.request.key != request.key } + Entry(request, reason)).takeLast(MAX_ENTRIES)
    }

    fun remove(keys: Set<String>) = change { list -> list.filter { it.request.key !in keys } }

    private fun change(edit: (List<Entry>) -> List<Entry>) = synchronized(lock) {
        val before = read()
        val after = edit(before)
        if (after == before) return@synchronized
        loaded = after
        file.write(encode(after))
        Unit
    }

    private fun read(): List<Entry> = loaded ?: decode(file.read()).also { loaded = it }

    companion object {
        private const val MAX_ENTRIES = 1_000

        fun encode(entries: List<Entry>): JSONObject = JSONObject().put(
            "items",
            JSONArray().apply {
                for ((request, reason) in entries) put(
                    JSONObject()
                        .put("title", request.title).put("artist", request.artist).put("reason", reason)
                        .putOpt("video_id", request.videoId).putOpt("url", request.url).putOpt("mime", request.mime)
                        .putOpt("folder", request.folder)
                        .put("resolve_page", request.resolvePage).put("video_allowed", request.videoAllowed)
                        .put("kind", request.options.kind.name).put("quality", request.options.audioQuality.name)
                        .put("height", request.options.videoHeight).put("rate", request.options.sampleRate)
                        .putOpt("folder_uri", request.options.folderUri)
                        .put("number", request.options.numberPlaylist)
                        .putOpt("template", request.options.filenameTemplate)
                        .putOpt("position", request.playlistPosition?.let {
                            JSONObject().put("name", it.name).put("index", it.index).put("total", it.total)
                        }),
                )
            },
        )

        /** An entry that no longer makes sense is dropped; the others stay. */
        fun decode(data: JSONObject): List<Entry> {
            val items = data.optJSONArray("items") ?: return emptyList()
            return (0 until items.length()).mapNotNull { index ->
                val item = items.optJSONObject(index) ?: return@mapNotNull null
                runCatching {
                    fun text(key: String) = (item.opt(key) as? String)?.takeIf { it.isNotEmpty() }
                    val request = MediaDownloads.Request(
                        title = item.getString("title"), artist = item.optString("artist"),
                        videoId = text("video_id"), url = text("url"), mime = text("mime"), folder = text("folder"),
                        options = DownloadOptions(
                            kind = DownloadKind.valueOf(item.getString("kind")),
                            audioQuality = DownloadAudioQuality.valueOf(item.getString("quality")),
                            videoHeight = item.optInt("height"), sampleRate = item.optInt("rate"),
                            folderUri = text("folder_uri"), numberPlaylist = item.optBoolean("number", true),
                            filenameTemplate = text("template"),
                        ),
                        resolvePage = item.optBoolean("resolve_page"), videoAllowed = item.optBoolean("video_allowed"),
                        playlistPosition = item.optJSONObject("position")?.let {
                            DownloadFilename.PlaylistPosition(it.getString("name"), it.getInt("index"), it.getInt("total"))
                        },
                    )
                    Entry(request, item.optString("reason")).takeIf { request.key != null }
                }.getOrNull()
            }
        }
    }
}
