package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.EqualizerCurves.Compressor
import java.util.Locale
import kotlin.math.log10
import kotlin.math.min

/**
 * O compressor e o ReplayGain do KeyTune para Windows (src/player/equalizer/dynamics.py
 * e src/player/replaygain.py), com os mesmos modos, nomes guardados e padrões.
 */
object AudioDynamics {
    const val COMPRESSOR_OFF = "off"
    const val COMPRESSOR_LIGHT = "light"
    const val COMPRESSOR_STRONG = "strong"
    const val COMPRESSOR_NIGHT = "night"
    val COMPRESSOR_MODES = listOf(COMPRESSOR_OFF, COMPRESSOR_LIGHT, COMPRESSOR_STRONG, COMPRESSOR_NIGHT)

    /** Os valores do acompressor do Windows para cada modo. */
    private val COMPRESSORS = mapOf(
        COMPRESSOR_LIGHT to Compressor.ffmpeg(0.178, 2.0, 20.0, 250.0, 6.0, 1.6),
        COMPRESSOR_STRONG to Compressor.ffmpeg(0.1, 4.0, 5.0, 100.0, 4.0, 2.5),
        COMPRESSOR_NIGHT to Compressor.ffmpeg(0.016, 6.0, 10.0, 400.0, 8.0, 6.0),
    )

    fun normalizeCompressorMode(mode: String?): String =
        mode?.trim()?.lowercase(Locale.ROOT)?.takeIf { it in COMPRESSOR_MODES } ?: COMPRESSOR_OFF

    fun compressor(mode: String?): Compressor? = COMPRESSORS[normalizeCompressorMode(mode)]

    const val REPLAYGAIN_OFF = "off"
    const val REPLAYGAIN_TRACK = "track"
    const val REPLAYGAIN_ALBUM = "album"
    val REPLAYGAIN_MODES = listOf(REPLAYGAIN_OFF, REPLAYGAIN_TRACK, REPLAYGAIN_ALBUM)

    fun normalizeReplayGainMode(mode: String?): String =
        mode?.trim()?.lowercase(Locale.ROOT)?.takeIf { it in REPLAYGAIN_MODES } ?: REPLAYGAIN_OFF

    /** O ReplayGain gravado nas tags de um arquivo; nulo no que não veio. */
    data class ReplayGainTags(
        val trackGainDb: Double? = null,
        val trackPeak: Double? = null,
        val albumGainDb: Double? = null,
        val albumPeak: Double? = null,
    ) {
        val isEmpty: Boolean get() = trackGainDb == null && albumGainDb == null
    }

    private val NUMBER = Regex("""[-+]?\d+(?:[.,]\d+)?""")

    /**
     * Lê as tags de ReplayGain de pares (nome, valor), como vêm do ID3 (TXXX), dos
     * comentários Vorbis (FLAC, Ogg, Opus) e das tags livres do MP4. No Opus, as tags
     * R128 valem com o ajuste de +5 dB que o MPV usa, para ficarem na mesma referência.
     */
    fun replayGainTags(pairs: List<Pair<String, String>>): ReplayGainTags {
        var tags = ReplayGainTags()
        for ((rawName, rawValue) in pairs) {
            val name = rawName.trim().uppercase(Locale.ROOT)
            val number = NUMBER.find(rawValue)?.value?.replace(',', '.')?.toDoubleOrNull() ?: continue
            tags = when (name) {
                "REPLAYGAIN_TRACK_GAIN" -> tags.copy(trackGainDb = number)
                "REPLAYGAIN_TRACK_PEAK" -> tags.copy(trackPeak = number)
                "REPLAYGAIN_ALBUM_GAIN" -> tags.copy(albumGainDb = number)
                "REPLAYGAIN_ALBUM_PEAK" -> tags.copy(albumPeak = number)
                "R128_TRACK_GAIN" -> if (tags.trackGainDb == null) tags.copy(trackGainDb = number / 256 + 5) else tags
                "R128_ALBUM_GAIN" -> if (tags.albumGainDb == null) tags.copy(albumGainDb = number / 256 + 5) else tags
                else -> tags
            }
        }
        return tags
    }

    /**
     * O ganho para [mode], como o MPV faz no Windows: sem o ganho da faixa, nada muda
     * (o do álbum sozinho não basta); por álbum, sem o ganho do álbum, vale o da faixa.
     * Com o pico gravado, o ganho para antes de o som estourar.
     */
    fun replayGainDb(tags: ReplayGainTags?, mode: String?): Double? {
        val normalized = normalizeReplayGainMode(mode)
        if (tags == null || normalized == REPLAYGAIN_OFF) return null
        val trackGain = tags.trackGainDb ?: return null
        val useAlbum = normalized == REPLAYGAIN_ALBUM && tags.albumGainDb != null
        val gain = if (useAlbum) tags.albumGainDb!! else trackGain
        val peak = if (useAlbum) tags.albumPeak ?: tags.trackPeak else tags.trackPeak
        if (peak == null || peak <= 0.0) return gain
        return min(gain, -20 * log10(peak))
    }
}
