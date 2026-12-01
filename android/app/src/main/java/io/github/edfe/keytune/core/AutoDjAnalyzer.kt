package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.log2
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * A análise de uma faixa para o AutoDJ, com as contas do analisador do KeyTune para Windows
 * (que usa o librosa): batidas pela autocorrelação dos ataques, confiança da grade, energia,
 * pontos de entrada e saída, compasso, frases, mudanças de seção, tom e volume perto dos
 * pontos de mistura.
 *
 * Recebe o som em mono, a [sampleRate] amostras por segundo, aos pedaços ([feed]), e guarda só
 * o que cada quadro de 512 amostras rende: assim uma faixa longa não ocupa a memória inteira.
 */
class AutoDjAnalyzer(
    private val sampleRate: Int = SAMPLE_RATE,
    maximumSeconds: Int = MAXIMUM_SECONDS,
) {
    private val maximumSamples = sampleRate.toLong() * maximumSeconds
    private val fft = Fft(N_FFT)
    private val window = FloatArray(N_FFT) { (0.5 - 0.5 * cos(2 * PI * it / N_FFT)).toFloat() }
    private val mel = MelFilters(sampleRate, N_FFT, N_MELS)
    private val chromaFilters = ChromaFilters(sampleRate, N_FFT)

    /** As amostras que ainda vão entrar em algum quadro, com o meio quadro de zeros no começo. */
    private var pending = FloatArray(N_FFT * 4)
    private var pendingCount = N_FFT / 2
    private var nextFrame = 0
    private var samples = 0L
    private var hopEnergy = 0.0
    private var hopFill = 0

    private val onsets = FloatList()
    private val levels = FloatList()
    private val hopEnergies = FloatList()
    private val chroma = FloatList()

    /** Os quadros do bloco atual (até 30 s), em mel, para o volume em dB e os ataques. */
    private val blockMel = ArrayList<FloatArray>()
    private var blockStartFrame = 0

    private val frame = FloatArray(N_FFT)
    private val real = DoubleArray(N_FFT)
    private val imag = DoubleArray(N_FFT)
    private val power = FloatArray(N_FFT / 2 + 1)

    /** Se já chegou ao tempo máximo: o resto da faixa não é preciso. */
    val isFull: Boolean get() = samples >= maximumSamples

    fun feed(input: FloatArray, count: Int = input.size) {
        var offset = 0
        while (offset < count && !isFull) {
            val take = min(count - offset, (maximumSamples - samples).toInt().coerceAtLeast(0))
            if (take <= 0) break
            ensurePending(take)
            for (i in 0 until take) {
                val value = input[offset + i]
                pending[pendingCount + i] = value
                hopEnergy += value.toDouble() * value
                if (++hopFill == HOP) {
                    hopEnergies.add(hopEnergy.toFloat())
                    hopEnergy = 0.0
                    hopFill = 0
                }
            }
            pendingCount += take
            samples += take
            offset += take
            drainFrames()
        }
    }

    fun finish(): AutoDjAnalysis {
        if (hopFill > 0) hopEnergies.add(hopEnergy.toFloat())
        val frameCount = (1 + samples / HOP).toInt()
        // O fim, como no centro do librosa: meio quadro de zeros depois da última amostra.
        while (nextFrame < frameCount) {
            val needed = (nextFrame - firstPendingFrame()) * HOP + N_FFT
            if (pendingCount < needed) {
                ensurePending(needed - pendingCount)
                pending.fill(0f, pendingCount, needed)
                pendingCount = needed
            }
            computeFrame()
        }
        flushBlock()
        return analyze()
    }

    // --- Quadros ---------------------------------------------------------------

    private var pendingFrameBase = 0

    private fun firstPendingFrame(): Int = pendingFrameBase

    private fun ensurePending(extra: Int) {
        if (pendingCount + extra <= pending.size) return
        pending = pending.copyOf(max(pending.size * 2, pendingCount + extra))
    }

    private fun drainFrames() {
        while ((nextFrame - pendingFrameBase) * HOP + N_FFT <= pendingCount) computeFrame()
        // Descarta o que nenhum quadro vai usar de novo.
        val drop = (nextFrame - pendingFrameBase) * HOP
        if (drop > 0) {
            pending.copyInto(pending, 0, drop, pendingCount)
            pendingCount -= drop
            pendingFrameBase = nextFrame
        }
    }

    private fun computeFrame() {
        val start = (nextFrame - pendingFrameBase) * HOP
        var energy = 0.0
        for (i in 0 until N_FFT) {
            val value = pending[start + i]
            frame[i] = value
            energy += value.toDouble() * value
            real[i] = (value * window[i]).toDouble()
            imag[i] = 0.0
        }
        levels.add(sqrt(energy / N_FFT).toFloat())
        fft.transform(real, imag)
        for (k in power.indices) power[k] = (real[k] * real[k] + imag[k] * imag[k]).toFloat()
        blockMel += mel.apply(power)
        chromaFilters.apply(power, chroma)
        nextFrame++
        if (nextFrame - blockStartFrame >= FRAMES_PER_BLOCK) flushBlock()
    }

    /**
     * Fecha um bloco de 30 s: o mel vira dB (com o piso de 80 dB abaixo do máximo do bloco,
     * como o `power_to_db` do librosa) e cada quadro ganha a força do ataque, a média do
     * quanto cada faixa de mel subiu dois quadros antes.
     */
    private fun flushBlock() {
        val count = nextFrame - blockStartFrame
        if (count <= 0) return
        // Os 3 últimos quadros do bloco anterior vêm junto, para o ataque do começo deste.
        val context = blockMel.size - count
        var top = Float.NEGATIVE_INFINITY
        val db = blockMel.map { bands ->
            FloatArray(bands.size) { b -> (10 * log10(max(1e-10f, bands[b]).toDouble())).toFloat() }.also { values ->
                for (v in values) if (v > top) top = v
            }
        }
        val floor = top - TOP_DB
        for (values in db) for (b in values.indices) if (values[b] < floor) values[b] = floor
        for (i in 0 until count) {
            val global = blockStartFrame + i
            val index = context + i
            if (global < 3 || index < 3) {
                onsets.add(0f)
                continue
            }
            val now = db[index - 2]
            val before = db[index - 3]
            var sum = 0.0
            for (b in now.indices) sum += max(0f, now[b] - before[b])
            onsets.add((sum / now.size).toFloat())
        }
        val keep = blockMel.takeLast(3)
        blockMel.clear()
        blockMel += keep
        blockStartFrame = nextFrame
    }

    // --- Análise ---------------------------------------------------------------

    private fun analyze(): AutoDjAnalysis {
        if (samples == 0L) return AutoDjAnalysis(0.0, emptyList(), 0.0, 0.0)
        val onset = onsets.toDoubleArray()
        val rms = levels.toDoubleArray()
        val hint = tempoHint(onset)
        val beats = estimateBeats(onset, hint)
        val beatFrames = beats.frames
        val beatsMs = beatFrames.map { (it.toDouble() * HOP * 1000 / sampleRate).roundToLong() }
        val confidence = beatGridConfidence(onset, beatFrames.filter { it < onset.size }, beats.confidence)
        val meanRmsDb = 20 * log10(max(rms.average(), 1e-8))
        val energy = ((meanRmsDb + 35) / 30).coerceIn(0.0, 1.0)
        val (rawEntry, rawExit) = mixPoints(beatsMs, beatFrames, rms)
        val downbeat = downbeatOffset(beatFrames, onset, rms)
        val phrases = (downbeat until beatsMs.size step PHRASE_BEATS).map { beatsMs[it] }
        val sections = structuralBoundaries(beatsMs, beatFrames, downbeat, onset, rms)
        val boundaries = sections.ifEmpty { phrases }
        val entryMs = selectEntryPoint(rawEntry, boundaries, beatsMs)
        val exitMs = alignAtOrBefore(rawExit, boundaries)
        val key = estimateTrackKey()
        return AutoDjAnalysis(
            bpm = round(beats.bpm, 2),
            beatsMs = beatsMs,
            confidence = round(confidence, 3),
            energy = round(energy, 4),
            musicalKey = key?.first,
            entryMs = entryMs,
            exitMs = exitMs,
            musicalMode = key?.second,
            keyConfidence = round(key?.third ?: 0.0, 3),
            downbeatOffset = downbeat,
            phraseBoundariesMs = phrases,
            sectionBoundariesMs = sections,
            entryEnergy = energyAround(entryMs, beatsMs, beatFrames, rms, forward = true),
            exitEnergy = energyAround(exitMs, beatsMs, beatFrames, rms, forward = false),
            loudnessDb = round(meanRmsDb, 2),
            analysisTruncated = isFull,
            entryLoudnessDb = loudnessAround(entryMs, beats.bpm, forward = true),
            exitLoudnessDb = loudnessAround(exitMs, beats.bpm, forward = false),
        )
    }

    internal class Beats(val bpm: Double, val frames: List<Int>, val confidence: Double)

    /**
     * Uma estimativa do tempo pelo meio da faixa (30 s), como o `tempo` do librosa: a
     * autocorrelação dos ataques, com preferência por perto de 120 batidas por minuto.
     */
    private fun tempoHint(onset: DoubleArray): Double? {
        val limit = TEMPO_HINT_SECONDS * sampleRate / HOP
        val start = max(0, (onset.size - limit) / 2)
        val segment = onset.copyOfRange(start, min(onset.size, start + limit))
        if (segment.size < 8) return null
        val zero = segment.sumOf { it * it }
        if (zero <= 0) return null
        var best: Double? = null
        var bestScore = Double.NEGATIVE_INFINITY
        for (lag in 1 until min(TEMPOGRAM_WINDOW, segment.size)) {
            val bpm = 60.0 * sampleRate / (HOP * lag)
            if (bpm > 200) continue
            var sum = 0.0
            for (i in 0 until segment.size - lag) sum += segment[i] * segment[i + lag]
            val value = max(0.0, sum / zero)
            val prior = -0.5 * ((log2(bpm) - log2(120.0)) / 1.0).pow(2)
            val score = ln(1 + 1e6 * value) + prior
            if (score > bestScore) {
                bestScore = score
                best = bpm
            }
        }
        return best
    }

    internal fun estimateBeats(onsetEnvelope: DoubleArray, tempoHint: Double?): Beats =
        estimateBeats(onsetEnvelope, sampleRate, tempoHint)

    private fun beatGridConfidence(onsetEnvelope: DoubleArray, beatFrames: List<Int>, periodicity: Double): Double {
        val onset = DoubleArray(onsetEnvelope.size) { max(0.0, onsetEnvelope[it]) }
        if (onset.isEmpty() || beatFrames.isEmpty() || onset.max() == 0.0) return 0.0
        val aligned = beatFrames.filter { it in onset.indices }.map { frame ->
            var top = Double.NEGATIVE_INFINITY
            for (i in max(0, frame - 2) until min(onset.size, frame + 3)) top = max(top, onset[i])
            top
        }
        if (aligned.isEmpty()) return 0.0
        var reference = percentile(onset, 95.0)
        if (reference <= 0) {
            val positive = onset.filter { it > 0 }
            reference = if (positive.isEmpty()) 0.0 else positive.average()
        }
        val alignment = min(1.0, aligned.average() / max(reference, 1e-9))
        if (!periodicity.isFinite()) return 0.0
        return (periodicity * alignment).coerceIn(0.0, 1.0)
    }

    private fun mixPoints(beatsMs: List<Long>, beatFrames: List<Int>, rms: DoubleArray): Pair<Long?, Long?> {
        if (beatsMs.isEmpty()) return null to null
        if (rms.isEmpty() || rms.max() == 0.0) return beatsMs.first() to beatsMs.last()
        val beatLevels = DoubleArray(beatFrames.size) { rms[beatFrames[it].coerceIn(0, rms.size - 1)] }
        val reference = percentile(beatLevels, 75.0)
        if (reference <= 0) return beatsMs.first() to beatsMs.last()
        val threshold = reference * 0.35

        fun isActive(start: Int, end: Int): Boolean {
            val to = min(end, beatLevels.size)
            if (to <= start) return false
            var sum = 0.0
            var active = 0
            for (i in start until to) {
                sum += beatLevels[i]
                if (beatLevels[i] >= threshold) active++
            }
            val size = to - start
            return sum / size >= threshold && active >= max(1, ceil(size * 0.75).toInt())
        }

        val entry = (beatsMs.indices step 4).firstOrNull { isActive(it, min(beatLevels.size, it + 8)) } ?: 0
        val exit = (((beatsMs.size - 1) / 4) * 4 downTo 0 step 4).firstOrNull { isActive(max(0, it - 7), it + 1) }
            ?: (beatsMs.size - 1)
        return beatsMs[entry] to beatsMs[exit]
    }

    private fun downbeatOffset(beatFrames: List<Int>, onset: DoubleArray, rms: DoubleArray): Int {
        if (beatFrames.size < 8) return 0
        val accents = beatFrames.map { raw ->
            val frame = max(0, raw)
            val o = if (onset.isEmpty()) 0.0 else onset[min(frame, onset.size - 1)]
            val l = if (rms.isEmpty()) 0.0 else rms[min(frame, rms.size - 1)]
            o + l
        }
        return (0 until 4).maxBy { phase -> accents.indices.filter { it % 4 == phase }.map { accents[it] }.average() }
    }

    /**
     * As fronteiras de frase onde a música muda mais (tom, ataques e volume nas 8 batidas
     * antes e depois), como no Windows: ficam a primeira, a última e as que passam do
     * percentil 60.
     */
    private fun structuralBoundaries(
        beatsMs: List<Long>,
        beatFrames: List<Int>,
        downbeat: Int,
        onset: DoubleArray,
        rms: DoubleArray,
    ): List<Long> {
        val candidates = (downbeat until beatsMs.size step PHRASE_BEATS).toList()
        if (candidates.size <= 2) return candidates.map { beatsMs[it] }
        val frames = levels.size
        val features = beatFrames.map { raw ->
            val frame = min(max(0, raw), frames - 1)
            DoubleArray(14) { index ->
                when {
                    index < 12 -> chroma[frame * 12 + index].toDouble()
                    index == 12 -> if (onset.isEmpty()) 0.0 else onset[min(frame, onset.size - 1)]
                    else -> if (rms.isEmpty()) 0.0 else rms[min(frame, rms.size - 1)]
                }
            }
        }
        for (column in 0 until 14) {
            val mean = features.sumOf { it[column] } / features.size
            var scale = sqrt(features.sumOf { (it[column] - mean).pow(2) } / features.size)
            if (scale < 1e-8) scale = 1.0
            for (row in features) row[column] = (row[column] - mean) / scale
        }
        val scores = candidates.map { index ->
            val left = features.subList(max(0, index - 8), index)
            val right = features.subList(index, min(features.size, index + 8))
            if (left.isEmpty() || right.isEmpty()) {
                0.0
            } else {
                sqrt((0 until 14).sumOf { c -> (right.sumOf { it[c] } / right.size - left.sumOf { it[c] } / left.size).pow(2) })
            }
        }
        val threshold = if (scores.size > 3) percentile(scores.subList(1, scores.size - 1).toDoubleArray(), 60.0) else 0.0
        return candidates.indices.filter { it == 0 || it == candidates.size - 1 || scores[it] >= threshold }
            .map { beatsMs[candidates[it]] }
    }

    /** O tom pelos três trechos de 10 s (começo, meio e fim), pelos perfis de Krumhansl. */
    private fun estimateTrackKey(): Triple<String, String, Double>? {
        val frames = levels.size
        if (frames == 0) return null
        val windowFrames = KEY_WINDOW_SECONDS * sampleRate / HOP
        val starts = if (frames <= windowFrames) {
            listOf(0)
        } else {
            val last = frames - windowFrames
            (0 until KEY_WINDOW_COUNT).map { last * it / (KEY_WINDOW_COUNT - 1) }.distinct()
        }
        val vector = DoubleArray(12)
        var count = 0
        for (start in starts) {
            for (frame in start until min(frames, start + windowFrames)) {
                for (c in 0 until 12) vector[c] += chroma[frame * 12 + c].toDouble()
                count++
            }
        }
        if (count == 0) return null
        return estimateKey(DoubleArray(12) { vector[it] / count })
    }

    private fun energyAround(position: Long?, beatsMs: List<Long>, beatFrames: List<Int>, rms: DoubleArray, forward: Boolean): Double? {
        if (position == null || beatsMs.isEmpty() || rms.isEmpty()) return null
        val anchor = beatsMs.indices.minBy { abs(beatsMs[it] - position) }
        val start = if (forward) anchor else max(0, anchor - 7)
        val end = min(beatFrames.size, if (forward) anchor + 8 else anchor + 1)
        if (end <= start) return null
        val mean = (start until end).map { rms[beatFrames[it].coerceIn(0, rms.size - 1)] }.average()
        val db = 20 * log10(max(mean, 1e-8))
        return round(((db + 35) / 30).coerceIn(0.0, 1.0), 4)
    }

    /** O volume (RMS em dB) nos segundos depois da entrada ou antes da saída. */
    private fun loudnessAround(position: Long?, bpm: Double, forward: Boolean): Double? {
        if (position == null || samples == 0L) return null
        val seconds = (8.0 * 60 / max(bpm, 60.0)).coerceIn(2.0, 8.0)
        val anchor = (position * sampleRate / 1000.0).roundToLong().coerceIn(0, samples)
        val length = max(1L, (seconds * sampleRate).roundToLong())
        val start = if (forward) anchor else max(0, anchor - length)
        val end = min(samples, if (forward) anchor + length else anchor)
        val first = (start / HOP).toInt()
        val last = min(hopEnergies.size, ceil(end.toDouble() / HOP).toInt())
        if (last <= first) return null
        var sum = 0.0
        for (i in first until last) sum += hopEnergies[i]
        val counted = min(samples, last.toLong() * HOP) - first.toLong() * HOP
        if (counted <= 0) return null
        val rms = sqrt(sum / counted)
        return round(20 * log10(max(rms, 1e-8)), 2)
    }

    companion object {
        const val SAMPLE_RATE = 22_050
        const val MAXIMUM_SECONDS = 15 * 60
        const val PHRASE_BEATS = 16
        const val MINIMUM_ENTRY_MS = 4_000L

        /** Sobe quando o significado de algum campo muda: as análises antigas saem do cache. */
        const val VERSION = 1

        internal const val HOP = 512
        private const val N_FFT = 2048
        private const val N_MELS = 128
        private const val TOP_DB = 80f
        private const val FRAMES_PER_BLOCK = 30 * SAMPLE_RATE / HOP
        private const val TEMPO_HINT_SECONDS = 30
        private const val TEMPOGRAM_WINDOW = 384
        private const val KEY_WINDOW_SECONDS = 10
        private const val KEY_WINDOW_COUNT = 3

        private val KEY_NAMES = AutoDjPlanner.KEYS
        private val MAJOR = doubleArrayOf(6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88)
        private val MINOR = doubleArrayOf(6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17)

        /**
         * A grade de batidas pela autocorrelação normalizada dos ataques, igual ao
         * `_estimate_beats_from_onsets` do Windows: o atraso mais forte entre 60 e 200 batidas
         * por minuto (o menor entre os harmônicos dele), refinado por uma parábola, e a fase
         * que mais cai em cima dos ataques.
         */
        internal fun estimateBeats(onsetEnvelope: DoubleArray, sampleRate: Int, tempoHint: Double?): Beats {
            val onset = DoubleArray(onsetEnvelope.size) { if (onsetEnvelope[it].isFinite()) onsetEnvelope[it] else 0.0 }
            val empty = Beats(0.0, emptyList(), 0.0)
            if (onset.size < 4 || onset.max() == 0.0) return empty
            val minimumLag = max(1, (60.0 * sampleRate / (HOP * 200.0)).roundToInt())
            val maximumLag = min(onset.size - 1, (60.0 * sampleRate / (HOP * 60.0)).roundToInt())
            val mean = onset.average()
            val centered = DoubleArray(onset.size) { onset[it] - mean }
            val scores = ArrayList<Pair<Double, Int>>()
            for (lag in minimumLag..maximumLag) {
                var dot = 0.0
                var left = 0.0
                var right = 0.0
                for (i in 0 until centered.size - lag) {
                    val a = centered[i]
                    val b = centered[i + lag]
                    dot += a * b
                    left += a * a
                    right += b * b
                }
                val denominator = sqrt(left) * sqrt(right)
                if (denominator != 0.0) scores += dot / denominator to lag
            }
            if (scores.isEmpty()) return empty
            val scoreByLag = scores.associate { it.second to it.first }
            fun at(lag: Int) = scoreByLag[lag] ?: Double.NEGATIVE_INFINITY
            val (reference, referenceLag) = if (tempoHint != null && tempoHint.isFinite() && tempoHint > 0) {
                val hinted = (60.0 * sampleRate / (HOP * tempoHint)).roundToInt().coerceIn(minimumLag, maximumLag)
                (scoreByLag[hinted] ?: 0.0) to hinted
            } else {
                scores.maxWith(compareBy<Pair<Double, Int>> { it.first }.thenBy { it.second })
            }
            val peaks = mutableListOf(reference to referenceLag)
            for ((score, lag) in scores) {
                val ratio = referenceLag.toDouble() / lag
                val order = Math.rint(ratio)
                if (order >= 2 && abs(ratio - order) <= 0.08 && score >= reference * 0.5 && score >= at(lag - 1) && score >= at(lag + 1)) {
                    peaks += score to lag
                }
            }
            val (bestScore, integerLag) = peaks.minBy { it.second }
            val leftScore = scoreByLag[integerLag - 1] ?: bestScore
            val rightScore = scoreByLag[integerLag + 1] ?: bestScore
            val curvature = leftScore - 2 * bestScore + rightScore
            val fractional = if (abs(curvature) > 1e-9) 0.5 * (leftScore - rightScore) / curvature else 0.0
            val bestLag = (integerLag + fractional.coerceIn(-0.5, 0.5)).coerceIn(minimumLag.toDouble(), maximumLag.toDouble())
            val count = ceil(onset.size / bestLag).toInt() + 1
            var firstFrame = 0
            var bestPhase = Double.NEGATIVE_INFINITY
            for (phase in 0 until max(1, bestLag.roundToInt())) {
                var sum = 0.0
                for (n in 0 until count) {
                    val frame = Math.rint(phase + n * bestLag).toInt()
                    if (frame < onset.size) sum += onset[frame]
                }
                if (sum > bestPhase) {
                    bestPhase = sum
                    firstFrame = phase
                }
            }
            val beatCount = ceil((onset.size - firstFrame) / bestLag).toInt()
            val frames = (0 until beatCount).map { Math.rint(firstFrame + it * bestLag).toInt() }.filter { it < onset.size }.distinct().sorted()
            val bpm = 60.0 * sampleRate / (HOP * bestLag)
            val average = scores.sumOf { it.first } / scores.size
            val confidence = ((bestScore - average) / max(1e-9, 1 - average)).coerceIn(0.0, 1.0)
            return Beats(bpm, frames, confidence)
        }

        /** O tom pelo vetor de croma médio, comparado aos perfis maior e menor nos 12 tons. */
        internal fun estimateKey(vector: DoubleArray): Triple<String, String, Double>? {
            if (vector.max() == 0.0) return null
            val normalized = standardize(vector)
            val candidates = ArrayList<Triple<Double, Int, String>>()
            for ((mode, raw) in listOf("major" to MAJOR, "minor" to MINOR)) {
                val profile = standardize(raw)
                for (root in 0 until 12) {
                    var dot = 0.0
                    for (i in 0 until 12) dot += normalized[i] * profile[Math.floorMod(i - root, 12)]
                    candidates += Triple(dot, root, mode)
                }
            }
            candidates.sortWith(compareByDescending<Triple<Double, Int, String>> { it.first }.thenByDescending { it.second }.thenByDescending { it.third })
            val (best, root, mode) = candidates[0]
            val confidence = ((best - candidates[1].first) / max(abs(best), 1e-8)).coerceIn(0.0, 1.0)
            return Triple(KEY_NAMES[root], mode, confidence)
        }

        internal fun selectEntryPoint(position: Long?, boundaries: List<Long>, beatsMs: List<Long>, minimumMs: Long = MINIMUM_ENTRY_MS): Long? {
            if (beatsMs.isEmpty()) return position
            val target = max(position ?: 0, minimumMs)
            val maximum = max(beatsMs.first(), (beatsMs.last() * 0.4).toLong())
            if (target > maximum) {
                val original = position ?: 0
                if (original <= maximum) return beatsMs.firstOrNull { it >= original } ?: beatsMs.first()
                return beatsMs.lastOrNull { it <= maximum } ?: beatsMs.first()
            }
            boundaries.firstOrNull { it in target..maximum }?.let { return it }
            beatsMs.firstOrNull { it in target..maximum }?.let { return it }
            // Uma faixa curta demais começa do início, e não do fim.
            return beatsMs.first()
        }

        internal fun alignAtOrBefore(position: Long?, boundaries: List<Long>): Long? {
            if (position == null || boundaries.isEmpty()) return position
            return boundaries.lastOrNull { it <= position } ?: boundaries.first()
        }

        /** O percentil com interpolação linear, como o do numpy. */
        internal fun percentile(values: DoubleArray, percent: Double): Double {
            if (values.isEmpty()) return 0.0
            val sorted = values.sortedArray()
            val position = (sorted.size - 1) * percent / 100
            val low = floor(position).toInt()
            val high = min(sorted.size - 1, low + 1)
            return sorted[low] + (sorted[high] - sorted[low]) * (position - low)
        }

        private fun standardize(values: DoubleArray): DoubleArray {
            val mean = values.average()
            val deviation = max(sqrt(values.sumOf { (it - mean).pow(2) } / values.size), 1e-8)
            return DoubleArray(values.size) { (values[it] - mean) / deviation }
        }

        private fun round(value: Double, digits: Int): Double {
            val scale = 10.0.pow(digits)
            return Math.round(value * scale) / scale
        }
    }
}

