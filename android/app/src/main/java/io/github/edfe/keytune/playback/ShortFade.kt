package io.github.edfe.keytune.playback

import android.os.Handler
import io.github.edfe.keytune.core.CrossfadeCurve

/**
 * O fade curto antes de pausar ou parar, como no KeyTune para Windows: o som cai até o
 * silêncio em [CrossfadeCurve.SHORT_FADE_MS], em [CrossfadeCurve.SHORT_FADE_STEPS] passos,
 * e só então o player pausa; o volume volta ao normal logo depois, pronto para o play. Ao
 * retomar não há fade, igual ao Windows.
 *
 * O fade não mexe direto no volume de um player: ele passa um ganho ([setGain]) que o
 * [Crossfader] aplica a todos os players. Assim, no meio de um crossfade, a faixa que sai e a
 * que entra descem juntas, cada uma do volume em que estava, em vez de uma delas ser cortada;
 * e, com o principal só espelhando, calado, o som do player que toca a faixa desce também.
 */
internal class ShortFade(
    private val handler: Handler,
    /** Se há som saindo agora: o player principal ou algum dos players do crossfade. */
    private val sounding: () -> Boolean,
    /** Aplica o ganho do fade (1 é o volume normal, 0 o silêncio) a todos os players que tocam. */
    private val setGain: (Float) -> Unit,
) {
    private var step = 0
    private var then: (() -> Unit)? = null

    private val tick = object : Runnable {
        override fun run() {
            step++
            if (step < CrossfadeCurve.SHORT_FADE_STEPS) {
                setGain(CrossfadeCurve.shortFadeVolume(step))
                handler.postDelayed(this, INTERVAL_MS)
                return
            }
            val action = then
            then = null
            setGain(0f)
            action?.invoke()
            setGain(FULL_GAIN)
        }
    }

    /** Baixa o som e então faz [action]; sem som saindo, faz na hora. Um pedido no meio do fade troca o que vem depois. */
    fun run(action: () -> Unit) {
        if (then != null) {
            then = action
            return
        }
        if (!sounding()) {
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
        setGain(FULL_GAIN)
    }

    fun release() {
        handler.removeCallbacks(tick)
        then = null
    }

    private companion object {
        const val FULL_GAIN = 1f
        val INTERVAL_MS = CrossfadeCurve.SHORT_FADE_MS / CrossfadeCurve.SHORT_FADE_STEPS
    }
}
