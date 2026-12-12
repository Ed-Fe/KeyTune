package io.github.edfe.keytune.playback

import android.os.Handler
import android.os.SystemClock
import androidx.media3.common.C
import androidx.media3.common.Player
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.data.LibraryMarksStore
import io.github.edfe.keytune.data.Settings

/**
 * Põe no histórico local o que tocou o bastante para contar como ouvido, como no Windows:
 * 20 segundos ou um quarto da faixa, o que vier antes. Abrir e pular não conta, e cada vez
 * que o item começa conta uma vez só. Rádios e transmissões ao vivo também entram, como no
 * Windows, depois de 20 segundos tocando: o tempo é contado no relógio, porque a posição
 * delas não diz quanto se ouviu. A música nova de uma rádio (o título do stream) não é um
 * item novo e não conta de novo. Cada reprodução guarda o tipo da mídia ([MediaItems.kindOf]).
 */
internal class HistoryTracker(
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    private val store: LibraryMarksStore,
) {
    private var recorded = false

    /** Quanto o item tocou desde que começou, para as rádios e as lives. */
    private var playedMs = 0L
    private var playingSince = NOT_PLAYING

    private val ticker = object : Runnable {
        override fun run() {
            if (!check()) handler.postDelayed(this, TICK_MS)
        }
    }

    /**
     * O item que o serviço vai trocar por uma versão dele mesmo (outro formato do mesmo stream),
     * para a troca não começar uma reprodução nova nem contar a mesma mídia duas vezes.
     */
    private var continuingId: String? = null

    fun continueAfterReplacing(mediaId: String) {
        continuingId = mediaId
    }

    fun onItemChanged(mediaId: String?, reason: Int) {
        val continuing = continuingId
        continuingId = null
        if (continuing != null && continuing == mediaId && reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED) {
            onIsPlayingChanged(player.isPlaying)
            return
        }
        recorded = false
        playedMs = 0
        playingSince = if (player.isPlaying) SystemClock.elapsedRealtime() else NOT_PLAYING
        onIsPlayingChanged(player.isPlaying)
    }

    fun onIsPlayingChanged(isPlaying: Boolean) {
        handler.removeCallbacks(ticker)
        val now = SystemClock.elapsedRealtime()
        if (isPlaying) {
            if (playingSince == NOT_PLAYING) playingSince = now
        } else if (playingSince != NOT_PLAYING) {
            playedMs += now - playingSince
            playingSince = NOT_PLAYING
        }
        if (isPlaying && !recorded) handler.postDelayed(ticker, TICK_MS)
    }

    private fun playedSoFar(): Long =
        playedMs + if (playingSince == NOT_PLAYING) 0L else SystemClock.elapsedRealtime() - playingSince

    /** Devolve true quando não há mais o que olhar neste item. */
    private fun check(): Boolean {
        if (recorded || !settings.historyEnabled) return true
        val item = player.currentMediaItem ?: return true
        if (item.mediaId.isEmpty()) return true
        if (!player.isPlaying) return true
        val live = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(item.mediaMetadata)
        val duration = if (live) 0L else (player.duration.takeIf { it != C.TIME_UNSET && it > 0 } ?: 0L)
        val position = if (live) 0L else player.currentPosition
        val heard = if (live) playedSoFar() else position
        if (heard < LibraryMarks.historyThresholdMs(duration)) return false
        recorded = true
        val metadata = item.mediaMetadata
        store.change {
            it.recordPlay(
                location = item.mediaId,
                label = MediaItems.label(metadata),
                artist = metadata.artist?.toString().orEmpty(),
                playedAt = System.currentTimeMillis(),
                positionMs = position,
                durationMs = duration,
                kind = MediaItems.kindOf(item),
                limit = settings.historyLimit,
            )
        }
        return true
    }

    fun release() {
        handler.removeCallbacks(ticker)
    }

    private companion object {
        const val TICK_MS = 2_000L
        const val NOT_PLAYING = -1L
    }
}
