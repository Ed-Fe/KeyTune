package io.github.edfe.keytune.playback

import android.os.Handler
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeLinks

/**
 * O crossfade entre faixas, como no KeyTune para Windows: perto do fim da faixa, as duas
 * tocam juntas por [Settings.crossfadeSeconds] segundos, uma subindo e a outra descendo.
 *
 * O player principal (o da sessão, da notificação e das telas) passa logo para a próxima
 * faixa; um segundo player, na mesma sessão de áudio (o equalizador vale para os dois), toca
 * o fim da faixa que sai. Assim a fila, o título e a notificação mudam na hora, como no
 * Windows. O segundo player carrega o fim da faixa um pouco antes ([CrossfadeCurve.LOCAL_LEAD_MS]
 * ou [CrossfadeCurve.STREAM_LEAD_MS] para o KeyTube); se não fica pronto a tempo, a troca é a
 * comum, sem crossfade.
 *
 * Com [Settings.crossfadeOnManualChange], avançar e voltar de faixa pelos controles também
 * passa por aqui ([change]): a troca espera o segundo player ficar pronto, até o limite do
 * Windows, e então acontece com o crossfade.
 */
@OptIn(UnstableApi::class)
internal class Crossfader(
    private val main: ExoPlayer,
    private val handler: Handler,
    private val settings: Settings,
    /** Cria o segundo player, igual ao principal, sem foco de áudio próprio. */
    private val newPlayer: () -> ExoPlayer,
    /** Se a faixa atual aceita crossfade agora (não é ao vivo, nem está em repetição A-B). */
    private val allowed: () -> Boolean,
    /** A faixa que saiu pelo crossfade automático tocou até o fim. */
    private val finished: (MediaItem) -> Unit,
) {
    private enum class State { IDLE, PREPARING, RUNNING }

    private var state = State.IDLE
    private var helper: ExoPlayer? = null
    private var outgoing: MediaItem? = null
    /** No crossfade automático, a posição da faixa que sai onde as duas começam a tocar juntas. */
    private var startAtMs = 0L
    private var lengthMs = 0L
    private var deadline = 0L
    private var rampStart = 0L
    /** A troca de faixa que o usuário pediu e espera o segundo player ficar pronto. */
    private var deferred: (() -> Unit)? = null

    val isActive: Boolean get() = state != State.IDLE

    private val tick = object : Runnable {
        override fun run() {
            step()
            schedule()
        }
    }

    private val mainListener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) schedule()
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            // Uma pausa por qualquer caminho (foco de áudio, fone desligado, temporizador):
            // o segundo player não pode seguir tocando sozinho.
            if (!playWhenReady) settle()
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            if (state != State.PREPARING) return
            when {
                // A fila foi trocada: a troca pedida valia para a fila antiga e é deixada.
                reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED -> cancel()
                // A faixa mudou por outro caminho enquanto o fim dela carregava: fica a troca comum.
                deferred == null && mediaItem !== outgoing -> cancel()
            }
        }
    }

    init {
        main.addListener(mainListener)
    }

    /**
     * Uma troca de faixa pedida pelos controles. Com o crossfade manual ligado, ela espera o
     * fim da faixa atual carregar no segundo player; sem ele, acontece na hora.
     */
    fun change(action: () -> Unit) {
        if (state != State.IDLE) {
            // Uma troca no meio de outra: a anterior termina sem crossfade e esta vem em seguida.
            val pending = deferred
            if (state == State.RUNNING) finish() else cancel()
            pending?.invoke()
            action()
            return
        }
        val item = main.currentMediaItem
        val crossfadeMs = settings.crossfadeSeconds * 1000L
        if (!settings.crossfadeOnManualChange || crossfadeMs <= 0 || item == null || !main.isPlaying || !allowed()) {
            action()
            return
        }
        prepare(item, main.currentPosition, crossfadeMs)
        deferred = action
        schedule()
    }

    /** Antes de pausar ou parar: o crossfade em andamento termina, e o que só carregava é deixado. */
    fun settle() {
        when (state) {
            State.RUNNING -> finish()
            State.PREPARING -> {
                val pending = deferred
                cancel()
                pending?.invoke()
            }
            State.IDLE -> Unit
        }
    }

    fun release() {
        handler.removeCallbacks(tick)
        main.removeListener(mainListener)
        releaseHelper()
        state = State.IDLE
        deferred = null
    }

    private fun schedule() {
        handler.removeCallbacks(tick)
        when {
            state != State.IDLE -> handler.postDelayed(tick, RAMP_TICK_MS)
            main.isPlaying -> handler.postDelayed(tick, WATCH_TICK_MS)
        }
    }

    private fun step() {
        when (state) {
            State.IDLE -> watch()
            State.PREPARING -> waitForHelper()
            State.RUNNING -> ramp()
        }
    }

    /** Espera a faixa chegar perto do fim para carregar o fim dela no segundo player. */
    private fun watch() {
        val crossfadeMs = settings.crossfadeSeconds * 1000L
        if (crossfadeMs <= 0 || !main.isPlaying || !main.hasNextMediaItem()) return
        if (main.repeatMode == Player.REPEAT_MODE_ONE || main.pauseAtEndOfMediaItems || !allowed()) return
        val item = main.currentMediaItem ?: return
        val duration = main.duration
        val position = main.currentPosition
        if (!CrossfadeCurve.shouldPrepare(position, duration, crossfadeMs, leadFor(item))) return
        val startAt = (duration - crossfadeMs).coerceAtLeast(position)
        prepare(item, startAt, duration - startAt)
        startAtMs = startAt
    }

    private fun prepare(item: MediaItem, positionMs: Long, length: Long) {
        releaseHelper()
        val second = newPlayer()
        second.playbackParameters = main.playbackParameters
        second.skipSilenceEnabled = main.skipSilenceEnabled
        second.volume = 0f
        second.addListener(object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) {
                // Sem o fim da faixa no segundo player, a troca fica a comum.
                handler.post { if (helper === second) giveUp() }
            }
        })
        second.setMediaItem(item, positionMs)
        second.prepare()
        helper = second
        outgoing = item
        startAtMs = positionMs
        lengthMs = length.coerceAtLeast(1)
        deadline = SystemClock.elapsedRealtime() + timeoutFor(item)
        state = State.PREPARING
    }

    private fun waitForHelper() {
        val second = helper ?: return giveUp()
        val manual = deferred != null
        if (manual && !main.playWhenReady) return giveUp()
        if (!manual && (main.currentMediaItem !== outgoing || !main.playWhenReady || !allowed())) return cancel()
        val ready = second.playbackState == Player.STATE_READY
        if (ready && (manual || main.currentPosition >= startAtMs)) return begin(second)
        val late = !manual && main.currentPosition > startAtMs + LATE_MS
        if (late || SystemClock.elapsedRealtime() > deadline) giveUp()
    }

    /** As duas faixas passam a tocar juntas: o player principal já vai para a próxima. */
    private fun begin(second: ExoPlayer) {
        val action = deferred
        deferred = null
        val drift = main.currentPosition - second.currentPosition
        if (drift > ALIGN_MS) second.seekTo(main.currentPosition)
        second.volume = CrossfadeCurve.outgoing(0.0)
        second.play()
        main.volume = CrossfadeCurve.incoming(0.0)
        val item = outgoing
        // O estado muda antes da troca: a passagem de faixa que ela causa não cancela nada.
        rampStart = SystemClock.elapsedRealtime()
        state = State.RUNNING
        if (action != null) action() else main.seekToNextMediaItem()
        if (action == null && item != null) finished(item)
    }

    private fun ramp() {
        val second = helper
        val now = SystemClock.elapsedRealtime()
        // Enquanto a próxima faixa ainda carrega, a que sai continua inteira.
        if (second != null && main.playbackState == Player.STATE_BUFFERING) rampStart = now
        if (second != null && second.playbackState == Player.STATE_ENDED) releaseHelper()
        val progress = CrossfadeCurve.progress(now - rampStart, lengthMs)
        main.volume = CrossfadeCurve.incoming(progress)
        helper?.volume = CrossfadeCurve.outgoing(progress)
        if (progress >= 1.0) finish()
    }

    /** Termina o crossfade em andamento: a faixa nova fica no volume cheio. */
    private fun finish() {
        releaseHelper()
        main.volume = FULL_VOLUME
        state = State.IDLE
    }

    /** O segundo player não ficou pronto: a troca pedida acontece sem crossfade. */
    private fun giveUp() {
        val pending = deferred
        cancel()
        pending?.invoke()
    }

    private fun cancel() {
        releaseHelper()
        deferred = null
        if (state == State.RUNNING) main.volume = FULL_VOLUME
        state = State.IDLE
    }

    private fun releaseHelper() {
        helper?.release()
        helper = null
        outgoing = null
    }

    private fun isStream(item: MediaItem): Boolean = YouTubeLinks.videoId(item.mediaId) != null

    private fun leadFor(item: MediaItem): Long =
        if (isStream(item)) CrossfadeCurve.STREAM_LEAD_MS else CrossfadeCurve.LOCAL_LEAD_MS

    private fun timeoutFor(item: MediaItem): Long =
        if (isStream(item)) CrossfadeCurve.STREAM_TIMEOUT_MS else CrossfadeCurve.LOCAL_TIMEOUT_MS

    private companion object {
        const val FULL_VOLUME = 1f
        const val WATCH_TICK_MS = 250L
        const val RAMP_TICK_MS = 20L
        /** Quanto a faixa pode passar do ponto do crossfade antes de ele ser deixado. */
        const val LATE_MS = 500L
        /** A diferença entre os dois players a partir da qual o segundo é acertado. */
        const val ALIGN_MS = 150L
    }
}
