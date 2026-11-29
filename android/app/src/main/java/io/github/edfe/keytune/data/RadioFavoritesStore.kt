package io.github.edfe.keytune.data

import io.github.edfe.keytune.radio.RadioStation
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** As rádios favoritas, na ordem em que foram adicionadas. */
class RadioFavoritesStore(directory: File) {
    private val file = JsonFile(directory, "radio_favorites.json")
    private var stations: MutableList<RadioStation>? = null

    fun all(): List<RadioStation> = load().toList()

    fun contains(station: RadioStation): Boolean = load().any { it.key == station.key }

    fun add(station: RadioStation): Boolean {
        if (contains(station)) return false
        load() += station
        return save()
    }

    fun remove(station: RadioStation): Boolean {
        if (!load().removeAll { it.key == station.key }) return false
        save()
        return true
    }

    private fun load(): MutableList<RadioStation> {
        stations?.let { return it }
        val items = file.read().optJSONArray("stations") ?: JSONArray()
        val loaded = (0 until items.length()).mapNotNull { RadioStation.fromJson(items.optJSONObject(it)) }.toMutableList()
        stations = loaded
        return loaded
    }

    private fun save(): Boolean {
        val items = JSONArray()
        load().forEach { items.put(it.toJson()) }
        return file.write(JSONObject().put("stations", items))
    }
}
