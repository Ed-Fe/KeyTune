package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.sin

class AutoDjTest {
    private fun analysis(
        bpm: Double = 120.0,
        beats: Int = 200,
        confidence: Double = 0.8,
        energy: Double = 0.5,
        entryMs: Long? = 8_000,
        exitMs: Long? = null,
        key: String? = "C",
        mode: String? = "major",
        loudness: Double? = -20.0,
    ): AutoDjAnalysis {
        val beat = 60_000.0 / bpm
        val beatsMs = (0 until beats).map { (it * beat).toLong() }
        return AutoDjAnalysis(
            bpm = bpm,
            beatsMs = beatsMs,
            confidence = confidence,
            energy = energy,
            musicalKey = key,
            musicalMode = mode,
            keyConfidence = 1.0,
            entryMs = entryMs,
            exitMs = exitMs ?: beatsMs[beats - 20],
            phraseBoundariesMs = beatsMs.indices.step(16).map { beatsMs[it] },
            loudnessDb = loudness,
        )
    }

    @Test
    fun `plan aligns both tracks to phrase boundaries`() {
        val outgoing = analysis()
        val incoming = analysis(bpm = 122.0)
        val plan = AutoDjPlanner().plan(outgoing, incoming, beats = 16)
        assertFalse(plan.fallbackCrossfade)
        // A saída cai na fronteira de frase antes do ponto de saída (batida 176), e a mistura
        // começa 16 batidas antes.
        assertEquals(outgoing.beatsMs[176], plan.outgoingEndMs)
        assertEquals(outgoing.beatsMs[160], plan.outgoingStartMs)
        assertEquals(incoming.beatsMs[32], plan.incomingStartMs)
        assertEquals(120.0 / 122.0, plan.tempoRatio, 1e-5)
        assertEquals(8_000L, plan.durationMs)
    }

    @Test
    fun `plan falls back when tempos are too far or confidence is low`() {
        val planner = AutoDjPlanner()
        assertTrue(planner.plan(analysis(), analysis(bpm = 140.0)).fallbackCrossfade)
        assertTrue(planner.plan(analysis(), analysis(confidence = 0.1)).fallbackCrossfade)
        // Metade do tempo conta como o mesmo tempo.
        assertFalse(planner.plan(analysis(), analysis(bpm = 60.5)).fallbackCrossfade)
    }

    @Test
    fun `a much louder incoming track is lowered by at most one decibel`() {
        assertEquals(0.0, AutoDjPlanner.incomingGainDb(analysis(loudness = -20.0), analysis(loudness = -19.0)), 0.0)
        assertEquals(-0.5, AutoDjPlanner.incomingGainDb(analysis(loudness = -20.0), analysis(loudness = -17.5)), 1e-9)
        assertEquals(-1.0, AutoDjPlanner.incomingGainDb(analysis(loudness = -20.0), analysis(loudness = -10.0)), 1e-9)
    }

    @Test
    fun `key distance follows the circle of fifths`() {
        assertEquals(0.0, AutoDjPlanner.keyDistance("C", "major", "C", "major"), 0.0)
        assertEquals(0.12, AutoDjPlanner.keyDistance("C", "major", "G", "major"), 0.0)
        assertEquals(0.05, AutoDjPlanner.keyDistance("C", "major", "A", "minor"), 0.0)
        assertTrue(AutoDjPlanner.keyDistance("C", "major", "F♯", "major") > 0.9)
        assertEquals(0.5, AutoDjPlanner.keyDistance(null, null, "C", "major"), 0.0)
    }

    @Test
    fun `choose next prefers a compatible key and skips the last artist`() {
        val planner = AutoDjPlanner()
        val current = analysis()
        val far = AutoDjCandidate("far", "B", analysis(key = "F♯"), orderIndex = 0)
        val near = AutoDjCandidate("near", "C", analysis(key = "G"), orderIndex = 1)
        assertEquals("near", planner.chooseNext(current, listOf(far, near))?.candidate?.id)
        val sameArtist = AutoDjCandidate("same", "A", analysis(key = "C"), orderIndex = 0)
        assertEquals("near", planner.chooseNext(current, listOf(sameArtist, near), recentArtists = listOf("a"))?.candidate?.id)
        assertNull(planner.chooseNext(current, emptyList()))
    }

