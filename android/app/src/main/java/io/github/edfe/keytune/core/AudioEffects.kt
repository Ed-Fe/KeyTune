package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Os efeitos de som do Windows (equalizer/effects.py, spatial.py, cinema.py e loudness.py),
 * feitos à mão para o Android: lá eles são filtros do FFmpeg; aqui, contas sobre as
 * amostras, que o processador de áudio do player chama bloco a bloco.
 *
 * Um efeito especial de cada vez (Áudio 8D, Salão de show ou Cinema imersivo), o som mono
 * e o eco que alguns presets pedem, e a normalização de volume. A saída é sempre estéreo.
 */
object AudioEffects {
    const val NONE = "none"
    const val EIGHT_D = "8d"
    const val CONCERT_HALL = "hall"
    const val CINEMA = "cinema"
    const val DEFAULT = NONE
    val EFFECTS = listOf(NONE, EIGHT_D, CONCERT_HALL, CINEMA)

    fun normalize(effect: String?): String {
        val value = effect?.trim()?.lowercase().orEmpty()
        return if (value in EFFECTS) value else DEFAULT
    }

    /** O limitador que fecha a cadeia, a 0,97 da escala, como o do equalizador do Windows. */
    const val LIMIT = 0.97f
}

/**
 * Um eco como o aecho do FFmpeg: o som entra com [inGain], cada reflexão é o som de
 * [delaysMs] atrás vezes o decaimento dela, e a soma sai com [outGain]. As reflexões vêm
 * do som original, sem realimentar, como no aecho.
 */
data class Echo(val inGain: Double, val outGain: Double, val delaysMs: List<Double>, val decays: List<Double>) {
    companion object {
        /** O Salão de show: três reflexões que somem aos poucos. */
        val CONCERT_HALL = Echo(0.8, 0.85, listOf(60.0, 90.0, 130.0), listOf(0.35, 0.25, 0.15))

        /** O eco do preset "Festa do vizinho" (aecho=0.8:0.6:45:0.35). */
        val NEIGHBOR_PARTY = Echo(0.8, 0.6, listOf(45.0), listOf(0.35))
    }
}

/**
 * O que o processador faz agora: o efeito especial, o som mono e o eco do preset escolhido
 * e a normalização. Tudo desligado, o som passa como está.
 */
data class EffectsSetup(
    val effect: String = AudioEffects.NONE,
    val mono: Boolean = false,
    val presetEcho: Echo? = null,
    val normalize: Boolean = false,
) {
    val isIdentity: Boolean get() = effect == AudioEffects.NONE && !mono && presetEcho == null && !normalize
}

/**
 * A cadeia inteira, para um formato de entrada: [channels] canais intercalados, na ordem
 * do Android (frente esquerda, frente direita, centro, LFE, trás esquerda, trás direita,
 * lados), a [sampleRate] Hz. Sai sempre em estéreo intercalado.
 */
class EffectChain(private val sampleRate: Int, private val channels: Int, setup: EffectsSetup) {
    var setup: EffectsSetup = setup
        private set

    private var monoOn = false
    private var echo: StereoEcho? = null
    private var effect: StereoEffect? = null
    private var cinema: Cinema? = null
    private var normalizer: Normalizer? = null
    private val limiter = Limiter(sampleRate, AudioEffects.LIMIT)
    private val layout = ChannelLayout.of(channels)
    private var left = FloatArray(0)
    private var right = FloatArray(0)

    init {
        configure(setup)
    }

