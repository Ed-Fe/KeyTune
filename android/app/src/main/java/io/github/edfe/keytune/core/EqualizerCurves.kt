package io.github.edfe.keytune.core

import kotlin.math.ln
import kotlin.math.roundToInt

/**
 * Os presets do equalizador do KeyTune para Windows, com as mesmas curvas de 10 bandas.
 *
 * O equalizador do Android tem as bandas que o aparelho oferece (em geral 5, às vezes
 * mais), então cada curva é levada para as bandas do aparelho: o ganho de cada banda sai
 * da curva interpolada na escala logarítmica de frequência, que é como o ouvido percebe.
 * Não há pré-amplificação separada no Android; ela entra somada a todas as bandas.
 *
 * Os presets do Windows que precisam de filtros, compressão ou som mono (as rádios FM e
 * AM, o telefone, o vinil, a festa no vizinho e o som automotivo) ficam de fora, porque
 * só um equalizador de bandas não reproduz esses efeitos.
 */
object EqualizerCurves {
    /** As frequências centrais das 10 bandas do Windows, em hertz. */
    val WINDOWS_BANDS_HZ = listOf(60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0)

    const val FLAT = "flat"
    const val CUSTOM = "custom"

    class Preset(val key: String, val preampDb: Double, val bandGainsDb: List<Double>)

    /** Na ordem em que a lista aparece, a mesma do Windows. */
    val PRESETS = listOf(
        Preset(FLAT, 0.0, listOf(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
        Preset("classical", -1.0, listOf(-1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 1.5, 1.0, 0.5)),
        Preset("club", -1.5, listOf(3.0, 2.5, 1.0, 0.0, -0.5, 0.5, 2.0, 2.5, 2.0, 1.0)),
        Preset("dance", -2.0, listOf(3.5, 3.0, 1.0, -0.5, -1.0, 0.0, 2.0, 3.0, 2.5, 1.5)),
        Preset("fullbass", -2.0, listOf(4.0, 3.0, 1.5, 0.0, -1.0, -1.5, -2.0, -2.5, -2.0, -1.5)),
        Preset("fullbasstreble", -1.5, listOf(3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.5, 3.0, 2.5, 2.0)),
        Preset("fulltreble", -2.0, listOf(-2.5, -2.0, -1.5, -0.5, 0.5, 1.5, 3.0, 4.0, 3.5, 3.0)),
        Preset("headphones", -1.5, listOf(1.5, 1.0, 0.0, -0.5, 0.0, 1.0, 2.0, 2.5, 2.0, 1.5)),
        Preset("largehall", -1.0, listOf(2.0, 1.5, 0.5, -0.5, -1.0, 0.5, 1.5, 2.0, 1.5, 1.0)),
        Preset("live", -1.0, listOf(1.0, 0.5, 0.0, 0.5, 1.0, 1.5, 1.5, 1.0, 0.5, 0.0)),
        Preset("party", -2.0, listOf(3.0, 2.5, 0.5, -0.5, -1.0, 0.0, 1.0, 3.0, 2.5, 1.5)),
        Preset("pop", -1.0, listOf(1.5, 1.0, 0.0, -0.5, 0.5, 1.5, 1.0, 1.0, 0.5, 0.0)),
        Preset("reggae", -1.5, listOf(3.0, 2.5, 1.0, -0.5, -1.0, 0.0, 0.5, 1.0, 0.5, 0.0)),
        Preset("rock", -1.5, listOf(2.0, 1.0, -0.5, -1.5, -0.5, 1.5, 2.5, 2.0, 1.5, 1.0)),
        Preset("ska", -1.0, listOf(1.5, 1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 1.5, 1.0)),
        Preset("soft", -0.5, listOf(1.0, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0)),
        Preset("softrock", -1.0, listOf(1.5, 1.0, 0.5, 0.0, 0.0, 1.0, 1.5, 1.5, 1.0, 0.5)),
        Preset("techno", -2.0, listOf(4.0, 3.0, 1.0, -1.0, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5)),
    )

    fun preset(key: String?): Preset? = PRESETS.firstOrNull { it.key == key }

    /**
     * O ganho, em milibéis, de cada banda do aparelho para [preset], dentro do que o
     * aparelho aceita ([minMillibels] a [maxMillibels]).
     */
    fun toDeviceBands(preset: Preset, centersHz: List<Double>, minMillibels: Int, maxMillibels: Int): List<Int> =
        centersHz.map { center ->
            val gainDb = interpolate(WINDOWS_BANDS_HZ, preset.bandGainsDb, center) + preset.preampDb
            (gainDb * 100).roundToInt().coerceIn(minMillibels, maxMillibels)
        }

    /** A curva entre os pontos dados, em escala logarítmica; fora deles vale o ponto da ponta. */
    fun interpolate(frequenciesHz: List<Double>, gainsDb: List<Double>, targetHz: Double): Double {
        require(frequenciesHz.size == gainsDb.size && frequenciesHz.isNotEmpty())
        if (targetHz <= frequenciesHz.first()) return gainsDb.first()
        if (targetHz >= frequenciesHz.last()) return gainsDb.last()
        val upper = frequenciesHz.indexOfFirst { it >= targetHz }
        val lower = upper - 1
        val fraction = (ln(targetHz) - ln(frequenciesHz[lower])) / (ln(frequenciesHz[upper]) - ln(frequenciesHz[lower]))
        return gainsDb[lower] + (gainsDb[upper] - gainsDb[lower]) * fraction
    }

    /**
     * Os ganhos que valem para o preset [presetKey] (ou o ajuste próprio, quando é
     * [CUSTOM]) nas bandas do aparelho. Um ajuste próprio feito para outras bandas, ou
     * um preset que não existe mais, volta ao som original.
     */
    fun bandsFor(presetKey: String, customText: String?, centersHz: List<Double>, minMillibels: Int, maxMillibels: Int): List<Int> {
        if (presetKey == CUSTOM) {
            decode(customText, centersHz.size)?.let { saved -> return saved.map { it.coerceIn(minMillibels, maxMillibels) } }
        }
        val preset = preset(presetKey) ?: preset(FLAT)!!
        return toDeviceBands(preset, centersHz, minMillibels, maxMillibels)
    }

    /** Guarda os ganhos de um ajuste próprio como texto ("-150,0,200"). */
    fun encode(millibels: List<Int>): String = millibels.joinToString(",")

    /** Lê o texto de [encode]; devolve nulo se não servir para [bandCount] bandas. */
    fun decode(text: String?, bandCount: Int): List<Int>? {
        val values = text?.split(',')?.mapNotNull { it.trim().toIntOrNull() } ?: return null
        return values.takeIf { it.size == bandCount && bandCount > 0 }
    }
}
