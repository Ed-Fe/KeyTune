package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin
import kotlin.math.sqrt

class AudioEffectsTest {
    private val rate = 48000

    private fun sine(frames: Int, channels: Int, amplitude: Float, hz: Double = 440.0): FloatArray =
        FloatArray(frames * channels) { index ->
            val frame = index / channels
            (amplitude * sin(2 * PI * hz * frame / rate)).toFloat()
        }

    private fun run(chain: EffectChain, input: FloatArray, channels: Int): FloatArray {
        val frames = input.size / channels
        val output = FloatArray(frames * 2)
        // Em blocos, como o player entrega.
        var done = 0
        while (done < frames) {
            val count = minOf(1024, frames - done)
            val part = input.copyOfRange(done * channels, (done + count) * channels)
            val out = FloatArray(count * 2)
            chain.process(part, count, out)
            out.copyInto(output, done * 2)
            done += count
        }
        return output
    }

    private fun peak(values: FloatArray, from: Int = 0): Float = values.drop(from).maxOf { abs(it) }

    private fun rms(values: FloatArray, from: Int = 0): Double {
        val part = values.drop(from)
        return sqrt(part.sumOf { it.toDouble() * it } / part.size)
    }

    @Test
    fun `normalize keeps known effects and falls back to none`() {
        assertEquals("8d", AudioEffects.normalize(" 8D "))
        assertEquals("hall", AudioEffects.normalize("hall"))
        assertEquals("none", AudioEffects.normalize("loud"))
        assertEquals("none", AudioEffects.normalize(null))
    }

    @Test
    fun `nothing on passes stereo through and doubles mono`() {
        val stereo = sine(4800, 2, 0.5f)
        assertEquals(stereo.toList(), run(EffectChain(rate, 2, EffectsSetup()), stereo, 2).toList())
        val mono = sine(4800, 1, 0.5f)
        val out = run(EffectChain(rate, 1, EffectsSetup()), mono, 1)
        for (i in mono.indices) {
            assertEquals(mono[i], out[2 * i], 0f)
            assertEquals(mono[i], out[2 * i + 1], 0f)
        }
    }

    @Test
    fun `surround is folded to stereo without clipping`() {
        val input = FloatArray(6 * 1000) { 0.9f }
        val out = run(EffectChain(rate, 6, EffectsSetup()), input, 6)
        assertTrue(peak(out) <= AudioEffects.LIMIT + 1e-6f)
        assertTrue(out[0] > 0.5f)
    }

    @Test
    fun `mono mixes both channels`() {
        val input = FloatArray(2 * 100) { if (it % 2 == 0) 0.4f else 0f }
        val out = run(EffectChain(rate, 2, EffectsSetup(mono = true)), input, 2)
        assertEquals(0.2f, out[10], 1e-6f)
        assertEquals(0.2f, out[11], 1e-6f)
    }

    @Test
    fun `echo repeats the sound after its delay`() {
        val frames = rate / 5
        val input = FloatArray(frames * 2)
        input[0] = 0.5f
        input[1] = 0.5f
        val out = run(EffectChain(rate, 2, EffectsSetup(presetEcho = Echo.NEIGHBOR_PARTY)), input, 2)
        val delay = 45 * rate / 1000
        assertEquals(0.5f * 0.8f * 0.6f, out[0], 1e-5f)
        assertEquals(0.5f * 0.35f * 0.6f, out[2 * delay], 1e-5f)
        assertEquals(0f, out[2 * (delay + 5)], 1e-6f)
    }

    @Test
    fun `concert hall adds three reflections`() {
        val frames = rate / 4
        val input = FloatArray(frames * 2)
        input[0] = 0.5f
        input[1] = 0.5f
        val out = run(EffectChain(rate, 2, EffectsSetup(effect = AudioEffects.CONCERT_HALL)), input, 2)
        for ((ms, decay) in listOf(60 to 0.35f, 90 to 0.25f, 130 to 0.15f)) {
            assertEquals(0.5f * decay * 0.85f, out[2 * (ms * rate / 1000)], 1e-5f)
        }
    }