    /** Troca os ajustes sem perder o que não mudou (o giro do 8D, o ganho da normalização). */
    fun configure(newSetup: EffectsSetup) {
        val old = setup
        setup = newSetup
        val first = effect == null && cinema == null && echo == null && normalizer == null && !monoOn
        monoOn = newSetup.mono
        if (first || newSetup.presetEcho != old.presetEcho) echo = newSetup.presetEcho?.let { StereoEcho(sampleRate, it) }
        if (first || newSetup.effect != old.effect) {
            effect = when (newSetup.effect) {
                AudioEffects.EIGHT_D -> EightD(sampleRate)
                AudioEffects.CONCERT_HALL -> StereoEcho(sampleRate, Echo.CONCERT_HALL)
                else -> null
            }
            cinema = if (newSetup.effect == AudioEffects.CINEMA) Cinema(sampleRate) else null
        }
        if (!newSetup.normalize) normalizer = null else if (normalizer == null) normalizer = Normalizer(sampleRate)
    }

    /** Esquece o som anterior (depois de pular para outro ponto ou trocar de faixa). */
    fun reset() {
        echo?.reset()
        effect?.reset()
        cinema?.reset()
        normalizer?.reset()
        limiter.reset()
    }

    /**
     * Processa [frames] quadros de [input] (com [channels] canais) e escreve [frames]
     * quadros estéreo em [output].
     */
    fun process(input: FloatArray, frames: Int, output: FloatArray) {
        if (left.size < frames) {
            left = FloatArray(frames)
            right = FloatArray(frames)
        }
        val l = left
        val r = right
        val cinema = cinema
        // O mono e o eco do preset trabalham em estéreo: com eles, o cinema recebe o estéreo.
        val multichannelCinema = cinema != null && !monoOn && echo == null
        if (multichannelCinema) {
            cinema!!.process(input, channels, layout, frames, l, r)
        } else {
            layout.downmix(input, channels, frames, l, r)
            if (monoOn) {
                for (i in 0 until frames) {
                    val m = 0.5f * (l[i] + r[i])
                    l[i] = m
                    r[i] = m
                }
            }
            echo?.process(l, r, frames)
            cinema?.processStereo(l, r, frames)
        }
        effect?.process(l, r, frames)
        normalizer?.process(l, r, frames)
        limiter.process(l, r, frames)
        for (i in 0 until frames) {
            output[2 * i] = l[i]
            output[2 * i + 1] = r[i]
        }
    }
}

/** Onde cada canal de entrada está, para o downmix e para o cinema. */
internal class ChannelLayout private constructor(
    val fl: Int,
    val fr: Int,
    val fc: Int,
    val lfe: Int,
    val bl: Int,
    val br: Int,
    val sl: Int,
    val sr: Int,
    val bc: Int,
) {
    /** Leva para o estéreo: o centro e os de trás entram a -3 dB, e a soma é reduzida para não estourar. */
    fun downmix(input: FloatArray, channels: Int, frames: Int, left: FloatArray, right: FloatArray) {
        when (channels) {
            1 -> for (i in 0 until frames) {
                left[i] = input[i]
                right[i] = input[i]
            }
            2 -> for (i in 0 until frames) {
                left[i] = input[2 * i]
                right[i] = input[2 * i + 1]
            }
            else -> {
                val side = 0.7071f
                var scaleSum = 1f
                if (fc >= 0) scaleSum += side
                if (bl >= 0) scaleSum += side
                if (sl >= 0) scaleSum += side
                if (bc >= 0) scaleSum += side * 0.7071f
                val scale = 1f / scaleSum
                for (i in 0 until frames) {
                    val base = i * channels
                    fun at(index: Int) = if (index >= 0) input[base + index] else 0f
                    val center = side * at(fc) + side * 0.7071f * at(bc)
                    left[i] = scale * (at(fl) + center + side * at(bl) + side * at(sl))
                    right[i] = scale * (at(fr) + center + side * at(br) + side * at(sr))
                }
            }
        }
    }

    companion object {
        private const val NO = -1

        fun of(channels: Int): ChannelLayout = when (channels) {
            1 -> ChannelLayout(NO, NO, 0, NO, NO, NO, NO, NO, NO)
            2 -> ChannelLayout(0, 1, NO, NO, NO, NO, NO, NO, NO)
            3 -> ChannelLayout(0, 1, 2, NO, NO, NO, NO, NO, NO)
            4 -> ChannelLayout(0, 1, NO, NO, 2, 3, NO, NO, NO)
            5 -> ChannelLayout(0, 1, 2, NO, 3, 4, NO, NO, NO)
            6 -> ChannelLayout(0, 1, 2, 3, 4, 5, NO, NO, NO)
            7 -> ChannelLayout(0, 1, 2, 3, 4, 5, NO, NO, 6)
            else -> ChannelLayout(0, 1, 2, 3, 4, 5, 6, 7, NO)
        }
    }
}

