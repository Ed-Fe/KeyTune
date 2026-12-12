package io.github.edfe.keytune.core

import java.math.BigDecimal
import java.math.RoundingMode
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ln

/**
 * Os filtros do FFmpeg dos efeitos de som do KeyTune para Windows, com o mesmo texto, para
 * gravar uma cópia que soe como lá. O player do Android faz esses efeitos à mão
 * ([AudioEffects], [EqualizerCurves]); aqui é só o texto para o FFmpeg.
 *
 * Cada função corresponde a uma do Windows (src/player/equalizer), sem o invólucro "lavfi="
 * do MPV: [equalizer] a `build_mpv_equalizer_filter`, [effect] a `build_mpv_effect_filter`
 * (o 8D de spatial.py, o cinema de cinema.py e room.py), [normalization] a
 * `build_mpv_normalization_filter` e [compressor] a `build_mpv_compressor_filter`.
 */
object FfmpegEffectFilters {
    /** O limitador de segurança do equalizador e do compressor do Windows. */
    const val LIMITER = "alimiter=limit=0.97:attack=5:release=50:level=disabled"
    const val NORMALIZATION = "dynaudnorm=f=100:g=51:p=0.9:m=8:r=0.2"
    private const val MONO = "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1"

    /**
     * Os filtros que os presets embutidos do Windows põem antes e depois das bandas
     * ("pre_filters" e "post_filters" em models.py). Os personalizados não têm nenhum.
     */
    internal val PRESET_EXTRAS: Map<String, Pair<List<String>, List<String>>> = mapOf(
        "fmradio" to (listOf("highpass=f=40", "lowpass=f=15000") to
            listOf("acompressor=threshold=0.089:ratio=4:attack=5:release=60:knee=4:makeup=2.8")),
        "fmradiowarm" to (listOf("highpass=f=30", "lowpass=f=15000") to
            listOf("acompressor=threshold=0.125:ratio=2.5:attack=25:release=250:knee=6:makeup=2")),
        "amradio" to (listOf("highpass=f=150", "highpass=f=150", "lowpass=f=4500", "lowpass=f=4500", MONO) to
            listOf("acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5")),
        "telephone" to (listOf("highpass=f=300", "highpass=f=300", "lowpass=f=3400", "lowpass=f=3400", MONO) to
            listOf("acompressor=threshold=0.1:ratio=3:attack=5:release=100:knee=4:makeup=2")),
        "vinyl" to (listOf("highpass=f=40", "lowpass=f=9000") to emptyList()),
        "neighborparty" to (listOf("lowpass=f=350", "lowpass=f=350", MONO) to listOf("aecho=0.8:0.6:45:0.35")),
        "carsound" to (listOf("bass=g=8:f=70:w=0.8") to
            listOf("acompressor=threshold=0.1:ratio=4:attack=10:release=150:knee=4:makeup=2")),
    )

    private const val PRESET_COMPRESSOR = "acompressor="

    private val COMPRESSORS = mapOf(
        AudioDynamics.COMPRESSOR_LIGHT to "acompressor=threshold=0.178:ratio=2:attack=20:release=250:knee=6:makeup=1.6",
        AudioDynamics.COMPRESSOR_STRONG to "acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5",
        AudioDynamics.COMPRESSOR_NIGHT to "acompressor=threshold=0.016:ratio=6:attack=10:release=400:knee=8:makeup=6",
    )

    /**
     * A curva de [preset] nas 10 bandas do Windows, com a pré-amplificação segura e o limitador.
     * Sem [presetCompressor], fica de fora o compressor do próprio preset (o "acompressor" dos
     * filtros de depois), como no player do Android quando o compressor escolhido o substitui.
     */
    fun equalizer(preset: EqualizerCurves.Preset, presetCompressor: Boolean = true): String {
        val gains = EqualizerCurves.normalizeGains(preset.bandGainsDb)
        val (pre, extras) = preset.key?.let { PRESET_EXTRAS[it] } ?: (emptyList<String>() to emptyList())
        val post = if (presetCompressor) extras else extras.filterNot { it.startsWith(PRESET_COMPRESSOR) }
        val parts = buildList {
            add("volume=volume=${fixed(EqualizerCurves.safePreampDb(preset.preampDb, gains), 1)}dB")
            addAll(pre)
            EqualizerCurves.BANDS_HZ.forEachIndexed { index, hz ->
                add(
                    "equalizer=f=${fixed(hz, 1)}:t=o:w=${fixed(EqualizerCurves.bandWidthOctaves(index), 3)}:" +
                        "g=${fixed(EqualizerCurves.clampGain(gains[index]), 1)}",
                )
            }
            addAll(post)
            add(LIMITER)
        }
        return parts.joinToString(",")
    }