/** Uma lista de floats que cresce sem caixas de objeto. */
internal class FloatList {
    private var values = FloatArray(1024)
    var size = 0
        private set

    fun add(value: Float) {
        if (size == values.size) values = values.copyOf(size * 2)
        values[size++] = value
    }

    operator fun get(index: Int): Float = values[index]

    fun toDoubleArray(): DoubleArray = DoubleArray(size) { values[it].toDouble() }
}

/** Uma FFT de base 2, no lugar. */
internal class Fft(private val size: Int) {
    private val levels = Integer.numberOfTrailingZeros(size)
    private val cosTable = DoubleArray(size / 2) { cos(2 * PI * it / size) }
    private val sinTable = DoubleArray(size / 2) { sin(2 * PI * it / size) }

    init {
        require(size > 1 && size and (size - 1) == 0)
    }

    fun transform(real: DoubleArray, imag: DoubleArray) {
        for (i in 0 until size) {
            val j = Integer.reverse(i) ushr (32 - levels)
            if (j > i) {
                var t = real[i]
                real[i] = real[j]
                real[j] = t
                t = imag[i]
                imag[i] = imag[j]
                imag[j] = t
            }
        }
        var half = 1
        while (half < size) {
            val step = size / (half * 2)
            var start = 0
            while (start < size) {
                var k = 0
                for (j in start until start + half) {
                    val l = j + half
                    val tr = real[l] * cosTable[k] + imag[l] * sinTable[k]
                    val ti = -real[l] * sinTable[k] + imag[l] * cosTable[k]
                    real[l] = real[j] - tr
                    imag[l] = imag[j] - ti
                    real[j] += tr
                    imag[j] += ti
                    k += step
                }
                start += half * 2
            }
            half *= 2
        }
    }
}

