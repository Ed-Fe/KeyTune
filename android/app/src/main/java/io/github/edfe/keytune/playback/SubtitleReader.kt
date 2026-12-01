package io.github.edfe.keytune.playback

import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.text.CueGroup
import io.github.edfe.keytune.core.SubtitleSpeech
import io.github.edfe.keytune.data.Settings
import java.util.Locale

/**
 * "Ler legendas", como no Windows: cada fala da legenda de um arquivo local (embutida no
 * vídeo ou num arquivo ao lado, veja [SidecarSubtitles]) vira um aviso falado. YouTube, rádio
 * e podcasts ficam de fora, como lá.
 */
internal class SubtitleReader(
    private val player: Player,
    private val settings: Settings,
    private val notice: (String) -> Unit,
) {
    private val speech = SubtitleSpeech()

    /** Pede a faixa de legenda no idioma do aparelho e aceita as sem idioma marcado. */
    fun applyTrackPreference() {
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
            .setPreferredTextLanguage(Locale.getDefault().language)
            .setSelectUndeterminedTextLanguage(true)
            .build()
    }

    fun onItemChanged() = speech.reset()

    fun onSeek() = speech.noteSeek()

    fun onCues(group: CueGroup) {
        val text = group.cues.mapNotNull { it.text?.toString() }.joinToString("\n")
        val line = speech.take(text)
        if (line.isEmpty() || !settings.readSubtitles) return
        if (!isLocal(player.currentMediaItem)) return
        notice(line)
    }

    private fun isLocal(item: MediaItem?): Boolean =
        item?.localConfiguration?.uri?.scheme?.lowercase() in setOf("content", "file")
}
