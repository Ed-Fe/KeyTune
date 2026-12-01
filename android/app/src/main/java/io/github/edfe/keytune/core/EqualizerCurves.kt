package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.log2
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sinh
import kotlin.math.sqrt

/**
 * O equalizador do KeyTune para Windows (src/player/equalizer): as mesmas 10 bandas, a
 * mesma faixa de ganho, os mesmos presets, com os mesmos nomes, curvas e padrões.
 *
 * No Windows cada banda é um filtro "peaking" do FFmpeg, mais os filtros de faixa
 * (passa-altas e passa-baixas) de alguns presets. O Android não roda esses filtros; ele
 * tem um equalizador de bandas fixas. Então [responseDb] calcula, para qualquer
 * frequência, quanto a cadeia do Windows sobe ou desce o som ali (a resposta de
 * frequência dos mesmos filtros), e o player põe esse valor em cada banda do Android.
 */
object EqualizerCurves {
    /** As frequências centrais das 10 bandas do Windows, em hertz. */
    val BANDS_HZ = listOf(60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0)

    const val GAIN_MIN_DB = -12.0
    const val GAIN_MAX_DB = 12.0
    const val BUILTIN_PREFIX = "builtin:"
    const val CUSTOM_PREFIX = "custom:"
    const val FLAT = "flat"
    const val DEFAULT_PRESET_ID = BUILTIN_PREFIX + FLAT

    /** A taxa de amostragem usada nas contas da resposta; a do áudio quase sempre é 44,1 ou 48 kHz. */
    private const val SAMPLE_RATE = 48000.0

    /** Um filtro além das bandas, como os dos presets de rádio, telefone e vinil do Windows. */
    sealed interface Filter {
        /** O "highpass" do FFmpeg: dois polos, Q de 0,707. */
        data class HighPass(val hz: Double) : Filter

        /** O "lowpass" do FFmpeg: dois polos, Q de 0,707. */
        data class LowPass(val hz: Double) : Filter

        /** O "bass" do FFmpeg (prateleira de graves). */
        data class LowShelf(val gainDb: Double, val hz: Double, val q: Double) : Filter
    }

    /**
     * Um compressor, com os valores do "acompressor" do FFmpeg do Windows já passados
     * para decibéis (lá o limiar, o joelho e a compensação são lineares).
     */
    data class Compressor(
        val thresholdDb: Double,
        val ratio: Double,
        val attackMs: Double,
        val releaseMs: Double,
        val kneeDb: Double,
        val makeupDb: Double,
    ) {
        companion object {
            /** Converte os números do acompressor do FFmpeg, como estão no Windows. */
            fun ffmpeg(threshold: Double, ratio: Double, attack: Double, release: Double, knee: Double, makeup: Double) =
                Compressor(toDb(threshold), ratio, attack, release, toDb(knee), toDb(makeup))
        }
    }

    /**
     * Um preset. [key] é a chave do preset embutido (nula num personalizado); [name] é o
     * nome que a pessoa deu ao personalizado. [compressor] é o compressor do próprio
     * preset (o das rádios FM e AM, do telefone e do som automotivo). [mono] junta os dois
     * canais e [echo] põe um eco depois da curva, como os filtros extras do Windows.
     */
    data class Preset(
        val id: String,
        val key: String?,
        val name: String?,
        val preampDb: Double,
        val bandGainsDb: List<Double>,
        val filters: List<Filter> = emptyList(),
        val compressor: Compressor? = null,
        val mono: Boolean = false,
        val echo: Echo? = null,
    ) {
        val isBuiltin: Boolean get() = key != null
    }

    private fun builtin(
        key: String,
        preampDb: Double,
        gains: List<Double>,
        filters: List<Filter> = emptyList(),
        compressor: Compressor? = null,
        mono: Boolean = false,
        echo: Echo? = null,
    ) = Preset(BUILTIN_PREFIX + key, key, null, preampDb, gains, filters, compressor, mono, echo)

