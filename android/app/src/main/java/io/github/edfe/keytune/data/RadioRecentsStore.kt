package io.github.edfe.keytune.data

import io.github.edfe.keytune.radio.RadioStation
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** As rádios ouvidas por último, da mais recente para a mais antiga, como "Ouvidas recentemente" no Windows. */
class RadioRecentsStore(directory: File) {
    private val file = JsonFile(directory, "radio_recents.json")
    private var stations: MutableList<RadioStation>? = null

    fun all(): List<RadioStation> = load().toList()

    /** Põe a rádio no começo da lista; a mesma rádio não aparece duas vezes. */
    fun remember(station: RadioStation) {
        val list = load()
        list.removeAll { it.key == station.key }
        list.add(0, station)
        while (list.size > LIMIT) list.removeAt(list.lastIndex)
        save()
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

    private companion object {
        /** O mesmo limite do Windows. */
        const val LIMIT = 30
    }
}
