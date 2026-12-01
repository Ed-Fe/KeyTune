package io.github.edfe.keytune.playback

import android.os.Handler
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * "Tocar faixas relacionadas ao fim da playlist", como no Windows: quando a última faixa da
 * fila é do KeyTube, a rádio do YouTube Music dela entra no fim da fila, sem repetir o que
 * já está nela. Vem enquanto a última toca, para a troca não parar nem esperar, e para o
 * Próxima no fim da fila já ter para onde ir.
 */
internal class RelatedAutoplay(
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    private val account: YouTubeMusicAccount,
    private val notice: (String) -> Unit,
    private val text: (Int) -> String,
    /** Verdadeiro enquanto outra coisa cuida da fila, como a sessão AutoDJ. */
    private val busy: () -> Boolean = { false },
    /** O player para ao fim da faixa ("Tocar apenas esta faixa" ou sem reprodução automática), como no Windows. */
    private val stopsAtEnd: () -> Boolean = { false },
) {
    private val executor: ExecutorService = Executors.newSingleThreadExecutor()
    /** O vídeo cuja rádio já foi pedida, para não pedir de novo a cada evento. */
    private var requestedFor: String? = null
    @Volatile
    private var released = false

    fun onItemChanged() = maybeExtend()

    fun onQueueChanged() = maybeExtend()

    fun release() {
        released = true
        executor.shutdownNow()
    }

    private fun maybeExtend() {
        if (!settings.keyTubeAutoplayRelated || busy() || stopsAtEnd()) return
        if (player.repeatMode != Player.REPEAT_MODE_OFF) return
        val count = player.mediaItemCount
        if (count == 0 || player.currentMediaItemIndex != count - 1) return
        val last = player.getMediaItemAt(count - 1)
        val videoId = videoIdOf(last) ?: return
        if (MediaItems.isLiveStream(last)) return
        if (requestedFor == videoId) return
        requestedFor = videoId
        executor.execute {
            val found = runCatching { account.radio(videoId).items.mapNotNull(MediaItems::keyTube) }.getOrNull()
            handler.post {
                if (released || found.isNullOrEmpty()) return@post
                // A fila pode ter mudado enquanto a rádio vinha: só entra se ela ainda acaba aqui.
                val now = player.mediaItemCount
                if (now == 0 || videoIdOf(player.getMediaItemAt(now - 1)) != videoId) return@post
                val queued = (0 until now).mapNotNull { videoIdOf(player.getMediaItemAt(it)) }.toSet()
                val fresh = found.filter { item -> videoIdOf(item)?.let { it !in queued } == true }.take(MAX_ITEMS)
                if (fresh.isEmpty()) return@post
                player.addMediaItems(fresh)
                Cues.play(Cue.QUEUE_ADDED)
                notice(text(R.string.yt_autoplay_added))
            }
        }
    }

    private fun videoIdOf(item: MediaItem): String? =
        YouTubeLinks.videoId(item.requestMetadata.mediaUri?.toString() ?: item.mediaId) ?: YouTubeLinks.videoId(item.mediaId)

    private companion object {
        /** Como o `YOUTUBE_MUSIC_RADIO_FETCH_LIMIT` do Windows. */
        const val MAX_ITEMS = 50
    }
}
