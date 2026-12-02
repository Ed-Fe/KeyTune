package io.github.edfe.keytune.core

import kotlin.math.max
import kotlin.math.roundToLong

/**
 * O abaixamento da música enquanto o locutor fala, igual ao `announcer/duck.py` do KeyTune
 * para Windows: a música desce aos poucos em [LOWER_MS], a voz fala, e ela volta aos poucos
 * em [RESTORE_MS]. As duas rampas começam e terminam devagar (smoothstep), sem degrau.
 */
object DuckCurve {
    /**
     * O Windows abaixa o volume do MPV para 65%. O volume do MPV é cúbico, então o som cai
     * para 0,65³ (cerca de -11 dB): a música segue audível por baixo da voz. O volume dos
     * players do Android é linear, por isso o valor aqui já é o cubo.
     */
    const val DUCK_GAIN = 0.65f * 0.65f * 0.65f

    /** Quanto a música leva para descer antes da voz, como `LOWER_MS` no Windows. */
    const val LOWER_MS = 900L

    /** Quanto a música leva para voltar depois da voz, como `RESTORE_MS` no Windows. */
    const val RESTORE_MS = 1_800L

    /** A curva que começa e termina devagar, com [progress] de 0 a 1. */
    fun smoothstep(progress: Double): Double {
        val x = progress.coerceIn(0.0, 1.0)
        return x * x * (3.0 - 2.0 * x)
    }

    /** O ganho depois de [elapsedMs] de uma rampa de [durationMs] que vai de [from] a [to]. */
    fun level(from: Float, to: Float, elapsedMs: Long, durationMs: Long): Float {
        if (durationMs <= 0 || elapsedMs >= durationMs) return to
        val eased = smoothstep(max(0L, elapsedMs).toDouble() / durationMs)
        return (from + (to - from) * eased).toFloat()
    }
}

/**
 * Uma rampa de ganho contada em quadros de áudio: cada quadro tem o seu ganho, então a
 * descida e a volta não têm degrau nenhum, nem dependem de um relógio na linha principal.
 * Uma rampa nova parte do ganho em que a anterior estava.
 */
class GainRamp(initial: Float = 1f) {
    /** O ganho do último quadro. */
    var gain: Float = initial
        private set

    /** Para onde a rampa vai. */
    var target: Float = initial
        private set

    private var from = initial
    private var totalFrames = 0L
    private var doneFrames = 0L

    /** Sem rampa em andamento e no ganho cheio: o som passa sem conta. */
    val isUnity: Boolean get() = doneFrames >= totalFrames && gain == 1f

    /** Vai de onde está até [to] em [durationMs], com o som a [sampleRate] quadros por segundo. */
    fun retarget(to: Float, durationMs: Long, sampleRate: Int) {
        from = gain
        target = to
        doneFrames = 0
        totalFrames = if (sampleRate > 0 && durationMs > 0) (durationMs * sampleRate / 1000.0).roundToLong() else 0
        if (totalFrames == 0L) gain = to
    }

    /** Pula para [level], sem rampa. */
    fun jumpTo(level: Float) {
        gain = level
        from = level
        target = level
        totalFrames = 0
        doneFrames = 0
    }

    /** O ganho do próximo quadro. */
    fun next(): Float {
        if (doneFrames < totalFrames) {
            doneFrames++
            gain = if (doneFrames == totalFrames) {
                target
            } else {
                val eased = DuckCurve.smoothstep(doneFrames.toDouble() / totalFrames)
                // Preso entre as duas pontas: o arredondamento não deixa a rampa voltar um fio.
                (from + (target.toDouble() - from) * eased).toFloat().coerceIn(minOf(from, target), maxOf(from, target))
            }
        }
        return gain
    }

    /** Aplica a rampa a [frames] quadros intercalados de [channels] canais em [samples]. */
    fun apply(samples: FloatArray, frames: Int, channels: Int) {
        var index = 0
        for (frame in 0 until frames) {
            val level = next()
            for (channel in 0 until channels) {
                samples[index] *= level
                index++
            }
        }
    }
}
