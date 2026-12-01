package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Bundle
import android.os.Handler
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue

/**
 * O temporizador, como no KeyTune para Windows: pausa depois de um tempo combinado ou ao
 * fim da faixa atual. Ele **pausa** em vez de parar, para a posição ficar guardada, e
 * avisa quando faltam 5 minutos e quando falta 1.
 *
 * O tempo corre no relógio que não para com a tela desligada ([SystemClock.elapsedRealtime]).
 */
@OptIn(UnstableApi::class)
class SleepTimer(
    private val context: Context,
    private val player: ExoPlayer,
    private val handler: Handler,
    /** Uma frase para as telas anunciarem. */
    private val notice: (String) -> Unit,
    /** O estado mudou e precisa ir para as telas. */
    private val changed: () -> Unit,
    /** O player continua parando ao fim de cada faixa sem o temporizador ("Tocar apenas esta faixa"). */
    private val keepsPausingAtEnd: () -> Boolean = { false },
) {
    private var endAtMs: Long? = null
    private var endOfItem = false
    private var warnedFive = false
    private var warnedOne = false

    val isActive: Boolean get() = endAtMs != null || endOfItem

    /** O temporizador pausa ao fim da faixa atual. */
    val pausesAtEndOfItem: Boolean get() = endOfItem

    private val ticker = object : Runnable {
        override fun run() {
            val end = endAtMs ?: return
            val left = end - SystemClock.elapsedRealtime()
            when {
                left <= 0 -> {
                    clear()
                    player.pause()
                    notice(context.getString(R.string.sleep_done))
                    return
                }
                left <= ONE_MINUTE_MS && !warnedOne -> {
                    warnedOne = true
                    warnedFive = true
                    Cues.play(Cue.TIMER_WARNING)
                    notice(context.getString(R.string.sleep_left_one))
                }
                left <= 5 * ONE_MINUTE_MS && !warnedFive -> {
                    warnedFive = true
                    Cues.play(Cue.TIMER_WARNING)
                    notice(context.getString(R.string.sleep_left_many, 5))
                }
            }
            handler.postDelayed(this, TICK_MS)
        }
    }

    /** Liga a contagem de [minutes] minutos e devolve a frase de confirmação. */
    fun start(minutes: Int): String {
        val safe = minutes.coerceIn(1, MAX_MINUTES)
        clear()
        endAtMs = SystemClock.elapsedRealtime() + safe * ONE_MINUTE_MS
        warnedFive = safe <= 5
        warnedOne = safe <= 1
        handler.postDelayed(ticker, TICK_MS)
        changed()
        return if (safe == 1) context.getString(R.string.sleep_set_one) else context.getString(R.string.sleep_set_many, safe)
    }

    /** Pausa quando a faixa atual acabar, sem passar para a próxima nem repetir. */
    fun startAtEndOfItem(live: Boolean): String {
        if (live) return context.getString(R.string.sleep_end_of_item_live)
        clear()
        endOfItem = true
        player.pauseAtEndOfMediaItems = true
        changed()
        return context.getString(R.string.sleep_set_end_of_item)
    }

    fun cancel(): String {
        val wasActive = isActive
        clear()
        return context.getString(if (wasActive) R.string.sleep_cancelled else R.string.sleep_none)
    }

    /** O player parou sozinho no fim de uma faixa, ou a fila acabou. */
    fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
        if (endOfItem && !playWhenReady && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) finishAtEndOfItem()
    }

    fun onPlaybackStateChanged(state: Int) {
        if (endOfItem && state == Player.STATE_ENDED) finishAtEndOfItem()
    }

    private fun finishAtEndOfItem() {
        clear()
        notice(context.getString(R.string.sleep_done_end_of_item))
    }

    fun putState(extras: Bundle) {
        endAtMs?.let { extras.putLong(PlaybackCommands.EXTRA_SLEEP_AT, it) }
        extras.putBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, endOfItem)
    }

    fun release() {
        handler.removeCallbacks(ticker)
    }

    private fun clear() {
        handler.removeCallbacks(ticker)
        endAtMs = null
        if (endOfItem) player.pauseAtEndOfMediaItems = keepsPausingAtEnd()
        endOfItem = false
        changed()
    }

    companion object {
        const val ONE_MINUTE_MS = 60_000L
        const val MAX_MINUTES = 720
        private const val TICK_MS = 1_000L
    }
}
