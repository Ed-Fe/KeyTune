package io.github.edfe.keytune.data

import org.json.JSONObject
import java.io.File

/** Onde cada mídia longa parou, para voltar dali. Guarda as 200 mais recentes. */
class ResumeStore(directory: File) {
    private val file = JsonFile(directory, "resume.json")
    private var positions: LinkedHashMap<String, Long>? = null

    private fun load(): LinkedHashMap<String, Long> {
        positions?.let { return it }
        val loaded = LinkedHashMap<String, Long>()
        val payload = file.read().optJSONObject("positions") ?: JSONObject()
        for (key in payload.keys()) {
            val value = payload.optLong(key, -1)
            if (value > 0) loaded[key] = value
        }
        positions = loaded
        return loaded
    }

    fun get(key: String): Long? = load()[key]

    /** As mídias com posição guardada, da que parou por último para a mais antiga. */
    fun keysNewestFirst(): List<String> = load().keys.reversed()

    fun put(key: String, positionMs: Long) {
        val map = load()
        if (map[key] == positionMs) return
        map.remove(key)
        map[key] = positionMs
        while (map.size > MAX_ENTRIES) map.remove(map.keys.first())
        save()
    }

    fun remove(key: String) {
        if (load().remove(key) != null) save()
    }

    fun clear() {
        load().clear()
        save()
    }

    private fun save() {
        val payload = JSONObject()
        for ((key, value) in load()) payload.put(key, value)
        file.write(JSONObject().put("positions", payload))
    }

    private companion object {
        const val MAX_ENTRIES = 200
    }
}