    /**
     * O efeito especial; vazio sem efeito. O 8D e o cinema são grafos (partes separadas por
     * ";"), que pedem -filter_complex: a primeira parte recebe o som e a última o entrega.
     */
    fun effect(effect: String?): String = when (AudioEffects.normalize(effect)) {
        AudioEffects.EIGHT_D -> eightDGraph()
        AudioEffects.CINEMA -> cinemaGraph()
        AudioEffects.CONCERT_HALL -> "aecho=0.8:0.85:60|90|130:0.35|0.25|0.15"
        else -> ""
    }

    fun isGraph(filter: String): Boolean = ';' in filter

    fun normalization(enabled: Boolean): String = if (enabled) NORMALIZATION else ""

    /** O compressor de [mode] e o limitador dele; vazio quando ele está desligado. */
    fun compressor(mode: String?): String =
        COMPRESSORS[AudioDynamics.normalizeCompressorMode(mode)]?.let { "$it,$LIMITER" }.orEmpty()

    // --- Áudio 8D (spatial.py) ---

    private const val ROTATION_HZ = 0.08
    private val CHANNEL_ANGLE = Math.toRadians(20.0)
    private const val SAMPLE_RATE = 48000
    private const val BLOCK = 512
    private const val MAX_DELAY = 15.5
    private const val TAP_SPACING = 8
    private val TAPS = -2..2
    private const val BASE_DELAY = 16
    private const val BASS_LIMIT = 160
    private const val HEADROOM_DB = 6

    /** (limite superior em Hz, dB da sombra da cabeça, dB de frente contra trás). */
    private data class Band(val limit: Int?, val shadowDb: Double, val frontDb: Double)

    private val BANDS = listOf(
        Band(750, 1.5, 0.0),
        Band(2600, 4.5, -1.5),
        Band(6500, 7.0, 4.5),
        Band(null, 9.5, 5.0),
    )
    private const val LOW_MAKEUP_DB = "1.5"
    private const val SHADOW_BALANCE = 0.6
    private const val FRONT_BALANCE = "0.4"
    private val DB = ln(10.0) / 20
    private const val ROOM_PARTITION = 2048

    private fun angle(sign: Int): String =
        "(${fixed(2 * PI * ROTATION_HZ, 6)}*if(isnan(t),0,t)${fixed(sign * CHANNEL_ANGLE, 6, plus = true)})"

    private fun earGain(side: Int, shadowDb: Double, frontDb: Double, angle: String): String =
        "exp(${fixed(side * shadowDb * DB, 5)}*sin($angle)${fixed(-SHADOW_BALANCE * shadowDb * DB, 5, plus = true)}" +
            "*pow(sin($angle),2)${fixed(frontDb * DB, 5, plus = true)}*(cos($angle)-$FRONT_BALANCE))"

    private fun volume(gain: String) = "volume=volume='$gain':eval=frame:precision=float"

    private fun letter(side: Int) = if (side < 0) "l" else "r"

