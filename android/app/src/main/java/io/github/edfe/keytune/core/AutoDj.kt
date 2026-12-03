package io.github.edfe.keytune.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * O AutoDJ, com as mesmas contas do KeyTune para Windows: a análise de cada faixa (batidas,
 * frases, tom, energia e volume), o plano da transição entre duas faixas, a escolha da
 * próxima faixa e as curvas de volume de cada perfil.
 */
object AutoDj {
    const val SMOOTH = "smooth"
    const val PARTY = "party"
    const val ELECTRONIC = "electronic"
    val PROFILES = listOf(SMOOTH, PARTY, ELECTRONIC)
    val BEAT_COUNTS = listOf(8, 16, 32)
    const val DEFAULT_PROFILE = SMOOTH
    const val DEFAULT_BEATS = 16

    /** Quantas faixas da fila, depois da atual, são comparadas para escolher a próxima. */
    const val CANDIDATES = 6

    /** A transição mais curta e a mais longa, como no Windows. */
    const val MIN_TRANSITION_MS = 500L
    const val MAX_TRANSITION_MS = 30_000L

    fun normalizeProfile(value: String?): String? = value?.trim()?.lowercase()?.takeIf { it in PROFILES }

    fun normalizeBeats(value: Int?): Int? = value?.takeIf { it in BEAT_COUNTS }
}

/** O resultado da análise de uma faixa, igual ao `AudioAnalysis` do Windows. */
data class AutoDjAnalysis(
    val bpm: Double,
    val beatsMs: List<Long>,
    val confidence: Double,
    val energy: Double,
    val musicalKey: String? = null,
    val entryMs: Long? = null,
    val exitMs: Long? = null,
    val musicalMode: String? = null,
    val keyConfidence: Double = 0.0,
    val downbeatOffset: Int = 0,
    val phraseBoundariesMs: List<Long> = emptyList(),
    val sectionBoundariesMs: List<Long> = emptyList(),
    val entryEnergy: Double? = null,
    val exitEnergy: Double? = null,
    val loudnessDb: Double? = null,
    val entryVocalProbability: Double = 0.0,
    val exitVocalProbability: Double = 0.0,
    val analysisTruncated: Boolean = false,
    val entryLoudnessDb: Double? = null,
    val exitLoudnessDb: Double? = null,
)

/** O plano de uma transição, igual ao `TransitionPlan` do Windows. */
data class TransitionPlan(
    val beatCount: Int,
    /** Onde a faixa que sai começa a misturar; sem ele, a transição é um crossfade comum. */
    val outgoingStartMs: Long?,
    val incomingStartMs: Long?,
    val tempoRatio: Double,
    val confidence: Double,
    val fallbackCrossfade: Boolean,
    val reason: String = "",
    val outgoingEndMs: Long? = null,
    val incomingBeatMs: Double = 0.0,
    val incomingGainDb: Double = 0.0,
    val vocalOverlap: Double = 0.0,
) {
    /** A duração da mistura na faixa que sai, dentro dos limites do Windows. */
    val durationMs: Long?
        get() {
            val start = outgoingStartMs ?: return null
            val end = outgoingEndMs ?: return null
            return (end - start).coerceIn(AutoDj.MIN_TRANSITION_MS, AutoDj.MAX_TRANSITION_MS)
        }
}

/** Uma faixa da fila que pode vir a seguir, com o que a escolha leva em conta. */
data class AutoDjCandidate(
    val id: String,
    val artist: String,
    val analysis: AutoDjAnalysis,
    /** A distância dela na fila: as mais próximas pesam um pouco a favor. */
    val orderIndex: Int = 0,
)

/** A faixa escolhida e o plano da transição até ela. */
data class AutoDjSelection(val candidate: AutoDjCandidate, val plan: TransitionPlan)