/** Um efeito que recebe e devolve estéreo, no lugar. */
internal interface StereoEffect {
    fun process(left: FloatArray, right: FloatArray, frames: Int)

    fun reset()
}

/** Um filtro biquad (RBJ), um canal. */
internal class Biquad private constructor(
    private val b0: Float,
    private val b1: Float,
    private val b2: Float,
    private val a1: Float,
    private val a2: Float,
) {
    private var z1 = 0f
    private var z2 = 0f

    fun next(x: Float): Float {
        val y = b0 * x + z1
        z1 = b1 * x - a1 * y + z2
        z2 = b2 * x - a2 * y
        return y
    }

    fun reset() {
        z1 = 0f
        z2 = 0f
    }

    companion object {
        private const val BUTTERWORTH_Q = 0.70710678

        fun lowPass(sampleRate: Int, hz: Double, q: Double = BUTTERWORTH_Q): Biquad {
            val w0 = 2 * PI * min(hz, sampleRate * 0.45) / sampleRate
            val c = cos(w0)
            val alpha = sin(w0) / (2 * q)
            val a0 = 1 + alpha
            return Biquad(((1 - c) / 2 / a0).toFloat(), ((1 - c) / a0).toFloat(), ((1 - c) / 2 / a0).toFloat(), (-2 * c / a0).toFloat(), ((1 - alpha) / a0).toFloat())
        }

        fun highPass(sampleRate: Int, hz: Double, q: Double = BUTTERWORTH_Q): Biquad {
            val w0 = 2 * PI * min(hz, sampleRate * 0.45) / sampleRate
            val c = cos(w0)
            val alpha = sin(w0) / (2 * q)
            val a0 = 1 + alpha
            return Biquad(((1 + c) / 2 / a0).toFloat(), (-(1 + c) / a0).toFloat(), ((1 + c) / 2 / a0).toFloat(), (-2 * c / a0).toFloat(), ((1 - alpha) / a0).toFloat())
        }
    }
}

/** Divide o som em dois numa frequência, com dois Butterworth em série (Linkwitz-Riley de 4ª ordem). */
internal class Crossover(sampleRate: Int, hz: Double) {
    private val low1 = Biquad.lowPass(sampleRate, hz)
    private val low2 = Biquad.lowPass(sampleRate, hz)
    private val high1 = Biquad.highPass(sampleRate, hz)
    private val high2 = Biquad.highPass(sampleRate, hz)
    var high = 0f
        private set

    /** Devolve a parte de baixo de [x]; a de cima fica em [high]. */
    fun split(x: Float): Float {
        high = high2.next(high1.next(x))
        return low2.next(low1.next(x))
    }

    fun reset() {
        low1.reset()
        low2.reset()
        high1.reset()
        high2.reset()
    }
}

/** Uma linha de atraso, com leitura fracionária (interpolação linear). */
internal class DelayLine(capacity: Int) {
    private val buffer = FloatArray(Integer.highestOneBit(max(2, capacity) * 2 - 1).coerceAtLeast(2))
    private val mask = buffer.size - 1
    private var position = 0

    fun push(x: Float) {
        position = (position + 1) and mask
        buffer[position] = x
    }

    /** O valor de [delay] amostras atrás; 0 é o último que entrou. */
    fun read(delay: Int): Float = buffer[(position - delay) and mask]