    @Test
    fun `mix curves follow the Windows volume and the profile`() {
        // O seno e o cosseno no volume cúbico do MPV, como no Windows: no meio, -9 dB cada.
        val middle = AutoDjMix.values(0.5, AutoDj.SMOOTH)
        assertEquals(middle.incoming, middle.outgoing, 1e-6f)
        assertEquals(0.3536, middle.incoming.toDouble(), 1e-4)
        val earlyParty = AutoDjMix.values(0.1, AutoDj.PARTY)
        assertEquals(0f, earlyParty.incoming, 0f)
        val lateElectronic = AutoDjMix.values(0.8, AutoDj.ELECTRONIC)
        assertEquals(1f, lateElectronic.incoming, 1e-6f)
    }

    @Test
    fun `phase correction is limited and points the right way`() {
        val plan = AutoDjPlanner().plan(analysis(), analysis())
        val start = plan.outgoingStartMs!!
        val incoming = plan.incomingStartMs!!
        assertEquals(0.0, AutoDjMix.phaseCorrection(start + 1000, incoming + 1000, plan), 1e-9)
        assertTrue(AutoDjMix.phaseCorrection(start + 1000, incoming + 900, plan) > 0)
        assertEquals(-0.012, AutoDjMix.phaseCorrection(start + 1000, incoming + 1400, plan), 1e-9)
    }

    @Test
    fun `incoming gain recovers in the second half`() {
        val plan = TransitionPlan(16, 0, 0, 1.0, 1.0, false, outgoingEndMs = 8000, incomingGainDb = -1.0)
        assertEquals(0.891f, AutoDjMix.incomingGain(0.2, plan, normalization = false), 1e-3f)
        assertEquals(1f, AutoDjMix.incomingGain(1.0, plan, normalization = false), 1e-6f)
        assertEquals(1f, AutoDjMix.incomingGain(0.2, plan, normalization = true), 0f)
    }

    @Test
    fun `playlist directive round trips like on Windows`() {
        val own = PlaylistAutoDj(enabled = true, profile = "party", beats = 16, transitionSounds = false, crossfadeSeconds = 5)
        assertEquals("#KEYTUNE-AUTODJ:enabled=on;profile=party;beats=16;sounds=off;crossfade=5", own.toDirective())
        assertEquals(own, PlaylistAutoDj.parse(own.toDirective()))
        assertEquals(PlaylistAutoDj(beats = null, profile = null), PlaylistAutoDj.parse("#keytune-autodj:beats=7;profile=loud;x=1"))
        val kept = own.applyTo(listOf("#KEYTUNE-OTHER:x", "#KEYTUNE-AUTODJ:enabled=off"))
        assertEquals(listOf("#KEYTUNE-OTHER:x", own.toDirective()), kept)
        assertEquals(listOf("#KEYTUNE-OTHER:x"), PlaylistAutoDj().applyTo(kept))
        val preferences = EffectiveAutoDj(false, AutoDj.SMOOTH, 16, false, 0)
        val effective = EffectiveAutoDj.resolve(preferences, PlaylistAutoDj(enabled = true))
        assertTrue(effective.enabled)
        assertEquals(AutoDj.SMOOTH, effective.profile)
    }

    // --- Análise ---------------------------------------------------------------

    private val rate = AutoDjAnalyzer.SAMPLE_RATE

    /** Um bumbo a [bpm] batidas por minuto, com um tom de lá por baixo. */
    private fun clickTrack(bpm: Double, seconds: Int, toneHz: Double = 440.0): FloatArray {
        val beat = 60.0 / bpm * rate
        return FloatArray(rate * seconds) { i ->
            val sinceBeat = i % beat
            val kick = exp(-sinceBeat / (0.02 * rate)) * sin(2 * PI * 60 * sinceBeat / rate)
            (0.6 * kick + 0.15 * sin(2 * PI * toneHz * i / rate)).toFloat()
        }
    }