    private fun eightDGraph(): String {
        val splits = (listOf(BASS_LIMIT) + BANDS.mapNotNull { it.limit }).joinToString(" ")
        val parts = mutableListOf(
            "aformat=sample_rates=$SAMPLE_RATE:channel_layouts=stereo:sample_fmts=fltp,volume=-${HEADROOM_DB}dB," +
                "asetnsamples=n=$BLOCK:p=0,asplit=2[direct][wet]",
            "[direct]channelsplit=channel_layout=stereo[s0][s1]",
        )
        val ears = mapOf(-1 to mutableListOf<String>(), 1 to mutableListOf())
        val lowTaps = TAPS.map { mutableListOf<String>() }
        listOf(-1, 1).forEachIndexed { source, sign ->
            val angle = angle(sign)
            parts += "[s$source]acrossover=split=$splits:order=4th[s${source}bass]" +
                BANDS.indices.joinToString("") { "[s${source}b$it]" }
            parts += "[s${source}bass]volume=${HEADROOM_DB}dB,adelay=${BASE_DELAY}S[bass$source]"
            ears.getValue(sign) += "[bass$source]"
            for (band in 1 until BANDS.size) {
                val (_, shadow, front) = BANDS[band]
                val name = "s${source}b$band"
                parts += "[$name]adelay=${BASE_DELAY}S,asplit=2[${name}l][${name}r]"
                for (side in listOf(-1, 1)) {
                    val letter = letter(side)
                    parts += "[$name$letter]${volume(earGain(side, shadow, front, angle))}[$name${letter}o]"
                    ears.getValue(side) += "[$name${letter}o]"
                }
            }
            parts += "[s${source}b0]asplit=${TAPS.count()}" + TAPS.positions().joinToString("") { "[s${source}t$it]" }
            TAPS.forEachIndexed { index, tap ->
                val weight = "max(0,1-abs(${fixed(MAX_DELAY / TAP_SPACING, 5)}*sin($angle)${signed(-tap)}))"
                parts += "[s${source}t$index]${volume(weight)}[s${source}w$index]"
                lowTaps[index] += "[s${source}w$index]"
            }
        }

        val lowEars = mapOf(-1 to mutableListOf<String>(), 1 to mutableListOf())
        TAPS.forEachIndexed { index, tap ->
            val shift = tap * TAP_SPACING
            parts += lowTaps[index].joinToString("") + "amix=inputs=2:normalize=0,asplit=2[k${index}l][k${index}r]"
            for (side in listOf(-1, 1)) {
                val letter = letter(side)
                parts += "[k$index$letter]adelay=${BASE_DELAY - side * shift}S[k$index${letter}o]"
                lowEars.getValue(side) += "[k$index${letter}o]"
            }
        }
        val (_, shadow, front) = BANDS[0]
        for (side in listOf(-1, 1)) {
            val letter = letter(side)
            parts += lowEars.getValue(side).joinToString("") +
                "amix=inputs=${TAPS.count()}:normalize=0,volume=${LOW_MAKEUP_DB}dB," +
                volume(earGain(side, shadow, front, angle(0))) + "[low$letter]"
            ears.getValue(side) += "[low$letter]"
        }

        parts += "[wet]pan=mono|c0=0.5*c0+0.5*c1,asplit=2[wl][wr]"
        for (side in listOf(-1, 1)) {
            val letter = letter(side)
            val angle = angle(0)
            // O nível da sala: 0,5, com mais volume atrás e um pouco mais na parede do lado oposto.
            val opposite = if (side < 0) "+0.15" else "-0.15"
            val level = "0.5*(1-0.3*cos($angle)$opposite*sin($angle))"
            parts += "[w$letter]${volume(level)}[v$letter]"
            parts += roomImpulseFilters(letter, SAMPLE_RATE, "0.9", "0.012")
            parts += "[v$letter][ir$letter]afir=dry=1:wet=1:irnorm=2:minp=$ROOM_PARTITION:maxp=8192[room$letter]"
            ears.getValue(side) += "[room$letter]"
        }
        for (side in listOf(-1, 1)) {
            val ear = ears.getValue(side)
            parts += ear.joinToString("") + "amix=inputs=${ear.size}:normalize=0,aformat=channel_layouts=mono[ear${letter(side)}]"
        }
        parts += "[earl][earr]join=inputs=2:channel_layout=stereo,$LIMITER"
        return parts.joinToString(";")
    }

    // --- Cinema imersivo (cinema.py) ---

