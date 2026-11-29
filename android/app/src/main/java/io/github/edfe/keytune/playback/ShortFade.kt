package io.github.edfe.keytune.playback

import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import io.github.edfe.keytune.core.CrossfadeCurve

/**
 * O fade curto antes de pausar ou parar, como no KeyTune para Windows: o volume cai até o
 * silêncio em [CrossfadeCurve.SHORT_FADE_MS], em [CrossfadeCurve.SHORT_FADE_STEPS] passos,
 * e só então o player pausa; o volume volta ao normal logo depois, pronto para o play. Ao
 * retomar não há fade, igual ao Windows.
 */
@OptIn(UnstableApi::class)
internal class ShortFade(private val player: ExoPlayer, private val handler: Handler) {
    private var step = 0
    private var then: (() -> Unit)? = null

    private val tick = object : Runnable {
        override fun run() {
            step++
            if (step < CrossfadeCurve.SHORT_FADE_STEPS) {
                player.volume = CrossfadeCurve.shortFadeVolume(step)
                handler.postDelayed(this, INTERVAL_MS)
                return
            }
            val action = then
            then = null
            player.volume = 0f
            action?.invoke()
            player.volume = FULL_VOLUME
        }
    }

    /** Baixa o volume e então faz [action]; parado, faz na hora. Um pedido no meio do fade troca o que vem depois. */
    fun run(action: () -> Unit) {
        if (then != null) {
            then = action
            return
        }
        if (!player.isPlaying) {
            action()
            return
        }
        then = action
        step = 0
        handler.postDelayed(tick, INTERVAL_MS)
    }

    /** Um play no meio do fade: ele para, e o volume volta ao normal. */
    fun cancel() {
        if (then == null) return
        handler.removeCallbacks(tick)
        then = null
        player.volume = FULL_VOLUME
    }

    fun release() {
        handler.removeCallbacks(tick)
        then = null
    }

    private companion object {
        const val FULL_VOLUME = 1f
        val INTERVAL_MS = CrossfadeCurve.SHORT_FADE_MS / CrossfadeCurve.SHORT_FADE_STEPS
    }
}
