package io.github.edfe.keytune.playback

import android.os.Handler
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.data.LibraryMarksStore
import io.github.edfe.keytune.data.Settings

/**
 * Põe no histórico local o que tocou o bastante para contar como ouvido, como no Windows:
 * 20 segundos ou um quarto da faixa, o que vier antes. Abrir e pular não conta, e cada vez
 * que a faixa começa conta uma vez só. Rádios ficam de fora: têm a lista "Ouvidas
 * recentemente" delas.
 */
internal class HistoryTracker(
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    private val store: LibraryMarksStore,
) {
    private var recorded = false

    private val ticker = object : Runnable {
        override fun run() {
            if (!check()) handler.postDelayed(this, TICK_MS)
        }
    }

    fun onItemChanged() {
        recorded = false
        onIsPlayingChanged(player.isPlaying)
    }

    fun onIsPlayingChanged(isPlaying: Boolean) {
        handler.removeCallbacks(ticker)
        if (isPlaying && !recorded) handler.postDelayed(ticker, TICK_MS)
    }

    /** Devolve true quando não há mais o que olhar nesta faixa. */
    private fun check(): Boolean {
        if (recorded || !settings.historyEnabled) return true
        val item = player.currentMediaItem ?: return true
        if (!counts(item)) return true
        if (!player.isPlaying) return true
        val duration = player.duration.takeIf { it != C.TIME_UNSET && it > 0 } ?: 0L
        val position = player.currentPosition
        if (position < LibraryMarks.historyThresholdMs(duration)) return false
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
                limit = settings.historyLimit,
            )
        }
        return true
    }

    private fun counts(item: MediaItem): Boolean =
        item.mediaId.isNotEmpty() && !player.isCurrentMediaItemLive &&
            item.mediaMetadata.mediaType != MediaMetadata.MEDIA_TYPE_RADIO_STATION

    fun release() {
        handler.removeCallbacks(ticker)
    }

    private companion object {
        const val TICK_MS = 2_000L
    }
}