    fun readFraction(delay: Float): Float {
        val whole = delay.toInt()
        val fraction = delay - whole
        val a = buffer[(position - whole) and mask]
        val b = buffer[(position - whole - 1) and mask]
        return a + (b - a) * fraction
    }

    fun reset() = buffer.fill(0f)
}

/** O eco do [Echo], igual nos dois canais. */
internal class StereoEcho(sampleRate: Int, private val echo: Echo) : StereoEffect {
    private val delays = echo.delaysMs.map { (it * sampleRate / 1000.0).roundToInt().coerceAtLeast(1) }
    private val decays = echo.decays.map { it.toFloat() }.toFloatArray()
    private val inGain = echo.inGain.toFloat()
    private val outGain = echo.outGain.toFloat()
    private val lines = Array(2) { DelayLine(delays.max() + 1) }

    override fun process(left: FloatArray, right: FloatArray, frames: Int) {
        for (i in 0 until frames) {
            left[i] = processOne(lines[0], left[i])
            right[i] = processOne(lines[1], right[i])
        }
    }

    private fun processOne(line: DelayLine, x: Float): Float {
        line.push(x)
        var sum = x * inGain
        for (k in delays.indices) sum += line.read(delays[k]) * decays[k]
        return sum * outGain
    }

    override fun reset() = lines.forEach { it.reset() }
}

/**
 * A reverberação de uma sala, num ouvido: no Windows, um ruído que some aos poucos
 * (room.py); aqui, uma rede de oito linhas de atraso que se realimentam, com os graves
 * sumindo em [seconds] e os agudos na metade disso, como lá. A energia da resposta é 1,
 * como o irnorm=2 do FFmpeg, então o volume da sala é só o de quem a chama.
 */
internal class Room(private val sampleRate: Int, seconds: Double, seed: Int) {
    private val lengths: IntArray
    private val lines: Array<DelayLine>
    private val feedback: FloatArray
    private val damping: Float
    private val dampState = FloatArray(LINES)
    private val outs = FloatArray(LINES)
    private val inputHigh = Biquad.highPass(sampleRate, 150.0)
    private val inputLow = Biquad.lowPass(sampleRate, 9000.0)
    private val outputSigns = FloatArray(LINES) { if ((it + seed) % 3 == 0) -1f else 1f }
    private var scale = 1f

    init {
        val base = if (seed % 2 == 0) BASE_MS_A else BASE_MS_B
        lengths = IntArray(LINES) { (base[it] * sampleRate / 1000.0).roundToInt().coerceAtLeast(1) }
        lines = Array(LINES) { DelayLine(lengths[it] + 1) }
        // Os graves somem com exp(-7,5 t) e os agudos com exp(-14 t) numa sala de 0,9 s (room.py).
        val lowRate = DECAY_LOW * DEFAULT_SECONDS / seconds
        val highRate = DECAY_HIGH * DEFAULT_SECONDS / seconds
        feedback = FloatArray(LINES) { exp(-lowRate * lengths[it] / sampleRate).toFloat() }
        val ratio = exp(-(highRate - lowRate) * lengths.average() / sampleRate)
        damping = onePoleFor(ratio, 2 * PI * DAMPING_HZ / sampleRate).toFloat()
        // A escala sai do próprio impulso: a resposta fica com energia 1.
        val energy = impulseEnergy()
        scale = if (energy > 0) (1.0 / sqrt(energy)).toFloat() else 1f
        reset()
    }

    fun next(x: Float): Float {
        val input = inputLow.next(inputHigh.next(x))
        var sum = 0f
        var total = 0f
        for (k in 0 until LINES) {
            val out = lines[k].read(lengths[k] - 1)
            outs[k] = out
            sum += out * outputSigns[k]
            total += out
        }
        // Matriz de Householder: cada linha recebe a própria saída menos o dobro da média, o que mantém a energia.
        val mix = total * (2f / LINES)
        for (k in 0 until LINES) {
            val back = (outs[k] - mix) * feedback[k]
            dampState[k] = back + damping * (dampState[k] - back)
            lines[k].push(input + dampState[k])
        }
        return sum * scale
    }

