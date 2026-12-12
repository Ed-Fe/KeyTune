package io.github.edfe.keytune.playback

import android.media.audiofx.DynamicsProcessing
import android.media.audiofx.Equalizer
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.annotation.OptIn
import androidx.annotation.RequiresApi
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.EffectsSetup
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.data.EqualizerPresetStore
import io.github.edfe.keytune.data.Settings

/**
 * O equalizador, o compressor e o ReplayGain, presos à sessão de áudio do player: valem
 * para tudo o que o KeyTune toca, como no Windows, e só para ele. Os efeitos especiais e a
 * normalização ficam no processador de áudio dos players, e este objeto lhes passa os ajustes.
 *
 * No Android 9 ou mais novo, o processador de dinâmica do sistema faz tudo: a curva do
 * Windows em 30 bandas finas, o compressor, o ganho do ReplayGain e o limitador que
 * evita estouro no fim. Antes do Android 9, ou num aparelho sem ele, sobra o equalizador
 * simples do sistema (em geral 5 bandas), só com a curva. Alguns aparelhos não oferecem
 * nenhum dos dois, ou os entregam a outro app de efeitos; aí o player toca normal e a
 * tela avisa.
 */
@OptIn(UnstableApi::class)
class PlayerEqualizer(
    private val settings: Settings,
    private val presets: EqualizerPresetStore,
    /** A playlist do item que está tocando, se ele veio de uma (o equalizador próprio dela vale). */
    private val playlistId: () -> String? = { null },
) {
    private var dynamics: DynamicsEngine? = null
    private var legacy: Equalizer? = null
    private var sessionId = C.AUDIO_SESSION_ID_UNSET
    private var legacyCentersHz: List<Double> = emptyList()
    private var legacyMin = 0
    private var legacyMax = 0
    private var replayGain: AudioDynamics.ReplayGainTags? = null
    /** A mídia de onde vieram as tags de [replayGain]. */
    private var replayGainMedia: String? = null
    /** A escolha aplicada por último, para a troca de faixa só mexer nos efeitos quando ela muda. */
    private var applied: EqualizerChoice? = null

    /** Prende os efeitos à sessão de áudio [audioSessionId], se ainda não estiverem nela. */
    fun attach(audioSessionId: Int) {
        if (audioSessionId == sessionId && (dynamics != null || legacy != null)) return
        release()
        sessionId = audioSessionId
        if (audioSessionId == C.AUDIO_SESSION_ID_UNSET) {
            apply()
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            dynamics = try {
                DynamicsEngine(audioSessionId)
            } catch (exc: Exception) {
                // UnsupportedOperationException, IllegalArgumentException ou RuntimeException,
                // conforme o aparelho: tenta o equalizador simples.
                Log.w(TAG, "No dynamics processing for this audio session", exc)
                null
            }
        }
        if (dynamics == null) attachLegacy(audioSessionId)
        apply()
    }

    private fun attachLegacy(audioSessionId: Int) {
        try {
            val created = Equalizer(0, audioSessionId)
            val range = created.bandLevelRange
            legacyMin = range[0].toInt()
            legacyMax = range[1].toInt()
            legacyCentersHz = (0 until created.numberOfBands).map { created.getCenterFreq(it.toShort()) / 1000.0 }
            legacy = created
        } catch (exc: Exception) {
            Log.w(TAG, "No equalizer for this audio session", exc)
            legacy = null
            legacyCentersHz = emptyList()
        }
    }

    /** As tags de ReplayGain da faixa [mediaId] que começou a tocar (nulas quando ela não tem). */
    fun setReplayGain(tags: AudioDynamics.ReplayGainTags?, mediaId: String?) {
        val mode = settings.audioReplayGainMode
        val changed = AudioDynamics.replayGainDb(tags, mode) != AudioDynamics.replayGainDb(replayGain, mode)
        replayGain = tags
        replayGainMedia = mediaId
        // Só mexe nos efeitos se o ganho muda de fato: reaplicar o equalizador da sessão a cada
        // faixa, no meio de um crossfade, mexia também na faixa que sai.
        if (changed) apply()
    }

    /**
     * A faixa mudou: se ela vem de outra playlist, com outro equalizador, aplica o dela,
     * como a troca de aba no Windows. Devolve se mudou algo.
     */
    fun onItemChanged(): Boolean {
        if (settings.effectiveEqualizer(playlistId()) == applied) return false
        apply()
        return true
    }

    /** Aplica os ajustes guardados: o equalizador da playlist que toca, ou o geral. */
    fun apply() {
        val choice = settings.effectiveEqualizer(playlistId())
        applied = choice
        val preset = presets.resolve(choice.presetId)
        val equalizerOn = choice.enabled
        val replayGainDb = AudioDynamics.replayGainDb(replayGain, settings.audioReplayGainMode)
            .takeIf { dynamics != null }
        // O efeito especial, a normalização e o mono e o eco do preset valem com ou sem a sessão
        // de áudio: eles passam pelo processador dos players (EffectsAudioProcessor). Como no
        // Windows, num arquivo com o ganho do ReplayGain a normalização fica de fora.
        AudioEffectsState.setup = EffectsSetup(
            effect = settings.audioEffect,
            mono = equalizerOn && preset.mono,
            presetEcho = preset.echo.takeIf { equalizerOn },
            normalize = settings.audioNormalization && replayGainDb == null,
        )
        try {
            dynamics?.let { engine ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    // Um compressor só: o escolhido vale mais que o do preset, que fica para quando ele está desligado.
                    val compressor = AudioDynamics.compressor(settings.audioCompressorMode)
                        ?: preset.compressor.takeIf { equalizerOn }
                    val gain = replayGainDb ?: 0.0
                    engine.apply(preset.takeIf { equalizerOn }, compressor, gain)
                }
                return
            }
            legacy?.let { eq ->
                EqualizerCurves.deviceLevels(preset, legacyCentersHz, legacyMin, legacyMax)
                    .forEachIndexed { index, level -> eq.setBandLevel(index.toShort(), level.toShort()) }
                eq.enabled = equalizerOn
            }
        } catch (exc: Exception) {
            Log.w(TAG, "Could not apply the audio effects", exc)
        }
    }

    fun putState(extras: Bundle) {
        extras.putBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE, dynamics != null || (legacy != null && legacyCentersHz.isNotEmpty()))
        extras.putBoolean(PlaybackCommands.EXTRA_EQ_DYNAMICS, dynamics != null)
        extras.putString(PlaybackCommands.EXTRA_EQ_PLAYLIST, playlistId())
        // Com o ganho da faixa, [AudioDynamics.replayGainDb] não é nulo em nenhum modo ligado:
        // é o que "Salvar cópia com os efeitos atuais" precisa para mostrar o ReplayGain.
        extras.putBoolean(PlaybackCommands.EXTRA_REPLAYGAIN_TAGGED, replayGain?.trackGainDb != null)
        extras.putString(PlaybackCommands.EXTRA_REPLAYGAIN_MEDIA, replayGainMedia)
    }

    fun release() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) dynamics?.release()
            legacy?.release()
        } catch (exc: Exception) {
            Log.w(TAG, "Could not release the audio effects", exc)
        }
        dynamics = null
        legacy = null
    }

    /** O processador de dinâmica do sistema: curva, compressor, ganho de entrada e limitador. */
    @RequiresApi(Build.VERSION_CODES.P)
    private class DynamicsEngine(audioSessionId: Int) {
        private val bandCount = EqualizerCurves.DYNAMICS_CUTOFFS_HZ.size
        private val effect: DynamicsProcessing = DynamicsProcessing(
            0,
            audioSessionId,
            DynamicsProcessing.Config.Builder(
                DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION,
                CHANNELS,
                true,
                bandCount,
                true,
                1,
                false,
                0,
                true,
            ).build(),
        )

        fun apply(preset: EqualizerCurves.Preset?, compressor: EqualizerCurves.Compressor?, inputGainDb: Double) {
            val eq = DynamicsProcessing.Eq(true, preset != null, bandCount)
            val gains = preset?.let(EqualizerCurves::dynamicsGainsDb)
            EqualizerCurves.DYNAMICS_CUTOFFS_HZ.forEachIndexed { index, cutoff ->
                val gain = gains?.get(index)?.coerceIn(MIN_BAND_DB, EqualizerCurves.GAIN_MAX_DB * 2) ?: 0.0
                eq.setBand(index, DynamicsProcessing.EqBand(preset != null, cutoff.toFloat(), gain.toFloat()))
            }
            effect.setPreEqAllChannelsTo(eq)

            val mbc = DynamicsProcessing.Mbc(true, compressor != null, 1)
            mbc.setBand(
                0,
                DynamicsProcessing.MbcBand(
                    compressor != null,
                    MBC_CUTOFF_HZ,
                    (compressor?.attackMs ?: 1.0).toFloat(),
                    (compressor?.releaseMs ?: 60.0).toFloat(),
                    (compressor?.ratio ?: 1.0).toFloat(),
                    (compressor?.thresholdDb ?: 0.0).toFloat(),
                    (compressor?.kneeDb ?: 0.0).toFloat(),
                    NOISE_GATE_DB,
                    1f,
                    0f,
                    (compressor?.makeupDb ?: 0.0).toFloat(),
                ),
            )
            effect.setMbcAllChannelsTo(mbc)

            effect.setInputGainAllChannelsTo(inputGainDb.toFloat())

            // O limitador do Windows (alimiter a 0,97) fecha a cadeia sempre que algo pode subir o som.
            val limiterOn = preset != null || compressor != null || inputGainDb > 0.0
            effect.setLimiterAllChannelsTo(
                DynamicsProcessing.Limiter(true, limiterOn, 0, LIMITER_ATTACK_MS, LIMITER_RELEASE_MS, LIMITER_RATIO, LIMITER_THRESHOLD_DB, 0f),
            )
            effect.enabled = preset != null || compressor != null || inputGainDb != 0.0
        }

        fun release() = effect.release()

        private companion object {
            const val CHANNELS = 2
            const val MIN_BAND_DB = -60.0
            const val MBC_CUTOFF_HZ = 20000f
            const val NOISE_GATE_DB = -90f
            const val LIMITER_ATTACK_MS = 5f
            const val LIMITER_RELEASE_MS = 50f
            const val LIMITER_RATIO = 10f
            /** 0,97 da escala, como no Windows. */
            const val LIMITER_THRESHOLD_DB = -0.26f
        }
    }

    private companion object {
        const val TAG = "PlayerEqualizer"
    }
}