/** O banco de filtros mel do librosa (escala de Slaney, normalização de Slaney). */
internal class MelFilters(sampleRate: Int, nFft: Int, bands: Int) {
    private val starts = IntArray(bands)
    private val weights: Array<FloatArray>

    init {
        val bins = nFft / 2 + 1
        val minMel = hzToMel(0.0)
        val maxMel = hzToMel(sampleRate / 2.0)
        val melF = DoubleArray(bands + 2) { melToHz(minMel + (maxMel - minMel) * it / (bands + 1)) }
        val freqs = DoubleArray(bins) { sampleRate / 2.0 * it / (bins - 1) }
        weights = Array(bands) { band ->
            val lowerEdge = melF[band]
            val center = melF[band + 1]
            val upperEdge = melF[band + 2]
            val norm = 2.0 / (upperEdge - lowerEdge)
            val row = DoubleArray(bins) { k ->
                val lower = (freqs[k] - lowerEdge) / (center - lowerEdge)
                val upper = (upperEdge - freqs[k]) / (upperEdge - center)
                max(0.0, min(lower, upper)) * norm
            }
            val first = row.indexOfFirst { it > 0 }.coerceAtLeast(0)
            val last = row.indexOfLast { it > 0 }.coerceAtLeast(first)
            starts[band] = first
            FloatArray(last - first + 1) { row[first + it].toFloat() }
        }
    }