    fun reset() {
        lines.forEach { it.reset() }
        dampState.fill(0f)
        inputHigh.reset()
        inputLow.reset()
    }

    private fun impulseEnergy(): Double {
        reset()
        var energy = 0.0
        val count = sampleRate * 2
        for (i in 0 until count) {
            val y = next(if (i == 0) 1f else 0f).toDouble()
            energy += y * y
        }
        return energy
    }

    companion object {
        private const val LINES = 8
        private const val DEFAULT_SECONDS = 0.9
        private const val DECAY_LOW = 7.5
        private const val DECAY_HIGH = 14.0
        private const val DAMPING_HZ = 5000.0
        private val BASE_MS_A = doubleArrayOf(11.3, 14.9, 17.3, 20.9, 24.1, 27.7, 31.1, 35.3)
        private val BASE_MS_B = doubleArrayOf(12.1, 13.7, 18.7, 19.9, 25.3, 26.9, 32.3, 34.1)

        /** O coeficiente de um passa-baixa de um polo com ganho [ratio] no ângulo [w] e 1 no grave. */
        internal fun onePoleFor(ratio: Double, w: Double): Double {
            if (ratio >= 0.9999) return 0.0
            val r2 = ratio * ratio
            val a = 1 - r2
            val b = 1 - r2 * cos(w)
            return ((b - sqrt(max(0.0, b * b - a * a))) / a).coerceIn(0.0, 0.99)
        }
    }
}

/**
 * O Áudio 8D (spatial.py): os dois canais giram juntos em torno da cabeça, a 40 graus um
 * do outro, uma volta a cada 12,5 s. Cada ouvido recebe de cada canal um ganho por faixa
 * de frequência (a sombra da cabeça e a orelha), os médios graves chegam com atraso entre
 * os ouvidos, o grave passa parado, e uma sala soa mais quando a música está atrás.
 */
internal class EightD(private val sampleRate: Int) : StereoEffect {
    private val scale = sampleRate / 48000.0
    private val block = (BLOCK * scale).roundToInt().coerceAtLeast(1)
    private val maxDelay = (MAX_DELAY * scale).toFloat()
    private val baseDelay = (BASE_DELAY * scale).roundToInt().coerceAtLeast(1)
    private val crossovers = Array(2) { arrayOf(160.0, 750.0, 2600.0, 6500.0).map { Crossover(sampleRate, it) } }
    private val lowLines = Array(2) { DelayLine(2 * baseDelay + 4) }
    private val highLines = Array(2) { DelayLine(baseDelay + 2) }
    private val rooms = arrayOf(Room(sampleRate, ROOM_SECONDS, 0), Room(sampleRate, ROOM_SECONDS, 1))

    // Ganhos do bloco: [ouvido][canal][faixa 1..3], atraso de cada canal, médios graves e sala de cada ouvido.
    private val gains = Array(2) { Array(2) { FloatArray(3) } }
    private val itd = FloatArray(2)
    private val lowGain = FloatArray(2)
    private val roomGain = FloatArray(2)
    private var sample = 0L
    private val bands = FloatArray(4)
    private val pair = FloatArray(2)