    private fun cinemaGraph(): String {
        val parts = mutableListOf(
            "aformat=sample_rates=$SAMPLE_RATE:sample_fmts=fltp,asplit=6[screen][front][sides][rear][cross][room]",
            "[screen]pan=stereo|FL=0.79*FL+0.72*FC+0.40*LFE|FR=0.79*FR+0.72*FC+0.40*LFE[direct]",
            "[front]pan=stereo|FL=0.14*FR|FR=0.14*FL,lowpass=f=2200,adelay=0.30:all=1[front_far]",
            "[sides]pan=stereo|FL=0.80*SL|FR=0.80*SR,lowpass=f=7500[side_near]",
            "[rear]pan=stereo|FL=0.77*BL+0.42*BC|FR=0.77*BR+0.42*BC,lowpass=f=3900,adelay=2:all=1[rear_near]",
            "[cross]pan=stereo|FL=0.24*SR+0.29*BR+0.12*BC|FR=0.24*SL+0.29*BL+0.12*BC,lowpass=f=1700," +
                "adelay=0.65:all=1[surround_far]",
            "[room]pan=stereo|FL=0.46*FL-0.38*FR+0.08*FC+0.38*SL+0.42*BL+0.18*BC" +
                "|FR=0.46*FR-0.38*FL+0.08*FC+0.38*SR+0.42*BR+0.18*BC,highpass=f=170,adelay=8|12[room_send]",
        )
        for (ear in listOf("l", "r")) parts += roomImpulseFilters(ear, SAMPLE_RATE, "0.55", "0.018")
        parts += "[irl][irr]join=inputs=2:channel_layout=stereo:map=0.0-FL|1.0-FR[room_ir]"
        parts += "[room_send][room_ir]afir=irnorm=2:irlink=0:minp=512:maxp=8192,volume=0.65[reflections]"
        parts += "[direct][front_far][side_near][rear_near][surround_far][reflections]" +
            "amix=inputs=6:duration=first:normalize=0,alimiter=limit=0.95:attack=3:release=60:level=0:latency=1"
        return parts.joinToString(";")
    }

    // --- Respostas de impulso da sala (room.py) ---

    /** (filtro, decaimento, ganho, sementes esquerda e direita), com os números como o Python os escreve. */
    private data class RoomBand(val tone: String, val decay: String, val gain: String, val seeds: Pair<Int, Int>)

    private val ROOM_BANDS = listOf(
        RoomBand("highpass=f=150,lowpass=f=2500", "7.5", "1.0", 11 to 23),
        RoomBand("highpass=f=2500,lowpass=f=9000", "14.0", "0.5", 37 to 41),
    )

    private fun roomImpulseFilters(ear: String, sampleRate: Int, duration: String, onset: String): List<String> = buildList {
        ROOM_BANDS.forEachIndexed { index, band ->
            val envelope = "${band.gain}*exp(-${band.decay}*t)*min(1,t/$onset)"
            val seed = if (ear == "r") band.seeds.second else band.seeds.first
            add(
                "anoisesrc=r=$sampleRate:d=$duration:c=white:seed=$seed," +
                    "${band.tone},aeval='val(0)*$envelope':c=same[n$ear$index]",
            )
        }
        add(
            ROOM_BANDS.indices.joinToString("") { "[n$ear$it]" } +
                "amix=inputs=${ROOM_BANDS.size}:normalize=0,aformat=sample_fmts=fltp:channel_layouts=mono[ir$ear]",
        )
    }

    // --- Números como o Python os formata ---

    /**
     * [value] com [digits] casas, como o f"{value:.Nf}" do Python: arredonda o valor binário
     * exato, empate para o par, e mantém o sinal de um negativo que vira zero ("-0.0").
     * [plus] põe "+" nos positivos, como "+.Nf".
     */
    internal fun fixed(value: Double, digits: Int, plus: Boolean = false): String {
        val negative = value < 0 || (value == 0.0 && 1.0 / value < 0)
        val text = BigDecimal(abs(value)).setScale(digits, RoundingMode.HALF_EVEN).toPlainString()
        return when {
            negative -> "-$text"
            plus -> "+$text"
            else -> text
        }
    }

    private fun signed(value: Int): String = if (value < 0) value.toString() else "+$value"

    private fun IntRange.positions(): IntRange = 0 until count()
}