    fun apply(power: FloatArray): FloatArray = FloatArray(weights.size) { band ->
        val row = weights[band]
        val start = starts[band]
        var sum = 0f
        for (i in row.indices) sum += row[i] * power[start + i]
        sum
    }

    private companion object {
        const val F_SP = 200.0 / 3
        const val MIN_LOG_HZ = 1000.0
        const val MIN_LOG_MEL = MIN_LOG_HZ / F_SP
        val LOG_STEP = ln(6.4) / 27

        fun hzToMel(hz: Double): Double = if (hz < MIN_LOG_HZ) hz / F_SP else MIN_LOG_MEL + ln(hz / MIN_LOG_HZ) / LOG_STEP

        fun melToHz(mel: Double): Double = if (mel < MIN_LOG_MEL) mel * F_SP else MIN_LOG_HZ * exp(LOG_STEP * (mel - MIN_LOG_MEL))
    }
}

/**
 * O croma de cada quadro (a força de cada uma das 12 notas, de dó a si), parecido com o
 * `chroma_stft` do librosa: cada faixa de frequência vai para a nota mais perto, com peso
 * maior perto de 880 Hz, e o quadro é dividido pela nota mais forte.
 */
internal class ChromaFilters(sampleRate: Int, nFft: Int) {
    private val weights: Array<FloatArray>