    override fun process(left: FloatArray, right: FloatArray, frames: Int) {
        val headroom = HEADROOM
        val bassGain = 1f / HEADROOM
        for (i in 0 until frames) {
            if (sample % block == 0L) updateGains(sample.toDouble() / sampleRate)
            sample++
            val inputs = pair
            inputs[0] = left[i] * headroom
            inputs[1] = right[i] * headroom
            var earL = 0f
            var earR = 0f
            for (source in 0..1) {
                var rest = inputs[source]
                val split = crossovers[source]
                val bass = split[0].split(rest)
                rest = split[0].high
                for (band in 0..2) {
                    bands[band] = split[band + 1].split(rest)
                    rest = split[band + 1].high
                }
                bands[3] = rest
                // O grave fica parado, cada um no seu lado.
                if (source == 0) earL += bass * bassGain else earR += bass * bassGain
                lowLines[source].push(bands[0])
                for (band in 1..3) {
                    earL += bands[band] * gains[0][source][band - 1]
                    earR += bands[band] * gains[1][source][band - 1]
                }
            }
            highLines[0].push(earL)
            highLines[1].push(earR)
            var lowL = 0f
            var lowR = 0f
            for (source in 0..1) {
                // O ouvido do lado oposto à fonte ouve depois.
                lowL += lowLines[source].readFraction(baseDelay + itd[source])
                lowR += lowLines[source].readFraction(baseDelay - itd[source])
            }
            val mono = 0.5f * (inputs[0] + inputs[1])
            left[i] = highLines[0].read(baseDelay) + lowL * lowGain[0] + rooms[0].next(mono * roomGain[0])
            right[i] = highLines[1].read(baseDelay) + lowR * lowGain[1] + rooms[1].next(mono * roomGain[1])
        }
    }

    private fun updateGains(seconds: Double) {
        val turn = 2 * PI * ROTATION_HZ * seconds
        for (source in 0..1) {
            val angle = turn + (if (source == 0) -CHANNEL_ANGLE else CHANNEL_ANGLE)
            itd[source] = (maxDelay * sin(angle)).toFloat()
            for (ear in 0..1) {
                val side = if (ear == 0) -1 else 1
                for (band in 1..3) gains[ear][source][band - 1] = earGain(side, SHADOWS[band], FRONTS[band], angle).toFloat()
            }
        }
        val makeup = 10.0.pow(LOW_MAKEUP_DB / 20)
        for (ear in 0..1) {
            val side = if (ear == 0) -1 else 1
            lowGain[ear] = (makeup * earGain(side, SHADOWS[0], FRONTS[0], turn)).toFloat()
            roomGain[ear] = (ROOM_LEVEL * (1 - ROOM_REAR * cos(turn) - side * ROOM_OPPOSITE * sin(turn))).toFloat()
        }
    }

    override fun reset() {
        crossovers.forEach { list -> list.forEach { it.reset() } }
        lowLines.forEach { it.reset() }
        highLines.forEach { it.reset() }
        rooms.forEach { it.reset() }
        sample = 0
    }

    companion object {
        const val ROTATION_HZ = 0.08
        private val CHANNEL_ANGLE = 20 * PI / 180
        private const val BLOCK = 512
        private const val MAX_DELAY = 15.5
        private const val BASE_DELAY = 16
        private const val HEADROOM = 0.5011872f // -6 dB
        private val SHADOWS = doubleArrayOf(1.5, 4.5, 7.0, 9.5)
        private val FRONTS = doubleArrayOf(0.0, -1.5, 4.5, 5.0)
        private const val LOW_MAKEUP_DB = 1.5
        private const val SHADOW_BALANCE = 0.6
        private const val FRONT_BALANCE = 0.4
        private val DB = ln(10.0) / 20
        private const val ROOM_LEVEL = 0.5
        private const val ROOM_REAR = 0.3
        private const val ROOM_OPPOSITE = 0.15
        private const val ROOM_SECONDS = 0.9

        /** O ganho no ouvido [side] (-1 esquerdo, 1 direito) de uma fonte em [angle]. */
        internal fun earGain(side: Int, shadowDb: Double, frontDb: Double, angle: Double): Double {
            val s = sin(angle)
            return exp(side * shadowDb * DB * s - SHADOW_BALANCE * shadowDb * DB * s * s + frontDb * DB * (cos(angle) - FRONT_BALANCE))
        }
    }
}

/**
 * O Cinema imersivo (cinema.py): cada canal do filme chega aos fones de onde estaria numa
 * sala, o diálogo à frente, os de trás abafados e atrasados, e uma sala pequena em volta.
 */