    /**
     * Na ordem da lista do Windows. O "8 bits" (secreto lá) fica de fora: ele é um
     * redutor de bits, e não uma curva.
     */
    val BUILTIN: List<Preset> = listOf(
        builtin(FLAT, 0.0, listOf(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
        builtin("classical", -1.0, listOf(-1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 1.5, 1.0, 0.5)),
        builtin("club", -1.5, listOf(3.0, 2.5, 1.0, 0.0, -0.5, 0.5, 2.0, 2.5, 2.0, 1.0)),
        builtin("dance", -2.0, listOf(3.5, 3.0, 1.0, -0.5, -1.0, 0.0, 2.0, 3.0, 2.5, 1.5)),
        builtin("fullbass", -2.0, listOf(4.0, 3.0, 1.5, 0.0, -1.0, -1.5, -2.0, -2.5, -2.0, -1.5)),
        builtin("fullbasstreble", -1.5, listOf(3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.5, 3.0, 2.5, 2.0)),
        builtin("fulltreble", -2.0, listOf(-2.5, -2.0, -1.5, -0.5, 0.5, 1.5, 3.0, 4.0, 3.5, 3.0)),
        builtin("headphones", -1.5, listOf(1.5, 1.0, 0.0, -0.5, 0.0, 1.0, 2.0, 2.5, 2.0, 1.5)),
        builtin("largehall", -1.0, listOf(2.0, 1.5, 0.5, -0.5, -1.0, 0.5, 1.5, 2.0, 1.5, 1.0)),
        builtin("live", -1.0, listOf(1.0, 0.5, 0.0, 0.5, 1.0, 1.5, 1.5, 1.0, 0.5, 0.0)),
        builtin("party", -2.0, listOf(3.0, 2.5, 0.5, -0.5, -1.0, 0.0, 1.0, 3.0, 2.5, 1.5)),
        builtin("pop", -1.0, listOf(1.5, 1.0, 0.0, -0.5, 0.5, 1.5, 1.0, 1.0, 0.5, 0.0)),
        builtin("reggae", -1.5, listOf(3.0, 2.5, 1.0, -0.5, -1.0, 0.0, 0.5, 1.0, 0.5, 0.0)),
        builtin("rock", -1.5, listOf(2.0, 1.0, -0.5, -1.5, -0.5, 1.5, 2.5, 2.0, 1.5, 1.0)),
        builtin("ska", -1.0, listOf(1.5, 1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 1.5, 1.0)),
        builtin("soft", -0.5, listOf(1.0, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0)),
        builtin("softrock", -1.0, listOf(1.5, 1.0, 0.5, 0.0, 0.0, 1.0, 1.5, 1.5, 1.0, 0.5)),
        builtin("techno", -2.0, listOf(4.0, 3.0, 1.0, -1.0, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5)),
        builtin(
            "fmradio", -2.0, listOf(3.0, 2.0, -1.0, -1.5, 0.0, 2.0, 3.0, 1.5, -2.0, -4.0),
            filters = listOf(Filter.HighPass(40.0), Filter.LowPass(15000.0)),
            compressor = Compressor.ffmpeg(0.089, 4.0, 5.0, 60.0, 4.0, 2.8),
        ),
        builtin(
            "fmradiowarm", -2.0, listOf(3.5, 3.0, 1.5, 0.0, -0.5, 0.5, 1.0, 0.5, -1.5, -3.0),
            filters = listOf(Filter.HighPass(30.0), Filter.LowPass(15000.0)),
            compressor = Compressor.ffmpeg(0.125, 2.5, 25.0, 250.0, 6.0, 2.0),
        ),
        builtin(
            "amradio", -2.0, listOf(-4.0, -2.0, 0.0, 2.0, 3.0, 2.0, -2.0, -4.0, -4.0, -4.0),
            filters = listOf(Filter.HighPass(150.0), Filter.HighPass(150.0), Filter.LowPass(4500.0), Filter.LowPass(4500.0)),
            compressor = Compressor.ffmpeg(0.1, 4.0, 5.0, 100.0, 4.0, 2.5),
            mono = true,
        ),
        builtin(
            "telephone", -2.0, listOf(-4.0, -4.0, -2.0, 2.0, 4.0, 2.0, -4.0, -4.0, -4.0, -4.0),
            filters = listOf(Filter.HighPass(300.0), Filter.HighPass(300.0), Filter.LowPass(3400.0), Filter.LowPass(3400.0)),
            compressor = Compressor.ffmpeg(0.1, 3.0, 5.0, 100.0, 4.0, 2.0),
            mono = true,
        ),
        builtin(
            "vinyl", -1.5, listOf(1.0, 2.0, 1.5, 0.5, 0.0, -0.5, -1.5, -3.0, -4.0, -4.0),
            filters = listOf(Filter.HighPass(40.0), Filter.LowPass(9000.0)),
        ),
        builtin(
            "neighborparty", -4.0, listOf(3.0, 2.0, 0.0, -2.0, -4.0, -4.0, -4.0, -4.0, -4.0, -4.0),
            filters = listOf(Filter.LowPass(350.0), Filter.LowPass(350.0)),
            mono = true,
            echo = Echo.NEIGHBOR_PARTY,
        ),
        builtin(
            "carsound", -3.0, listOf(4.0, 3.0, 0.0, -2.0, -1.5, 0.0, 1.0, 1.5, 1.0, 0.0),
            filters = listOf(Filter.LowShelf(8.0, 70.0, 0.8)),
            compressor = Compressor.ffmpeg(0.1, 4.0, 10.0, 150.0, 4.0, 2.0),
        ),
    )

    fun builtinPreset(key: String?): Preset? = BUILTIN.firstOrNull { it.key == key }

    /** Aceita a chave sozinha ("flat"), como as versões antigas do app guardavam. */
    fun normalizeId(id: String?): String {
        val text = id?.trim().orEmpty()
        return when {
            text.isEmpty() -> DEFAULT_PRESET_ID
            text.startsWith(CUSTOM_PREFIX) || text.startsWith(BUILTIN_PREFIX) -> text
            else -> BUILTIN_PREFIX + text
        }
    }

    /** O mesmo arredondamento do Windows: um décimo de decibel, entre −12 e +12. */
    fun clampGain(value: Double): Double {
        if (value.isNaN()) return 0.0
        return (value.coerceIn(GAIN_MIN_DB, GAIN_MAX_DB) * 10).roundToInt() / 10.0
    }

    /** Sempre 10 ganhos: os que faltam viram zero, os que sobram saem. */
    fun normalizeGains(values: List<Double>): List<Double> =
        List(BANDS_HZ.size) { index -> clampGain(values.getOrElse(index) { 0.0 }) }

    /**
     * A pré-amplificação que vale, como no Windows: ela desce ao menos metade do maior
     * reforço de banda, para dar folga sem derrubar demais o volume.
     */
    fun safePreampDb(preampDb: Double, bandGainsDb: List<Double>): Double {
        val requested = clampGain(preampDb)
        val highestBoost = bandGainsDb.fold(0.0) { acc, gain -> max(acc, gain) }
        if (highestBoost <= 0.0) return requested
        return min(requested, clampGain(-highestBoost / 2.0))
    }

    /** A largura de cada banda em oitavas, com a mesma conta do Windows. */
    fun bandWidthOctaves(index: Int): Double {
        val current = BANDS_HZ[index]
        val previous = max(1.0, if (index > 0) BANDS_HZ[index - 1] else current / sqrt(2.0))
        val next = max(current + 1.0, if (index + 1 < BANDS_HZ.size) BANDS_HZ[index + 1] else current * sqrt(2.0))
        return max(0.25, (0.5 * log2(next / previous) * 1000).roundToInt() / 1000.0)
    }

    /** Quanto a cadeia do Windows para [preset] sobe ou desce o som em [hz], em decibéis. */
    fun responseDb(preset: Preset, hz: Double): Double {
        val gains = normalizeGains(preset.bandGainsDb)
        var total = safePreampDb(preset.preampDb, gains)
        gains.forEachIndexed { index, gain ->
            if (gain != 0.0) total += peakingDb(BANDS_HZ[index], bandWidthOctaves(index), gain, hz)
        }
        preset.filters.forEach { filter ->
            total += when (filter) {
                is Filter.HighPass -> passDb(filter.hz, hz, high = true)
                is Filter.LowPass -> passDb(filter.hz, hz, high = false)
                is Filter.LowShelf -> lowShelfDb(filter.gainDb, filter.hz, filter.q, hz)
            }
        }
        return total
    }

    /**
     * Os ganhos, em milibéis, para as bandas do equalizador simples do Android (o dos
     * aparelhos antes do Android 9), dentro do que o aparelho aceita.
     */
    fun deviceLevels(preset: Preset, centersHz: List<Double>, minMillibels: Int, maxMillibels: Int): List<Int> =
        centersHz.map { center -> (responseDb(preset, center) * 100).roundToInt().coerceIn(minMillibels, maxMillibels) }

    /**
     * Os limites de cima das bandas do equalizador fino (Android 9 ou mais novo): terços de
     * oitava de 25 Hz a 20 kHz, finos o bastante para seguir a curva do Windows.
     */
    val DYNAMICS_CUTOFFS_HZ: List<Double> = (1..30).map { 20.0 * 2.0.pow(it / 3.0) }

    /** O ganho de cada banda de [DYNAMICS_CUTOFFS_HZ], pela resposta no meio dela. */
    fun dynamicsGainsDb(preset: Preset): List<Double> = DYNAMICS_CUTOFFS_HZ.mapIndexed { index, upper ->
        val lower = if (index == 0) upper / 2.0.pow(1.0 / 3.0) else DYNAMICS_CUTOFFS_HZ[index - 1]
        responseDb(preset, sqrt(lower * upper))
    }

    // --- Filtros do FFmpeg (fórmulas do "Audio EQ Cookbook", as mesmas que ele usa) ---

    private fun peakingDb(centerHz: Double, widthOctaves: Double, gainDb: Double, hz: Double): Double {
        if (centerHz >= SAMPLE_RATE / 2) return 0.0
        val a = 10.0.pow(gainDb / 40.0)
        val w0 = 2 * PI * centerHz / SAMPLE_RATE
        val alpha = sin(w0) * sinh(ln(2.0) / 2 * widthOctaves * w0 / sin(w0))
        val c = cos(w0)
        return magnitudeDb(1 + alpha * a, -2 * c, 1 - alpha * a, 1 + alpha / a, -2 * c, 1 - alpha / a, hz)
    }

    private fun passDb(cutoffHz: Double, hz: Double, high: Boolean): Double {
        if (cutoffHz >= SAMPLE_RATE / 2) return 0.0
        val w0 = 2 * PI * cutoffHz / SAMPLE_RATE
        val c = cos(w0)
        val alpha = sin(w0) / (2 * 0.707)
        return if (high) {
            magnitudeDb((1 + c) / 2, -(1 + c), (1 + c) / 2, 1 + alpha, -2 * c, 1 - alpha, hz)
        } else {
            magnitudeDb((1 - c) / 2, 1 - c, (1 - c) / 2, 1 + alpha, -2 * c, 1 - alpha, hz)
        }
    }

    private fun lowShelfDb(gainDb: Double, cornerHz: Double, q: Double, hz: Double): Double {
        val a = 10.0.pow(gainDb / 40.0)
        val w0 = 2 * PI * cornerHz / SAMPLE_RATE
        val c = cos(w0)
        val alpha = sin(w0) / (2 * q)
        val root = 2 * sqrt(a) * alpha
        return magnitudeDb(
            a * ((a + 1) - (a - 1) * c + root),
            2 * a * ((a - 1) - (a + 1) * c),
            a * ((a + 1) - (a - 1) * c - root),
            (a + 1) + (a - 1) * c + root,
            -2 * ((a - 1) + (a + 1) * c),
            (a + 1) + (a - 1) * c - root,
            hz,
        )
    }

    /** O ganho de um filtro biquad em [hz]: |H(e^jw)|, em decibéis. */
    private fun magnitudeDb(b0: Double, b1: Double, b2: Double, a0: Double, a1: Double, a2: Double, hz: Double): Double {
        val w = 2 * PI * min(hz, SAMPLE_RATE / 2 - 1) / SAMPLE_RATE
        fun power(x0: Double, x1: Double, x2: Double) =
            x0 * x0 + x1 * x1 + x2 * x2 + 2 * (x0 * x1 + x1 * x2) * cos(w) + 2 * x0 * x2 * cos(2 * w)
        val numerator = power(b0, b1, b2)
        val denominator = power(a0, a1, a2)
        if (numerator <= 0.0 || denominator <= 0.0) return -120.0
        return 10 * log10(numerator / denominator)
    }

    private fun toDb(linear: Double): Double = 20 * log10(linear)
}