    init {
        val bins = nFft / 2 + 1
        weights = Array(12) { FloatArray(bins) }
        for (k in 1 until bins) {
            val frequency = sampleRate.toDouble() * k / nFft
            val octaves = log2(frequency / 27.5)
            val semitone = 12 * octaves
            val column = DoubleArray(12) { c ->
                // Dó fica no 0: o lá (a referência de 27,5 Hz) é a nota 9.
                var distance = (semitone - (c - 9)) % 12
                if (distance < -6) distance += 12
                if (distance >= 6) distance -= 12
                exp(-0.5 * (2 * distance).pow(2))
            }
            val norm = sqrt(column.sumOf { it * it })
            val octaveWeight = exp(-0.5 * ((octaves - 5.0) / 2.0).pow(2))
            for (c in 0 until 12) weights[c][k] = (column[c] / max(norm, 1e-12) * octaveWeight).toFloat()
        }
    }

    fun apply(power: FloatArray, out: FloatList) {
        val values = FloatArray(12)
        var top = 0f
        for (c in 0 until 12) {
            val row = weights[c]
            var sum = 0f
            for (k in row.indices) sum += row[k] * power[k]
            values[c] = sum
            if (sum > top) top = sum
        }
        for (c in 0 until 12) out.add(if (top > 0) values[c] / top else 0f)
    }
}