/** O plano das transições e a escolha da próxima faixa, como o `AutoDJPlanner` do Windows. */
class AutoDjPlanner(
    private val maxTempoAdjustment: Double = 0.06,
    private val minimumConfidence: Double = 0.18,
) {
    fun plan(outgoing: AutoDjAnalysis, incoming: AutoDjAnalysis, beats: Int = AutoDj.DEFAULT_BEATS): TransitionPlan {
        require(beats in AutoDj.BEAT_COUNTS) { "beats" }
        var count = beats
        val vocalOverlap = min(outgoing.exitVocalProbability, incoming.entryVocalProbability)
        if (vocalOverlap >= 0.55) count = 8
        val confidence = min(outgoing.confidence, incoming.confidence)
        if (outgoing.bpm <= 0 || incoming.bpm <= 0 || confidence < minimumConfidence) {
            return fallback(count, confidence, incoming, outgoing, "confiança insuficiente")
        }
        val compatibleIncoming = normalizeBpmToReference(incoming.bpm, outgoing.bpm)
        val ratio = outgoing.bpm / compatibleIncoming
        if (abs(ratio - 1) > maxTempoAdjustment) {
            return fallback(count, confidence, incoming, outgoing, "ajuste de tempo excederia o limite")
        }
        if (outgoing.analysisTruncated) return fallback(count, confidence, incoming, outgoing, "análise limitada pela duração")

        val outgoingEndIndex = if (outgoing.phraseBoundariesMs.isNotEmpty()) {
            val boundary = valueAtOrBefore(outgoing.phraseBoundariesMs, outgoing.exitMs)
            beatIndexAtOrBefore(outgoing.beatsMs, boundary)
        } else {
            val index = beatIndexAtOrBefore(outgoing.beatsMs, outgoing.exitMs)
            index - Math.floorMod(index, 4)
        }
        val outgoingStartIndex = outgoingEndIndex - count
        if (outgoingStartIndex < 0) return fallback(count, confidence, incoming, outgoing, "grade de batidas insuficiente")

        val incomingStartIndex = if (incoming.phraseBoundariesMs.isNotEmpty()) {
            val boundary = valueAtOrAfter(incoming.phraseBoundariesMs, incoming.entryMs)
            beatIndexAtOrAfter(incoming.beatsMs, boundary)
        } else {
            val index = beatIndexAtOrAfter(incoming.beatsMs, incoming.entryMs)
            index + Math.floorMod(-index, 4)
        }
        if (incomingStartIndex >= incoming.beatsMs.size) {
            return fallback(count, confidence, incoming, outgoing, "ponto de entrada indisponível")
        }
        return TransitionPlan(
            beatCount = count,
            outgoingStartMs = outgoing.beatsMs[outgoingStartIndex],
            incomingStartMs = incoming.beatsMs[incomingStartIndex],
            tempoRatio = Math.round(ratio * 100_000) / 100_000.0,
            confidence = confidence,
            fallbackCrossfade = false,
            outgoingEndMs = outgoing.beatsMs[outgoingEndIndex],
            incomingBeatMs = 60_000.0 / incoming.bpm,
            incomingGainDb = incomingGainDb(outgoing, incoming),
            vocalOverlap = vocalOverlap,
        )
    }

    /**
     * Escolhe a próxima faixa entre [candidates], como o `choose_next` do Windows: energia
     * perto da desejada, tom compatível, tempo e volume parecidos, sem repetir os últimos
     * artistas, e a ordem da fila como desempate.
     */
    fun chooseNext(
        current: AutoDjAnalysis,
        candidates: List<AutoDjCandidate>,
        recentArtists: List<String> = emptyList(),
        beats: Int = AutoDj.DEFAULT_BEATS,
        profile: String = AutoDj.DEFAULT_PROFILE,
    ): AutoDjSelection? {
        if (candidates.isEmpty()) return null
        val scored = candidates.map { it to plan(current, it.analysis, beats) }
        val recent = recentArtists.takeLast(3).map { it.lowercase() }.toSet()
        var eligible = scored.filter { it.first.artist.lowercase() !in recent }.ifEmpty { scored }
        eligible.filter { !it.second.fallbackCrossfade }.takeIf { it.isNotEmpty() }?.let { eligible = it }
        val currentEnergy = current.exitEnergy ?: current.energy
        val targetDelta = when (profile) {
            AutoDj.PARTY -> 0.08
            AutoDj.ELECTRONIC -> 0.03
            else -> 0.0
        }
        val targetEnergy = (currentEnergy + targetDelta).coerceIn(0.0, 1.0)
        return eligible.minByOrNull { (candidate, plan) ->
            val analysis = candidate.analysis
            val energyCost = abs((analysis.entryEnergy ?: analysis.energy) - targetEnergy)
            val harmonicCost = keyDistance(current.musicalKey, current.musicalMode, analysis.musicalKey, analysis.musicalMode)
            val keyUncertainty = 1.0 - analysis.keyConfidence
            val tempoCost = min(1.0, abs(plan.tempoRatio - 1.0) / 0.06)
            val loudnessDelta = if (current.loudnessDb != null && analysis.loudnessDb != null) abs(current.loudnessDb - analysis.loudnessDb) else 0.0
            val loudnessCost = min(1.0, loudnessDelta / 8.0)
            val confidenceCost = 1.0 - min(current.confidence, analysis.confidence)
            val orderCost = min(1.0, candidate.orderIndex / 8.0)
            val vocalCost = min(current.exitVocalProbability, analysis.entryVocalProbability)
            energyCost * 0.28 +
                harmonicCost * (0.23 - keyUncertainty * 0.08) +
                tempoCost * 0.16 +
                loudnessCost * 0.10 +
                confidenceCost * 0.08 +
                vocalCost * 0.12 +
                orderCost * 0.05
        }?.let { AutoDjSelection(it.first, it.second) }
    }

    private fun fallback(beats: Int, confidence: Double, incoming: AutoDjAnalysis, outgoing: AutoDjAnalysis, reason: String) =
        TransitionPlan(
            beatCount = beats,
            outgoingStartMs = null,
            incomingStartMs = incoming.entryMs,
            tempoRatio = 1.0,
            confidence = confidence,
            fallbackCrossfade = true,
            reason = reason,
            incomingGainDb = incomingGainDb(outgoing, incoming),
        )

    companion object {
        private val HALF_STEP = sqrt(2.0)
        private const val LOUDNESS_DEADBAND_DB = 2.0
        private const val MAXIMUM_TRANSITION_ATTENUATION_DB = 1.0
        val KEYS = listOf("C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B")

        /** Traz um tempo pela metade ou em dobro para a oitava mais perto de [reference]. */
        fun normalizeBpmToReference(bpm: Double, reference: Double): Double {
            if (bpm <= 0 || reference <= 0) return bpm
            var folded = bpm
            while (folded < reference / HALF_STEP) folded *= 2
            while (folded > reference * HALF_STEP) folded /= 2
            return folded
        }

        /** Quanto baixar a faixa que entra quando ela é bem mais alta que a que sai (até 1 dB). */
        fun incomingGainDb(outgoing: AutoDjAnalysis, incoming: AutoDjAnalysis): Double {
            var out = outgoing.exitLoudnessDb
            var inc = incoming.entryLoudnessDb
            if (out == null || inc == null) {
                out = outgoing.loudnessDb
                inc = incoming.loudnessDb
            }
            if (out == null || inc == null) return 0.0
            val difference = out - inc
            if (difference >= -LOUDNESS_DEADBAND_DB) return 0.0
            val attenuation = difference + LOUDNESS_DEADBAND_DB
            return Math.round(maxOf(-MAXIMUM_TRANSITION_ATTENUATION_DB, attenuation) * 100) / 100.0
        }

        /** A distância entre dois tons, de 0 (iguais ou vizinhos no círculo das quintas) a 1. */
        fun keyDistance(currentKey: String?, currentMode: String?, candidateKey: String?, candidateMode: String?): Double {
            if (currentKey !in KEYS || candidateKey !in KEYS) return 0.5
            val semitones = Math.floorMod(KEYS.indexOf(candidateKey) - KEYS.indexOf(currentKey), 12)
            if (currentMode.isNullOrEmpty() || candidateMode.isNullOrEmpty()) {
                val distance = min(semitones, 12 - semitones)
                return if (distance == 0 || distance == 5) 0.0 else min(1.0, distance / 3.0)
            }
            if (currentMode == candidateMode && semitones in setOf(0, 5, 7)) return if (semitones == 0) 0.0 else 0.12
            if ((currentMode == "major" && candidateMode == "minor" && semitones == 9) ||
                (currentMode == "minor" && candidateMode == "major" && semitones == 3)
            ) {
                return 0.05
            }
            if (semitones == 0) return 0.25
            val circleSteps = min(Math.floorMod(semitones * 7, 12), Math.floorMod(-semitones * 7, 12))
            return min(1.0, 0.25 + circleSteps / 6.0)
        }

        private fun valueAtOrBefore(values: List<Long>, position: Long?): Long? {
            if (values.isEmpty()) return position
            if (position == null) return values.last()
            return values.lastOrNull { it <= position } ?: values.first()
        }

        private fun valueAtOrAfter(values: List<Long>, position: Long?): Long? {
            if (values.isEmpty()) return position
            if (position == null) return values.first()
            return values.firstOrNull { it >= position } ?: values.last()
        }

        private fun beatIndexAtOrBefore(beats: List<Long>, position: Long?): Int {
            if (beats.isEmpty()) return -1
            if (position == null) return beats.size - 1
            for (index in beats.indices.reversed()) if (beats[index] <= position) return index
            return 0
        }

        private fun beatIndexAtOrAfter(beats: List<Long>, position: Long?): Int {
            if (beats.isEmpty() || position == null) return 0
            for (index in beats.indices) if (beats[index] >= position) return index
            return beats.size
        }
    }
}