internal class Cinema(private val sampleRate: Int) {
    private val frontFar = Array(2) { Biquad.lowPass(sampleRate, 2200.0) }
    private val sideNear = Array(2) { Biquad.lowPass(sampleRate, 7500.0) }
    private val rearNear = Array(2) { Biquad.lowPass(sampleRate, 3900.0) }
    private val surroundFar = Array(2) { Biquad.lowPass(sampleRate, 1700.0) }
    private val roomHigh = Array(2) { Biquad.highPass(sampleRate, 170.0) }
    private val frontDelay = samples(0.30)
    private val rearDelay = samples(2.0)
    private val surroundDelay = samples(0.65)
    private val roomDelays = intArrayOf(samples(8.0), samples(12.0))
    private val frontLines = Array(2) { DelayLine(frontDelay + 2) }
    private val rearLines = Array(2) { DelayLine(rearDelay + 2) }
    private val surroundLines = Array(2) { DelayLine(surroundDelay + 2) }
    private val roomLines = Array(2) { DelayLine(roomDelays[it] + 2) }
    private val rooms = arrayOf(Room(sampleRate, ROOM_SECONDS, 2), Room(sampleRate, ROOM_SECONDS, 3))
    private val limiter = Limiter(sampleRate, 0.95f)
    private val stereo = FloatArray(2)

    private fun samples(ms: Double) = (ms * sampleRate / 1000.0).roundToInt().coerceAtLeast(1)

    fun process(input: FloatArray, channels: Int, layout: ChannelLayout, frames: Int, left: FloatArray, right: FloatArray) {
        for (i in 0 until frames) {
            val base = i * channels
            fun at(index: Int) = if (index >= 0) input[base + index] else 0f
            mix(at(layout.fl), at(layout.fr), at(layout.fc), at(layout.lfe), at(layout.bl), at(layout.br), at(layout.sl), at(layout.sr), at(layout.bc))
            left[i] = stereo[0]
            right[i] = stereo[1]
        }
        limiter.process(left, right, frames)
    }

    fun processStereo(left: FloatArray, right: FloatArray, frames: Int) {
        for (i in 0 until frames) {
            mix(left[i], right[i], 0f, 0f, 0f, 0f, 0f, 0f, 0f)
            left[i] = stereo[0]
            right[i] = stereo[1]
        }
        limiter.process(left, right, frames)
    }

    private fun mix(fl: Float, fr: Float, fc: Float, lfe: Float, bl: Float, br: Float, sl: Float, sr: Float, bc: Float) {
        for (ear in 0..1) {
            val near = if (ear == 0) fl else fr
            val far = if (ear == 0) fr else fl
            val sideNearIn = if (ear == 0) sl else sr
            val sideFarIn = if (ear == 0) sr else sl
            val backNear = if (ear == 0) bl else br
            val backFar = if (ear == 0) br else bl
            val direct = 0.79f * near + 0.72f * fc + 0.40f * lfe
            frontLines[ear].push(frontFar[ear].next(0.14f * far))
            val side = sideNear[ear].next(0.80f * sideNearIn)
            rearLines[ear].push(rearNear[ear].next(0.77f * backNear + 0.42f * bc))
            surroundLines[ear].push(surroundFar[ear].next(0.24f * sideFarIn + 0.29f * backFar + 0.12f * bc))
            val send = 0.46f * near - 0.38f * far + 0.08f * fc + 0.38f * sideNearIn + 0.42f * backNear + 0.18f * bc
            roomLines[ear].push(roomHigh[ear].next(send))
            val reflections = rooms[ear].next(roomLines[ear].read(roomDelays[ear])) * ROOM_VOLUME
            stereo[ear] = direct + frontLines[ear].read(frontDelay) + side + rearLines[ear].read(rearDelay) +
                surroundLines[ear].read(surroundDelay) + reflections
        }
    }

