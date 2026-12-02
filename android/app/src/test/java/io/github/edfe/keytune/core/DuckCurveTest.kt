package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class DuckCurveTest {
    private val rate = 44_100

    /** O ganho de cada quadro durante [durationMs] de som, a partir de [ramp]. */
    private fun run(ramp: GainRamp, durationMs: Long): FloatArray =
        FloatArray((durationMs * rate / 1000).toInt()) { ramp.next() }

    @Test
    fun duckLevelMatchesWindows() {
        // O Windows abaixa o volume cúbico do MPV para 65%: 0,65³, cerca de -11 dB.
        assertEquals(0.2746f, DuckCurve.DUCK_GAIN, 1e-4f)
        val db = 20 * kotlin.math.log10(DuckCurve.DUCK_GAIN.toDouble())
        assertEquals(-11.2, db, 0.1)
    }

    @Test
    fun lowersSmoothlyOverNineHundredMilliseconds() {
        val ramp = GainRamp()
        ramp.retarget(DuckCurve.DUCK_GAIN, DuckCurve.LOWER_MS, rate)
        val gains = run(ramp, DuckCurve.LOWER_MS)
        // O primeiro quadro ainda está praticamente no volume cheio: nada de queda brusca.
        assertTrue(gains.first() > 0.999f)
        // No meio, metade do caminho (a smoothstep é simétrica).
        val middle = gains[gains.size / 2]
        assertEquals(1f - (1f - DuckCurve.DUCK_GAIN) / 2, middle, 1e-3f)
        // Com um quarto do tempo, a música desceu bem menos de um quarto: começa devagar.
        val quarter = gains[gains.size / 4]
        assertTrue(1f - quarter < (1f - DuckCurve.DUCK_GAIN) * 0.25f)
        // Chega exatamente ao nível do locutor e fica nele.
        assertEquals(DuckCurve.DUCK_GAIN, gains.last(), 0f)
        assertEquals(DuckCurve.DUCK_GAIN, ramp.next(), 0f)
        // Sempre descendo, sem degrau: entre um quadro e o próximo, nunca mais de 0,01%.
        var largestStep = 0f
        for (i in 1 until gains.size) {
            assertTrue(gains[i] <= gains[i - 1])
            largestStep = maxOf(largestStep, abs(gains[i] - gains[i - 1]))
        }
        assertTrue("degrau de $largestStep", largestStep < 1e-4f)
    }

    @Test
    fun restoresSmoothlyOverEighteenHundredMilliseconds() {
        val ramp = GainRamp()
        ramp.jumpTo(DuckCurve.DUCK_GAIN)
        ramp.retarget(1f, DuckCurve.RESTORE_MS, rate)
        val gains = run(ramp, DuckCurve.RESTORE_MS)
        // Ao longo de 1,8 s, não volta de uma vez: com meio segundo ainda está bem abaixo.
        val halfSecond = gains[rate / 2]
        assertTrue(halfSecond < 0.6f)
        for (i in 1 until gains.size) assertTrue(gains[i] >= gains[i - 1])
        assertEquals(1f, gains.last(), 0f)
        assertTrue(ramp.isUnity)
    }

    @Test
    fun aNewRampStartsWhereTheOldOneWas() {
        val ramp = GainRamp()
        ramp.retarget(DuckCurve.DUCK_GAIN, DuckCurve.LOWER_MS, rate)
        run(ramp, DuckCurve.LOWER_MS / 3)
        val before = ramp.gain
        // A voz parou no meio da descida: a volta parte daí, sem pular para lugar nenhum.
        ramp.retarget(1f, DuckCurve.RESTORE_MS, rate)
        val first = ramp.next()
        assertTrue(abs(first - before) < 1e-4f)
        assertTrue(first < 1f)
    }

    @Test
    fun appliesThePerFrameGainToEveryChannel() {
        val ramp = GainRamp()
        ramp.jumpTo(0.5f)
        val samples = floatArrayOf(1f, -1f, 0.5f, -0.5f)
        ramp.apply(samples, frames = 2, channels = 2)
        assertEquals(listOf(0.5f, -0.5f, 0.25f, -0.25f), samples.toList())
        assertTrue(!ramp.isUnity)
    }

    @Test
    fun levelFollowsTheClock() {
        assertEquals(1f, DuckCurve.level(1f, 0.2f, 0, 1000), 0f)
        assertEquals(0.6f, DuckCurve.level(1f, 0.2f, 500, 1000), 1e-6f)
        assertEquals(0.2f, DuckCurve.level(1f, 0.2f, 5000, 1000), 0f)
        assertEquals(0.2f, DuckCurve.level(1f, 0.2f, 0, 0), 0f)
    }
}