    @Test
    fun `8d moves the sound from one ear to the other`() {
        // Um som só na esquerda: com o giro, ele passa a soar mais na direita em algum momento.
        val seconds = 13
        val input = FloatArray(rate * seconds * 2)
        for (i in 0 until rate * seconds) input[2 * i] = (0.5 * sin(2 * PI * 3000.0 * i / rate)).toFloat()
        val out = run(EffectChain(rate, 2, EffectsSetup(effect = AudioEffects.EIGHT_D)), input, 2)
        val window = rate / 4
        var rightWins = 0
        var leftWins = 0
        for (start in 0 until rate * seconds - window step window) {
            var l = 0.0
            var r = 0.0
            for (i in start until start + window) {
                l += out[2 * i].toDouble() * out[2 * i]
                r += out[2 * i + 1].toDouble() * out[2 * i + 1]
            }
            if (r > l * 2) rightWins++
            if (l > r * 2) leftWins++
        }
        assertTrue("right=$rightWins", rightWins > 3)
        assertTrue("left=$leftWins", leftWins > 3)
        assertTrue(peak(out) <= AudioEffects.LIMIT + 1e-6f)
    }

    @Test
    fun `ear gain favours the ear on the side of the source`() {
        val right = PI / 2
        assertTrue(EightD.earGain(1, 7.0, 4.5, right) > EightD.earGain(-1, 7.0, 4.5, right))
        assertTrue(EightD.earGain(-1, 7.0, 4.5, -right) > EightD.earGain(1, 7.0, 4.5, -right))
        // Atrás, os agudos ficam mais baixos que na frente.
        assertTrue(EightD.earGain(1, 7.0, 4.5, 0.0) > EightD.earGain(1, 7.0, 4.5, PI))
    }

    @Test
    fun `room response has energy one and dies out`() {
        val room = Room(rate, 0.9, 0)
        var energy = 0.0
        var late = 0.0
        for (i in 0 until rate * 2) {
            val y = room.next(if (i == 0) 1f else 0f).toDouble()
            energy += y * y
            if (i > rate * 3 / 2) late += y * y
        }
        assertEquals(1.0, energy, 0.05)
        assertTrue(late < 0.01)
    }

    @Test
    fun `cinema puts the centre channel in both ears`() {
        val frames = rate / 2
        val input = FloatArray(frames * 6)
        for (i in 0 until frames) input[6 * i + 2] = (0.5 * sin(2 * PI * 440.0 * i / rate)).toFloat()
        val out = run(EffectChain(rate, 6, EffectsSetup(effect = AudioEffects.CINEMA)), input, 6)
        val left = FloatArray(frames) { out[2 * it] }
        val right = FloatArray(frames) { out[2 * it + 1] }
        assertTrue(rms(left) > 0.2)
        assertEquals(rms(left), rms(right), 0.05)
        assertTrue(peak(out) <= 0.95f + 1e-6f)
    }

    @Test
    fun `cinema keeps a stereo dialogue in front`() {
        val input = sine(rate / 2, 2, 0.5f)
        val out = run(EffectChain(rate, 2, EffectsSetup(effect = AudioEffects.CINEMA)), input, 2)
        assertTrue(rms(out) > 0.2)
    }

    @Test
    fun `normalization raises a quiet track and lowers a loud one`() {
        val quiet = sine(rate * 3, 2, 0.02f)
        val raised = run(EffectChain(rate, 2, EffectsSetup(normalize = true)), quiet, 2)
        assertTrue(rms(raised, raised.size / 2) > rms(quiet) * 4)
        val loud = FloatArray(rate * 3 * 2) { if ((it / 2 / 50) % 2 == 0) 0.95f else -0.95f }
        val lowered = run(EffectChain(rate, 2, EffectsSetup(normalize = true)), loud, 2)
        assertTrue(peak(lowered, lowered.size / 2) <= 0.91f)
        assertTrue(peak(lowered) <= AudioEffects.LIMIT + 1e-6f)
    }

    @Test
    fun `normalization never goes past eight times`() {
        val whisper = sine(rate * 3, 2, 0.001f)
        val out = run(EffectChain(rate, 2, EffectsSetup(normalize = true)), whisper, 2)
        assertTrue(peak(out, out.size / 2) <= 0.0081f)
    }

    @Test
    fun `changing the effect keeps working without clicks of silence`() {
        val chain = EffectChain(rate, 2, EffectsSetup(effect = AudioEffects.EIGHT_D))
        run(chain, sine(rate, 2, 0.5f), 2)
        chain.configure(EffectsSetup(effect = AudioEffects.NONE, normalize = true))
        val out = run(chain, sine(rate, 2, 0.5f), 2)
        assertTrue(rms(out) > 0.1)
        assertEquals(AudioEffects.NONE, chain.setup.effect)
    }

    @Test
    fun `one pole damping matches the requested ratio`() {
        val w = 2 * PI * 5000 / rate
        val a = Room.onePoleFor(0.5, w)
        val gain = (1 - a) / sqrt(1 - 2 * a * kotlin.math.cos(w) + a * a)
        assertEquals(0.5, gain, 1e-6)
    }
}