    fun reset() {
        listOf(frontFar, sideNear, rearNear, surroundFar, roomHigh).forEach { filters -> filters.forEach { it.reset() } }
        listOf(frontLines, rearLines, surroundLines, roomLines).forEach { lines -> lines.forEach { it.reset() } }
        rooms.forEach { it.reset() }
        limiter.reset()
    }

    private companion object {
        const val ROOM_SECONDS = 0.55
        const val ROOM_VOLUME = 0.65f
    }
}

/**
 * A normalização de volume (loudness.py, o dynaudnorm f=100 g=51 p=0.9 m=8 r=0.2): mede o
 * som em trechos de 100 ms e leva cada um para picos abaixo de 90% e volume médio perto de
 * -14 dBFS, com no máximo 8 vezes de ganho. O ganho sobe devagar (uns 5 s, para não
 * "bombear") e desce logo. Sem o olhar à frente do Windows, o limitador do fim segura um
 * pico que chegue antes de o ganho descer; e, no começo de cada mídia, o ganho acha o
 * volume certo em menos de um segundo.
 */
internal class Normalizer(sampleRate: Int) {
    private val frame = (sampleRate / 10).coerceAtLeast(1)
    private var count = 0
    private var sumSquares = 0.0
    private var peak = 0f
    private var gain = 1f
    private var startGain = 1f
    private var framesSeen = 0
    private var silentFrames = 0
    val currentGain: Float get() = gain

    fun process(left: FloatArray, right: FloatArray, frames: Int) {
        for (i in 0 until frames) {
            val l = left[i]
            val r = right[i]
            sumSquares += (l * l + r * r) * 0.5
            val level = max(abs(l), abs(r))
            if (level > peak) peak = level
            // O ganho anda em linha reta de um trecho ao outro, sem degraus.
            val applied = startGain + (gain - startGain) * (count.toFloat() / frame)
            left[i] = l * applied
            right[i] = r * applied
            count++
            if (count == frame) endFrame()
        }
    }

    private fun endFrame() {
        val rms = sqrt(sumSquares / frame)
        startGain = gain
        if (rms < SILENCE_RMS) {
            // No silêncio o ganho fica onde está: subir ali só levantaria o chiado.
            silentFrames++
        } else {
            silentFrames = 0
            val target = min(min(PEAK / max(peak, 1e-6f), (RMS / rms).toFloat()), MAX_GAIN)
            gain = when {
                framesSeen < SETTLE_FRAMES -> target
                target < gain -> target
                else -> gain * (target / gain).pow(1f / RISE_FRAMES)
            }
            framesSeen++
        }
        count = 0
        sumSquares = 0.0
        peak = 0f
    }

    fun reset() {
        count = 0
        sumSquares = 0.0
        peak = 0f
        gain = 1f
        startGain = 1f
        framesSeen = 0
        silentFrames = 0
    }

    private companion object {
        const val PEAK = 0.9f
        const val RMS = 0.2
        const val MAX_GAIN = 8f
        const val SILENCE_RMS = 1e-4
        const val SETTLE_FRAMES = 8
        const val RISE_FRAMES = 25f
    }
}

/**
 * Um limitador de pico, os dois canais juntos: o ganho desce na hora quando um pico passa
 * de [limit] e volta em uns 50 ms. Nada passa de [limit].
 */
internal class Limiter(sampleRate: Int, private val limit: Float) {
    private val release = exp(-1.0 / (0.05 * sampleRate)).toFloat()
    private var envelope = 0f

    fun process(left: FloatArray, right: FloatArray, frames: Int) {
        for (i in 0 until frames) {
            val level = max(abs(left[i]), abs(right[i]))
            envelope = if (level > envelope) level else level + release * (envelope - level)
            if (envelope > limit) {
                val g = limit / envelope
                left[i] = (left[i] * g).coerceIn(-limit, limit)
                right[i] = (right[i] * g).coerceIn(-limit, limit)
            }
        }
    }

    fun reset() {
        envelope = 0f
    }
}