/** Os volumes das duas faixas num ponto da transição, como o `mix_values` do Windows. */
data class MixValues(val incoming: Float, val outgoing: Float)

object AutoDjMix {
    private data class Fade(val start: Double, val end: Double)

    private val FADES = mapOf(
        AutoDj.SMOOTH to Fade(0.0, 1.0),
        AutoDj.PARTY to Fade(0.15, 0.85),
        AutoDj.ELECTRONIC to Fade(0.30, 0.70),
    )

    fun values(progress: Double, profile: String): MixValues {
        val fade = FADES[profile] ?: FADES.getValue(AutoDj.SMOOTH)
        val volume = smoothstep(progress.coerceIn(0.0, 1.0), fade.start, fade.end)
        // Como no Windows, o seno e o cosseno vão para o volume cúbico do MPV.
        return MixValues(
            CrossfadeCurve.mpvGain(sin(PI / 2 * volume)).toFloat(),
            CrossfadeCurve.mpvGain(cos(PI / 2 * volume)).toFloat(),
        )
    }

    /** O andamento da transição pela posição da faixa que sai. */
    fun progress(outgoingPositionMs: Long, plan: TransitionPlan): Double {
        val start = plan.outgoingStartMs ?: return 1.0
        val duration = plan.durationMs ?: return 1.0
        return ((outgoingPositionMs - start).toDouble() / duration).coerceIn(0.0, 1.0)
    }

