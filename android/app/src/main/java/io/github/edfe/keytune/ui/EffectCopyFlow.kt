package io.github.edfe.keytune.ui

import android.content.Context
import android.net.Uri
import android.os.Bundle
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MediaItem
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.EffectCopyPlan
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * "Salvar cópia com os efeitos atuais" (a linha das opções do player e o `Ctrl+Alt+S`): só
 * para um arquivo do aparelho e com algum efeito ligado. Abre a caixa [EffectCopyDialog];
 * com uma cópia andando, diz o andamento e oferece cancelar, como o atalho da conversão.
 */
object EffectCopyFlow {
    fun open(window: MainActivity, item: MediaItem) {
        if (reportRunning(window)) return
        val address = ConversionInput.addressOf(item)
        if (address == null) {
            window.announce(window.getString(R.string.effect_copy_not_local), AnnounceKind.ERRORS)
            return
        }
        val app = window.application as KeyTuneApp
        val effects = currentEffects(window, app, item, window.hub.state)
        val active = EffectCopyPlan.active(effects)
        if (active.isEmpty()) {
            window.announce(window.getString(R.string.effect_copy_nothing_active))
            return
        }
        // O título das tags, que o player lê do arquivo quando ele começa a tocar.
        val playing = window.hub.controller?.takeIf { it.currentMediaItem?.mediaId == item.mediaId }
        val sourceTitle = (playing?.mediaMetadata?.title ?: item.mediaMetadata.title)?.toString()
        window.lifecycleScope.launch {
            val target = withContext(Dispatchers.IO) {
                ConversionInput.resolve(app, address, null, null)?.let { input -> input to folders(app, input) }
            }
            if (target == null) {
                window.announce(window.getString(R.string.effect_copy_unsupported), AnnounceKind.ERRORS)
                return@launch
            }
            if (window.isFinishing || window.isDestroyed) return@launch
            val (input, folders) = target
            val (original, stored) = folders
            EffectCopyDialog.show(
                window, EffectCopyDialog.Job(input, effects, active, sourceTitle, original, original ?: stored),
            )
        }
    }

    /**
     * Os efeitos que o player usa agora, lidos dos mesmos lugares que ele (veja
     * [EffectCopyPlan.Effects]). O equalizador é o da playlist da faixa, se ela tem um próprio.
     */
    internal fun currentEffects(context: Context, app: KeyTuneApp, item: MediaItem, state: Bundle): EffectCopyPlan.Effects {
        val settings = app.settings
        val choice = settings.effectiveEqualizer(
            MediaItems.playlistId(item) ?: state.getString(PlaybackCommands.EXTRA_EQ_PLAYLIST),
        )
        val preset = if (choice.enabled) app.equalizerPresets.resolve(choice.presetId) else null
        return EffectCopyPlan.Effects(
            pitchSemitones = settings.pitchSemitones,
            speed = settings.speed,
            equalizer = preset,
            equalizerName = preset?.let { EqualizerLabels.presetName(context, it) }.orEmpty(),
            specialEffect = settings.audioEffect,
            normalization = settings.audioNormalization,
            compressorMode = settings.audioCompressorMode,
            replayGainMode = settings.audioReplayGainMode,
            replayGainTagged = replayGainTagged(item, state),
        )
    }

    /**
     * Se o player aplica o ReplayGain de [item] com o modo ligado, como `PlayerEqualizer`
     * decide: as tags que ele leu da faixa têm o ganho da faixa e o aparelho tem o processador
     * de dinâmica (sem ele, nem o player aplica). Falso quando as tags são de outra mídia.
     */
    private fun replayGainTagged(item: MediaItem, state: Bundle): Boolean =
        state.getString(PlaybackCommands.EXTRA_REPLAYGAIN_MEDIA) == item.mediaId &&
            state.getBoolean(PlaybackCommands.EXTRA_REPLAYGAIN_TAGGED, false) &&
            state.getBoolean(PlaybackCommands.EXTRA_EQ_DYNAMICS, false)

    /**
     * Para onde a cópia pode ir sem perguntar: a pasta do arquivo original, quando o KeyTune
     * pode gravar nela, e a última pasta escolhida (a mesma "Outra pasta" da conversão), quando
     * a permissão dela continua valendo. A primeira que houver vale; sem nenhuma, a caixa pede
     * a pasta pelo seletor do Android.
     */
    private fun folders(context: Context, input: ConversionInput): Pair<Uri?, Uri?> {
        val grants = OutputFolders.writableTrees(context)
        val stored = context.getSharedPreferences(OutputFolders.PREFERENCES, 0)
            .getString(OutputFolders.KEY_TREE, null)?.let(Uri::parse)?.takeIf { it in grants }
        return OutputFolders.sameFolder(context, input, grants) to stored
    }

    /**
     * Com uma cópia andando, diz o andamento e pergunta se ela deve parar, como repetir o
     * atalho da conversão. Devolve false quando não há cópia andando.
     */
    fun reportRunning(window: MainActivity): Boolean {
        val state = EffectCopyRun.progress?.takeIf { EffectCopyRun.isRunning } ?: return false
        window.announce(EffectCopyRun.progressText(window, state))
        confirmCancel(window)
        return true
    }

    /** Pergunta antes de parar a cópia que está andando, como a conversão. */
    private fun confirmCancel(context: Context) {
        MaterialAlertDialogBuilder(context)
            .setTitle(R.string.effect_copy_cancel_title)
            .setPositiveButton(R.string.cancel) { _, _ -> EffectCopyRun.cancel() }
            .setNegativeButton(R.string.effect_copy_keep_running, null)
            .show()
    }
}
