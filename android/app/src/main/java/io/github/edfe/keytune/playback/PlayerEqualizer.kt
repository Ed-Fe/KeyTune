package io.github.edfe.keytune.playback

import android.media.audiofx.Equalizer
import android.os.Bundle
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.data.Settings

/**
 * O equalizador do próprio Android, preso à sessão de áudio do player. Ele vale para
 * tudo o que o KeyTune toca, como no Windows. Alguns aparelhos não o oferecem, ou o
 * entregam a outro app de efeitos; nesse caso o player toca normal e a tela avisa.
 */
@OptIn(UnstableApi::class)
class PlayerEqualizer(private val settings: Settings) {
    private var effect: Equalizer? = null
    private var sessionId = C.AUDIO_SESSION_ID_UNSET
    private var centersHz: List<Double> = emptyList()
    private var minMillibels = 0
    private var maxMillibels = 0

    /** Prende o equalizador à sessão de áudio [audioSessionId], se ainda não estiver nela. */
    fun attach(audioSessionId: Int) {
        if (audioSessionId == sessionId && effect != null) return
        release()
        sessionId = audioSessionId
        if (audioSessionId == C.AUDIO_SESSION_ID_UNSET) return
        try {
            val created = Equalizer(0, audioSessionId)
            val range = created.bandLevelRange
            minMillibels = range[0].toInt()
            maxMillibels = range[1].toInt()
            centersHz = (0 until created.numberOfBands).map { created.getCenterFreq(it.toShort()) / 1000.0 }
            effect = created
        } catch (exc: Exception) {
            // UnsupportedOperationException, IllegalArgumentException ou RuntimeException,
            // conforme o aparelho: sem equalizador, o som segue sem efeito.
            Log.w(TAG, "No equalizer for this audio session", exc)
            effect = null
            centersHz = emptyList()
        }
        apply()
    }

    /** Aplica os ajustes guardados: liga ou desliga e põe o ganho de cada banda. */
    fun apply() {
        val eq = effect ?: return
        try {
            val bands = EqualizerCurves.bandsFor(
                settings.equalizerPreset,
                settings.equalizerCustomBands,
                centersHz,
                minMillibels,
                maxMillibels,
            )
            bands.forEachIndexed { index, level -> eq.setBandLevel(index.toShort(), level.toShort()) }
            eq.enabled = settings.equalizerEnabled
        } catch (exc: Exception) {
            Log.w(TAG, "Could not apply the equalizer", exc)
        }
    }

    fun putState(extras: Bundle) {
        val available = effect != null && centersHz.isNotEmpty()
        extras.putBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE, available)
        if (!available) return
        extras.putDoubleArray(PlaybackCommands.EXTRA_EQ_CENTERS, centersHz.toDoubleArray())
        extras.putInt(PlaybackCommands.EXTRA_EQ_MIN, minMillibels)
        extras.putInt(PlaybackCommands.EXTRA_EQ_MAX, maxMillibels)
    }

    fun release() {
        effect?.let {
            try {
                it.release()
            } catch (exc: Exception) {
                Log.w(TAG, "Could not release the equalizer", exc)
            }
        }
        effect = null
    }

    private companion object {
        const val TAG = "PlayerEqualizer"
    }
}
