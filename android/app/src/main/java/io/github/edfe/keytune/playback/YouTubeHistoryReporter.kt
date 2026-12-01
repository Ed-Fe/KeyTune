package io.github.edfe.keytune.playback

import android.os.Handler
import android.os.SystemClock
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import io.github.edfe.keytune.core.ResumePolicy
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.keytube.YouTubeWeb
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Conta ao YouTube o que tocou, como o KeyTune para Windows, com a conta conectada e a
 * opção "Salvar no histórico do YouTube" ligada: depois de 30% da faixa (no mínimo 15 e
 * no máximo 30 segundos), a faixa entra no histórico da conta. Os vídeos do YouTube comum
 * também dizem, de 30 em 30 segundos e ao sair deles, até onde foram assistidos, para a
 * barra vermelha do site e para continuar em outro aparelho.
 */
internal class YouTubeHistoryReporter(
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    private val account: YouTubeMusicAccount,
    private val web: () -> YouTubeWeb,
) {
    private val executor: ExecutorService = Executors.newSingleThreadExecutor()

    /** Uma reprodução do vídeo atual: se já tentou registrar, se conseguiu e até onde contou. */
    private inner class Tracking(val videoId: String, val watchTime: Boolean) {
        var attempted = false
        @Volatile var session: YouTubeWeb.WatchSession? = null
        var positionMs = -1L
        var lengthMs = 0L
        @Volatile var sentAt = 0L
        var sentPositionMs: Long? = null
        @Volatile var busy = false
    }

    private var tracking: Tracking? = null

    private val ticker = object : Runnable {
        override fun run() {
            check()
            if (player.isPlaying && tracking != null) handler.postDelayed(this, TICK_MS)
        }
    }

    fun onItemChanged(item: MediaItem?) {
        // O vídeo que estava tocando avisa onde parou antes de dar lugar ao próximo.
        flush()
        tracking = item?.let(::trackingFor)
        onIsPlayingChanged(player.isPlaying)
    }

    fun onIsPlayingChanged(isPlaying: Boolean) {
        handler.removeCallbacks(ticker)
        if (isPlaying) {
            if (tracking != null) handler.postDelayed(ticker, TICK_MS)
        } else {
            // Pausou ou parou: a última posição vai já, sem esperar o intervalo.
            measure()
            flush()
        }
    }

    fun release() {
        handler.removeCallbacks(ticker)
        measure()
        flush()
        executor.shutdown()
    }

    private fun trackingFor(item: MediaItem): Tracking? {
        val videoId = YouTubeLinks.videoId(item.mediaId) ?: return null
        // Só os vídeos do YouTube comum têm barra de progresso para continuar depois.
        return Tracking(videoId, watchTime = item.mediaMetadata.mediaType == MediaMetadata.MEDIA_TYPE_VIDEO)
    }

    private fun measure() {
        val current = tracking ?: return
        if (player.currentMediaItem?.let { YouTubeLinks.videoId(it.mediaId) } != current.videoId) return
        current.positionMs = player.currentPosition
        player.duration.takeIf { it != C.TIME_UNSET && it > 0 }?.let { current.lengthMs = it }
    }

    private fun check() {
        val current = tracking ?: return
        if (player.isCurrentMediaItemLive) return
        measure()
        if (!current.attempted) {
            if (!settings.youTubeSaveHistory || !account.isSignedIn) {
                current.attempted = true
                return
            }
            if (current.positionMs < thresholdMs(current.lengthMs)) return
            current.attempted = true
            register(current)
            return
        }
        if (current.session != null && SystemClock.elapsedRealtime() - current.sentAt >= WATCH_TIME_INTERVAL_MS) send(current)
    }

    /** Põe no histórico: o vídeo pelo YouTube comum (que abre o registro do tempo assistido), a música pelo YouTube Music. */
    private fun register(target: Tracking) {
        executor.execute {
            try {
                if (target.watchTime) {
                    val session = web().watchSession(target.videoId) ?: return@execute
                    session.start()
                    target.session = session
                    target.sentAt = SystemClock.elapsedRealtime()
                } else {
                    account.markPlayed(target.videoId)
                }
            } catch (exc: Exception) {
                Log.w(TAG, "YouTube history report failed", exc)
            }
        }
    }

    private fun flush() {
        val current = tracking ?: return
        if (current.session != null) send(current)
    }

    /**
     * Manda a posição: a duração inteira quando o vídeo chegou perto do fim (dentro da margem
     * de "Retomar de onde parou"), como no Windows, para a barra do site ficar cheia.
     */
    private fun send(target: Tracking) {
        val session = target.session ?: return
        if (target.busy || target.positionMs < 0) return
        val length = target.lengthMs
        val position = if (length > 0 && length - target.positionMs <= ResumePolicy.EDGE_MS) length else target.positionMs
        val sent = target.sentPositionMs
        if (sent != null && kotlin.math.abs(position - sent) < WATCH_TIME_MINIMUM_CHANGE_MS) return
        target.busy = true
        target.sentAt = SystemClock.elapsedRealtime()
        target.sentPositionMs = position
        executor.execute {
            try {
                session.watched(position / 1000.0)
            } catch (exc: Exception) {
                // O aviso seguinte leva a posição nova; um que falhou não faz falta.
                Log.w(TAG, "YouTube watch time failed", exc)
            } finally {
                target.busy = false
            }
        }
    }

    private companion object {
        const val TAG = "KeyTuneHistory"
        const val TICK_MS = 2_000L
        const val MINIMUM_MS = 15_000L
        const val MAXIMUM_MS = 30_000L
        const val FRACTION = 0.3
        const val WATCH_TIME_INTERVAL_MS = 30_000L
        const val WATCH_TIME_MINIMUM_CHANGE_MS = 5_000L

        /** Quanto precisa tocar para contar: 30% da faixa, entre 15 e 30 segundos. */
        fun thresholdMs(lengthMs: Long): Long {
            if (lengthMs <= 0) return MINIMUM_MS
            return (lengthMs * FRACTION).toLong().coerceIn(MINIMUM_MS, MAXIMUM_MS)
        }
    }
}