    private fun analyze(samples: FloatArray): AutoDjAnalysis {
        val analyzer = AutoDjAnalyzer()
        var offset = 0
        while (offset < samples.size) {
            val count = minOf(4096, samples.size - offset)
            analyzer.feed(samples.copyOfRange(offset, offset + count))
            offset += count
        }
        return analyzer.finish()
    }

    @Test
    fun `analysis finds the tempo and a regular beat grid`() {
        val result = analyze(clickTrack(120.0, 60))
        assertEquals(120.0, result.bpm, 1.5)
        assertTrue("confidence=${result.confidence}", result.confidence > 0.3)
        val gaps = result.beatsMs.zipWithNext { a, b -> b - a }
        assertTrue(gaps.all { abs(it - 500) <= 25 })
        assertNotNull(result.entryMs)
        assertTrue(result.entryMs!! >= AutoDjAnalyzer.MINIMUM_ENTRY_MS)
        assertTrue(result.exitMs!! > result.entryMs!!)
        assertTrue(result.phraseBoundariesMs.isNotEmpty())
        assertNotNull(result.loudnessDb)
        assertFalse(result.analysisTruncated)
    }

    @Test
    fun `analysis hears a faster tempo too`() {
        val result = analyze(clickTrack(128.0, 45))
        assertEquals(128.0, result.bpm, 2.0)
    }

    @Test
    fun `analysis finds the key of a chord`() {
        // A escala de dó maior, com dó e sol mais fortes.
        val notes = listOf(261.63 to 0.15, 293.66 to 0.06, 329.63 to 0.1, 349.23 to 0.06, 392.0 to 0.13, 440.0 to 0.06, 493.88 to 0.05)
        val samples = FloatArray(rate * 30) { i -> (notes.sumOf { (hz, level) -> level * sin(2 * PI * hz * i / rate) }).toFloat() }
        val result = analyze(samples)
        assertEquals("C", result.musicalKey)
        assertEquals("major", result.musicalMode)
    }

    @Test
    fun `silence gives an empty analysis without errors`() {
        val result = analyze(FloatArray(rate * 5))
        assertEquals(0.0, result.bpm, 0.0)
        assertTrue(result.beatsMs.isEmpty())
        assertEquals(0.0, result.energy, 0.0)
    }

    @Test
    fun `analysis stops at the maximum length`() {
        val analyzer = AutoDjAnalyzer(maximumSeconds = 2)
        analyzer.feed(FloatArray(rate * 3))
        assertTrue(analyzer.isFull)
        assertTrue(analyzer.finish().analysisTruncated)
    }

    @Test
    fun `entry point skips a short intro`() {
        val beats = (0 until 100).map { it * 500L }
        assertEquals(8_000L, AutoDjAnalyzer.selectEntryPoint(1_000, listOf(0, 8_000, 16_000), beats))
        assertEquals(4_000L, AutoDjAnalyzer.selectEntryPoint(null, emptyList(), beats))
    }

    @Test
    fun `percentile matches numpy`() {
        assertEquals(3.25, AutoDjAnalyzer.percentile(doubleArrayOf(1.0, 2.0, 3.0, 4.0), 75.0), 1e-9)
    }
}

class MonoResamplerTest {
    @Test
    fun `stereo at 44100 becomes mono at 22050 keeping the tone`() {
        val inputRate = 44_100
        val frames = inputRate
        val input = FloatArray(frames * 2) { i -> (0.5 * sin(2 * PI * 440.0 * (i / 2) / inputRate)).toFloat() }
        val resampler = MonoResampler(inputRate, 2)
        val out = ArrayList<Float>()
        // Em pedaços de tamanhos diferentes, como o decodificador entrega.
        var done = 0
        var size = 1000
        while (done < frames) {
            val count = minOf(size, frames - done)
            resampler.process(input.copyOfRange(done * 2, (done + count) * 2), count) { values, n -> for (i in 0 until n) out += values[i] }
            done += count
            size = if (size == 1000) 777 else 1000
        }
        assertEquals(22_050.0, out.size.toDouble(), 2.0)
        val rms = kotlin.math.sqrt(out.drop(1000).sumOf { it.toDouble() * it } / (out.size - 1000))
        assertEquals(0.5 / kotlin.math.sqrt(2.0), rms, 0.02)
    }
}
