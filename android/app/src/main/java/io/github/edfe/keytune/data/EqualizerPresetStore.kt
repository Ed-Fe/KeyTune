package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID

/**
 * Os presets personalizados do equalizador, com os mesmos campos do Windows: um id
 * "custom:", o nome, a pré-amplificação e os ganhos das 10 bandas.
 */
class EqualizerPresetStore(directory: File) {
    private val file = JsonFile(directory, "equalizer_presets.json")
    private var presets: MutableList<Preset>? = null

    fun all(): List<Preset> = load().toList()

    fun get(id: String?): Preset? = load().firstOrNull { it.id == id }

    /** O preset embutido ou personalizado de [id]; o Padrão quando ele não existe mais. */
    fun resolve(id: String?): Preset {
        val normalized = EqualizerCurves.normalizeId(id)
        return get(normalized)
            ?: EqualizerCurves.BUILTIN.firstOrNull { it.id == normalized }
            ?: EqualizerCurves.BUILTIN.first()
    }

    fun create(name: String, preampDb: Double, bandGainsDb: List<Double>): Preset {
        val preset = Preset(
            id = EqualizerCurves.CUSTOM_PREFIX + UUID.randomUUID(),
            key = null,
            name = name,
            preampDb = EqualizerCurves.clampGain(preampDb),
            bandGainsDb = EqualizerCurves.normalizeGains(bandGainsDb),
        )
        load() += preset
        save()
        return preset
    }

    /** Troca o preset de mesmo id; um preset embutido nunca muda. */
    fun update(preset: Preset) {
        if (preset.isBuiltin) return
        val list = load()
        val index = list.indexOfFirst { it.id == preset.id }
        if (index < 0) return
        list[index] = preset.copy(
            preampDb = EqualizerCurves.clampGain(preset.preampDb),
            bandGainsDb = EqualizerCurves.normalizeGains(preset.bandGainsDb),
        )
        save()
    }

    fun remove(id: String) {
        if (load().removeAll { it.id == id }) save()
    }

    private fun load(): MutableList<Preset> {
        presets?.let { return it }
        val items = file.read().optJSONArray("presets") ?: JSONArray()
        val loaded = (0 until items.length()).mapNotNull { index ->
            val item = items.optJSONObject(index) ?: return@mapNotNull null
            val id = item.optString("id")
            if (!id.startsWith(EqualizerCurves.CUSTOM_PREFIX)) return@mapNotNull null
            val gains = item.optJSONArray("band_gains_db") ?: JSONArray()
            Preset(
                id = id,
                key = null,
                name = item.optString("name").trim().ifEmpty { null },
                preampDb = EqualizerCurves.clampGain(item.optDouble("preamp_db", 0.0)),
                bandGainsDb = EqualizerCurves.normalizeGains((0 until gains.length()).map { gains.optDouble(it, 0.0) }),
            )
        }.toMutableList()
        presets = loaded
        return loaded
    }

    private fun save(): Boolean {
        val items = JSONArray()
        load().forEach { preset ->
            items.put(
                JSONObject()
                    .put("id", preset.id)
                    .put("name", preset.name.orEmpty())
                    .put("preamp_db", preset.preampDb)
                    .put("band_gains_db", JSONArray(preset.bandGainsDb)),
            )
        }
        return file.write(JSONObject().put("presets", items))
    }
}
