package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Handler
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LiveReconnect
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeLinks

/**
 * Uma rádio ou live que caiu por erro de rede volta sozinha, três vezes, como no Windows.
 * Voltar a tocar devolve as três tentativas; trocar de mídia cancela a que estava marcada.
 */
internal class LiveReconnector(
    private val context: Context,
    private val player: Player,
    private val handler: Handler,
    private val notice: (String) -> Unit,
) {
    private var attempts = 0
    private var mediaId: String? = null
    private val reconnect = Runnable { reconnectLive() }

    /** Um erro do player em [item]: marca a próxima tentativa; `false` quando não é o caso ou as três já foram. */
    fun onError(item: MediaItem, errorCode: Int): Boolean =
        isLiveItem(item) && LiveReconnect.isRecoverable(errorCode) && schedule(item)

    /** Voltou a tocar: a próxima queda tem as três tentativas de novo. */
    fun onIsPlayingChanged(isPlaying: Boolean) {
        if (isPlaying) attempts = 0
    }

    fun cancel() {
        handler.removeCallbacks(reconnect)
        attempts = 0
        mediaId = null
    }

    private fun isLiveItem(item: MediaItem): Boolean =
        MediaItems.isLiveRadio(item.mediaMetadata) || MediaItems.isLiveStream(item) || player.isCurrentMediaItemLive

    /** Marca a próxima tentativa; `false` quando as três já foram (o erro é anunciado como sempre). */
    private fun schedule(item: MediaItem): Boolean {
        val delay = LiveReconnect.delayFor(attempts) ?: return false
        if (attempts == 0) notice(context.getString(R.string.live_reconnecting))
        attempts++
        mediaId = item.mediaId
        handler.removeCallbacks(reconnect)
        handler.postDelayed(reconnect, delay)
        return true
    }

    private fun reconnectLive() {
        val item = player.currentMediaItem ?: return
        // Outra mídia, ou a pessoa já tocou de novo: a tentativa não vale mais.
        if (item.mediaId != mediaId || player.playerError == null) return
        // A lista de uma live do YouTube vence: pede uma nova, como o Windows resolve a transmissão de novo.
        YouTubeLinks.videoId(item.mediaId)?.let(KeyTubeStreams::invalidate)
        if (MediaItems.isLiveStream(item) || player.isCurrentMediaItemLive) player.seekToDefaultPosition()
        player.prepare()
    }
}