/**
 * Passa o som decodificado (de qualquer taxa e número de canais) para mono na taxa da
 * análise, aos pedaços: soma os canais, corta o que a taxa nova não comporta e interpola.
 */
class MonoResampler(private val inputRate: Int, private val channels: Int, private val outputRate: Int = AutoDjAnalyzer.SAMPLE_RATE) {
    private val step = inputRate.toDouble() / outputRate
    private val lowPass = if (inputRate > outputRate) {
        listOf(Biquad.lowPass(inputRate, outputRate * 0.45), Biquad.lowPass(inputRate, outputRate * 0.45))
    } else {
        emptyList()
    }
    private var previous = 0f
    /** Onde cai a próxima amostra de saída, contada a partir da amostra [previous]. */
    private var position = 0.0
    private var started = false
    private var output = FloatArray(4096)

    /** [frames] quadros intercalados de [input]; o som novo vai para [sink]. */
    fun process(input: FloatArray, frames: Int, sink: (FloatArray, Int) -> Unit) {
        val needed = (frames / step).toInt() + 2
        if (output.size < needed) output = FloatArray(needed)
        var count = 0
        for (frame in 0 until frames) {
            var sum = 0f
            for (c in 0 until channels) sum += input[frame * channels + c]
            var value = sum / channels
            for (filter in lowPass) value = filter.next(value)
            if (!started) {
                previous = value
                started = true
                continue
            }
            // As amostras de saída entre a anterior (0) e esta (1).
            while (position < 1.0) {
                output[count++] = (previous + (value - previous) * position).toFloat()
                position += step
            }
            position -= 1.0
            previous = value
        }
        if (count > 0) sink(output, count)
    }
}