    /**
     * O ganho da faixa que entra: começa em [TransitionPlan.incomingGainDb] e volta a 0 dB na
     * segunda metade da transição. Com a normalização ligada, fica em 0 dB, como no Windows.
     */
    fun incomingGain(progress: Double, plan: TransitionPlan, normalization: Boolean): Float {
        if (normalization || plan.incomingGainDb >= 0) return 1f
        val recovery = smoothstep(progress, 0.5, 1.0)
        val db = plan.incomingGainDb * (1 - recovery)
        return Math.pow(10.0, db / 20).toFloat()
    }

    /**
     * A correção de velocidade da faixa que entra para ficar no compasso da que sai, como o
     * `_correct_autodj_phase` do Windows: no máximo 1,2% para um lado ou para o outro.
     */
    fun phaseCorrection(outgoingPositionMs: Long, incomingPositionMs: Long, plan: TransitionPlan): Double {
        val outgoingStart = plan.outgoingStartMs ?: return 0.0
        val incomingStart = plan.incomingStartMs ?: return 0.0
        val beatMs = plan.incomingBeatMs
        if (beatMs <= 0) return 0.0
        val expected = incomingStart + maxOf(0L, outgoingPositionMs - outgoingStart) * plan.tempoRatio
        val error = expected - incomingPositionMs
        return (error / beatMs * 0.04).coerceIn(-0.012, 0.012)
    }

