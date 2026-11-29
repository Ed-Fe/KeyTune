package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.Bookmark
import io.github.edfe.keytune.core.Bookmarks
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID

/**
 * Os marcadores de cada mídia, em `bookmarks.json`, no mesmo formato do KeyTune do
 * Windows (versão 1). A chave é o endereço da mídia. O serviço e as telas usam o
 * mesmo objeto, sempre na thread principal.
 */
class BookmarkStore(directory: File) {
    private val file = JsonFile(directory, "bookmarks.json")
    private var media: MutableMap<String, Entry>? = null
    private val listeners = mutableSetOf<() -> Unit>()

    private data class Entry(var label: String, val bookmarks: MutableList<Bookmark>)

    fun addListener(listener: () -> Unit) {
        listeners += listener
    }

    fun removeListener(listener: () -> Unit) {
        listeners -= listener
    }

    private fun load(): MutableMap<String, Entry> {
        media?.let { return it }
        val loaded = mutableMapOf<String, Entry>()
        val payload = file.read().optJSONObject("media") ?: JSONObject()
        for (key in payload.keys()) {
            val entry = payload.optJSONObject(key) ?: continue
            val items = entry.optJSONArray("bookmarks") ?: continue
            val bookmarks = mutableListOf<Bookmark>()
            for (index in 0 until items.length()) {
                val item = items.optJSONObject(index) ?: continue
                val id = item.optString("id").trim()
                val position = item.optLong("position_ms", -1)
                if (id.isEmpty() || position < 0) continue
                bookmarks += Bookmark(id, position, Bookmarks.cleanName(item.optString("name")), item.optLong("created_epoch"))
            }
            if (bookmarks.isNotEmpty()) {
                loaded[key] = Entry(entry.optString("label"), Bookmarks.sorted(bookmarks).toMutableList())
            }
        }
        media = loaded
        return loaded
    }

    private fun save(): Boolean {
        val payload = JSONObject()
        for ((key, entry) in load().toSortedMap()) {
            if (entry.bookmarks.isEmpty()) continue
            val items = JSONArray()
            for (bookmark in entry.bookmarks) {
                items.put(
                    JSONObject()
                        .put("id", bookmark.id)
                        .put("position_ms", bookmark.positionMs)
                        .put("name", bookmark.name)
                        .put("created_epoch", bookmark.createdEpochSeconds),
                )
            }
            payload.put(key, JSONObject().put("path", key).put("label", entry.label).put("bookmarks", items))
        }
        val saved = file.write(JSONObject().put("version", 1).put("media", payload))
        listeners.toList().forEach { it() }
        return saved
    }

    fun bookmarksFor(mediaKey: String?): List<Bookmark> =
        mediaKey?.let { load()[it]?.bookmarks?.toList() }.orEmpty()

    /**
     * Cria um marcador. Se já existe um a menos de um segundo dali, devolve esse, sem
     * criar outro (como no Windows); o segundo valor diz se o marcador é novo.
     */
    fun add(mediaKey: String, positionMs: Long, name: String = "", label: String = ""): Pair<Bookmark, Boolean> {
        val entry = load().getOrPut(mediaKey) { Entry(label, mutableListOf()) }
        Bookmarks.near(entry.bookmarks, positionMs)?.let { return it to false }
        if (label.isNotEmpty()) entry.label = label
        val bookmark = Bookmark(
            id = UUID.randomUUID().toString().replace("-", "").take(12),
            positionMs = positionMs.coerceAtLeast(0),
            name = Bookmarks.cleanName(name),
            createdEpochSeconds = System.currentTimeMillis() / 1000,
        )
        entry.bookmarks += bookmark
        val sorted = Bookmarks.sorted(entry.bookmarks)
        entry.bookmarks.clear()
        entry.bookmarks += sorted
        save()
        return bookmark to true
    }

    fun rename(mediaKey: String, bookmarkId: String, name: String): Bookmark? {
        val entry = load()[mediaKey] ?: return null
        val index = entry.bookmarks.indexOfFirst { it.id == bookmarkId }
        if (index < 0) return null
        val renamed = entry.bookmarks[index].copy(name = Bookmarks.cleanName(name))
        entry.bookmarks[index] = renamed
        save()
        return renamed
    }

    fun remove(mediaKey: String, bookmarkId: String): Boolean {
        val entries = load()
        val entry = entries[mediaKey] ?: return false
        if (!entry.bookmarks.removeAll { it.id == bookmarkId }) return false
        if (entry.bookmarks.isEmpty()) entries.remove(mediaKey)
        save()
        return true
    }
}