    internal fun smoothstep(value: Double, start: Double, end: Double): Double {
        if (end <= start) return if (value >= end) 1.0 else 0.0
        val x = ((value - start) / (end - start)).coerceIn(0.0, 1.0)
        return x * x * (3 - 2 * x)
    }
}

/**
 * O AutoDJ de uma playlist só: cada campo nulo segue as Preferências. Fica no arquivo da
 * playlist numa linha `#KEYTUNE-AUTODJ:`, a mesma do Windows.
 */
data class PlaylistAutoDj(
    val enabled: Boolean? = null,
    val profile: String? = null,
    val beats: Int? = null,
    val transitionSounds: Boolean? = null,
    val crossfadeSeconds: Int? = null,
) {
    val followsPreferences: Boolean
        get() = enabled == null && profile == null && beats == null && transitionSounds == null && crossfadeSeconds == null

    fun toDirective(): String {
        val parts = buildList {
            enabled?.let { add("enabled=${onOff(it)}") }
            profile?.let { add("profile=$it") }
            beats?.let { add("beats=$it") }
            transitionSounds?.let { add("sounds=${onOff(it)}") }
            crossfadeSeconds?.let { add("crossfade=$it") }
        }
        return if (parts.isEmpty()) "" else DIRECTIVE + parts.joinToString(";")
    }

    /** A linha nova no lugar da antiga, e as outras linhas do KeyTune como estavam. */
    fun applyTo(directives: List<String>): List<String> {
        val others = directives.filterNot { it.trim().startsWith(DIRECTIVE, ignoreCase = true) }
        val line = toDirective()
        return if (line.isEmpty()) others else others + line
    }

    companion object {
        const val DIRECTIVE = "#KEYTUNE-AUTODJ:"

        fun fromDirectives(directives: List<String>): PlaylistAutoDj =
            directives.firstNotNullOfOrNull(::parse) ?: PlaylistAutoDj()

        fun parse(line: String): PlaylistAutoDj? {
            val text = line.trim()
            if (!text.startsWith(DIRECTIVE, ignoreCase = true)) return null
            val values = text.substring(DIRECTIVE.length).split(';').mapNotNull { part ->
                val separator = part.indexOf('=')
                if (separator < 0) null else part.substring(0, separator).trim().lowercase() to part.substring(separator + 1).trim()
            }.toMap()
            return PlaylistAutoDj(
                enabled = bool(values["enabled"]),
                profile = AutoDj.normalizeProfile(values["profile"]),
                beats = AutoDj.normalizeBeats(values["beats"]?.toIntOrNull()),
                transitionSounds = bool(values["sounds"]),
                crossfadeSeconds = values["crossfade"]?.toIntOrNull()?.coerceIn(0, CrossfadeCurve.MAX_SECONDS),
            )
        }

        private fun onOff(value: Boolean) = if (value) "on" else "off"

        private fun bool(value: String?): Boolean? = when (value?.trim()?.lowercase()) {
            "1", "true", "on", "yes", "sim" -> true
            "0", "false", "off", "no", "nao", "não" -> false
            else -> null
        }
    }
}

/** O AutoDJ que vale para uma playlist, com as Preferências preenchendo o que ela não mudou. */
data class EffectiveAutoDj(
    val enabled: Boolean,
    val profile: String,
    val beats: Int,
    val transitionSounds: Boolean,
    val crossfadeSeconds: Int,
) {
    companion object {
        fun resolve(
            preferences: EffectiveAutoDj,
            playlist: PlaylistAutoDj?,
        ): EffectiveAutoDj {
            val own = playlist ?: return preferences
            return EffectiveAutoDj(
                enabled = own.enabled ?: preferences.enabled,
                profile = own.profile ?: preferences.profile,
                beats = own.beats ?: preferences.beats,
                transitionSounds = own.transitionSounds ?: preferences.transitionSounds,
                crossfadeSeconds = own.crossfadeSeconds ?: preferences.crossfadeSeconds,
            )
        }
    }
}
