package io.github.edfe.keytune.playback

import android.os.Handler
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import io.github.edfe.keytune.core.AutoDjMix
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.TransitionPlan
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeLinks
import kotlin.math.abs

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
 * passa por aqui ([change]): a faixa atual segue tocando enquanto o segundo player a carrega
 * um pouco à frente, e a troca acontece com o crossfade quando ele chega lá, até o limite do
 * Windows.
 *
 * A passagem não tem buraco: o segundo player começa a tocar em silêncio, alinhado com o
 * principal, e só quando o som dele já está saindo os volumes trocam de mão ([handOff]).
 *
 * Com o AutoDJ ([AutoDjEngine]), a transição segue o plano dele, como no Windows: começa na
 * batida marcada da faixa que sai, a que entra começa na fronteira de frase dela, no tempo da
 * que sai e acertando o compasso a cada 100 ms, e os volumes seguem a curva do perfil pela
 * posição da faixa que sai.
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
    /** O AutoDJ, com as transições planejadas e o crossfade de cada playlist. */
    private val autoDj: AutoDjEngine? = null,
    /** Uma transição do AutoDJ começou ou terminou (o pular silêncio fica de fora nela). */
    private val mixChanged: () -> Unit = {},
) {
    /**
     * IDLE: nada. PREPARING: o segundo player carrega. STARTING: ele toca em silêncio, à espera
     * do som sair. RUNNING: as duas faixas tocam juntas, uma subindo e a outra descendo.
     */
    private enum class State { IDLE, PREPARING, STARTING, RUNNING }

    private var state = State.IDLE
    private var helper: ExoPlayer? = null
    private var outgoing: MediaItem? = null
    /** No crossfade automático, a posição da faixa que sai onde as duas começam a tocar juntas. */
    private var startAtMs = 0L
    private var lengthMs = 0L
    private var deadline = 0L
    private var rampStart = 0L
    /** Desde quando a faixa que entra toca no crossfade comum (null enquanto ela carrega). */
    private var incomingStartedAt: Long? = null
    /** Em STARTING: onde o segundo player estava ao começar a tocar, e até quando esperar. */
    private var helperStartMs = 0L
    private var startDeadline = 0L
    private var alignments = 0
    /** A troca de faixa que o usuário pediu e espera o segundo player ficar pronto. */
    private var deferred: (() -> Unit)? = null
    /** A transição do AutoDJ em preparo ou em andamento. */
    private var mix: AutoDjTransition? = null
    /** A velocidade escolhida pelo usuário, que volta ao fim da transição do AutoDJ. */
    private var baseSpeed = 1f
    private var lastCorrectionAt = 0L
    private var syncSeeks = 0

    /** Se a transição do AutoDJ está mexendo na velocidade do player principal. */
    var drivesSpeed = false
        private set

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
            if (state != State.PREPARING && state != State.STARTING) return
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
        val crossfadeMs = crossfadeMs()
        if (!settings.crossfadeOnManualChange || crossfadeMs <= 0 || item == null || !main.isPlaying || !allowed()) {
            action()
            return
        }
        // As duas começam juntas um pouco à frente; até lá, a faixa atual segue no principal.
        val startAt = main.currentPosition + manualLeadFor(item)
        val duration = main.duration
        if (duration != C.TIME_UNSET && startAt + MIN_REMAINING_MS >= duration) {
            action()
            return
        }
        // Perto do fim, o crossfade cabe no que sobra da faixa, para ela não acabar ainda alta.
        prepare(item, startAt, if (duration == C.TIME_UNSET) crossfadeMs else minOf(crossfadeMs, duration - startAt))
        deferred = action
        schedule()
    }

    /** Antes de pausar ou parar: o crossfade em andamento termina, e o que só carregava é deixado. */
    fun settle() {
        when (state) {
            State.RUNNING -> finish()
            State.PREPARING, State.STARTING -> {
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
        mix = null
        drivesSpeed = false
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
            State.STARTING -> waitForSound()
            State.RUNNING -> ramp()
        }
    }

    /** O crossfade da playlist que está tocando, ou o das Preferências. */
    private fun crossfadeMs(): Long = (autoDj?.effective()?.crossfadeSeconds ?: settings.crossfadeSeconds) * 1000L

    /** Espera a faixa chegar perto do fim para carregar o fim dela no segundo player. */
    private fun watch() {
        if (!main.isPlaying || !main.hasNextMediaItem()) return
        if (main.repeatMode == Player.REPEAT_MODE_ONE || main.pauseAtEndOfMediaItems || !allowed()) return
        val item = main.currentMediaItem ?: return
        val position = main.currentPosition
        val next = main.getMediaItemAt(main.nextMediaItemIndex)
        autoDj?.transitionFor(item, next)?.let { ready ->
            val plan = ready.plan
            val start = plan.outgoingStartMs
            val length = plan.durationMs
            if (!plan.fallbackCrossfade && start != null && length != null && plan.incomingStartMs != null) {
                if (position < start - leadFor(item)) return
                // Depois do ponto (o usuário avançou a faixa), fica o crossfade comum.
                if (position <= start + LATE_MS) {
                    prepare(item, start, length)
                    mix = ready
                    return
                }
            }
        }
        val crossfadeMs = crossfadeMs()
        if (crossfadeMs <= 0) return
        val duration = main.duration
        if (!CrossfadeCurve.shouldPrepare(position, duration, crossfadeMs, leadFor(item))) return
        // Começa com a folga do Windows, para a faixa que sai terminar de descer antes de acabar.
        val startAt = CrossfadeCurve.startPosition(duration, crossfadeMs).coerceAtLeast(position)
        prepare(item, startAt, minOf(crossfadeMs, duration - startAt))
        startAtMs = startAt
    }

    private fun prepare(item: MediaItem, positionMs: Long, length: Long) {
        releaseHelper()
        mix = null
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
        if (!main.playWhenReady) return giveUp()
        // A faixa terminou ou mudou por outro caminho: a troca pedida já não vale.
        if (main.currentMediaItem !== outgoing) return cancel()
        if (!manual && !allowed()) return cancel()
        val ready = second.playbackState == Player.STATE_READY
        if (ready && main.currentPosition >= startAtMs) return begin(second)
        // No automático, a faixa acaba logo: atrasado demais, fica a troca comum. Na troca
        // manual o segundo player ainda se alinha em silêncio ([waitForSound]).
        val late = !manual && main.currentPosition > startAtMs + LATE_MS
        if (late || SystemClock.elapsedRealtime() > deadline) giveUp()
    }

    /** O segundo player começa a tocar em silêncio; o principal segue com o volume cheio. */
    private fun begin(second: ExoPlayer) {
        if (main.currentPosition - second.currentPosition > ALIGN_MS) second.seekTo(main.currentPosition)
        second.volume = 0f
        second.play()
        helperStartMs = second.currentPosition
        startDeadline = SystemClock.elapsedRealtime() + START_TIMEOUT_MS
        alignments = 0
        state = State.STARTING
    }

    /**
     * Espera o som do segundo player sair de verdade (a posição dele andar) e ele estar no
     * mesmo ponto do principal; um desvio grande é acertado com ele ainda em silêncio.
     */
    private fun waitForSound() {
        val second = helper ?: return giveUp()
        if (!main.playWhenReady) return giveUp()
        if (main.currentMediaItem !== outgoing) return cancel()
        val sounding = second.isPlaying && second.currentPosition > helperStartMs
        val drift = main.currentPosition - second.currentPosition
        if (sounding && abs(drift) > ALIGN_MS && alignments < MAX_ALIGNMENTS) {
            alignments++
            second.seekTo(main.currentPosition)
            helperStartMs = main.currentPosition
            return
        }
        if (sounding) return handOff(second)
        if (SystemClock.elapsedRealtime() > startDeadline) {
            if (second.playbackState == Player.STATE_READY) handOff(second) else giveUp()
        }
    }

    /** Os volumes trocam de mão: o principal vai para a próxima, e a que sai segue no segundo. */
    private fun handOff(second: ExoPlayer) {
        val action = deferred
        deferred = null
        val ready = mix
        if (ready != null && action == null) return startMix(second, ready)
        mix = null
        second.volume = CrossfadeCurve.outgoing(0.0)
        main.volume = CrossfadeCurve.incoming(0.0)
        val item = outgoing
        // O estado muda antes da troca: a passagem de faixa que ela causa não cancela nada.
        rampStart = SystemClock.elapsedRealtime()
        incomingStartedAt = null
        state = State.RUNNING
        if (action != null) action() else main.seekToNextMediaItem()
        if (action == null && item != null) finished(item)
    }

    /**
     * A transição do AutoDJ começa: a próxima faixa entra no ponto de entrada dela, no tempo
     * da que sai, e o efeito de DJ toca, se ligado.
     */
    private fun startMix(second: ExoPlayer, ready: AutoDjTransition) {
        val plan = ready.plan
        val item = outgoing
        baseSpeed = main.playbackParameters.speed
        drivesSpeed = true
        syncSeeks = 0
        lastCorrectionAt = 0L
        second.volume = AutoDjMix.values(0.0, ready.profile).outgoing
        main.volume = 0f
        rampStart = SystemClock.elapsedRealtime()
        state = State.RUNNING
        main.seekTo(main.nextMediaItemIndex, plan.incomingStartMs ?: 0L)
        main.setPlaybackSpeed(baseSpeed * plan.tempoRatio.toFloat())
        mixChanged()
        if (ready.sounds) autoDj?.playSound(ready.profile)
        if (item != null) finished(item)
    }

    /** Os volumes pela posição da faixa que sai e o compasso da que entra, a cada passo. */
    private fun rampMix(ready: AutoDjTransition) {
        val plan = ready.plan
        val now = SystemClock.elapsedRealtime()
        var second = helper
        if (second != null && second.playbackState == Player.STATE_ENDED) {
            releaseHelper()
            second = null
        }
        val length = plan.durationMs ?: 1L
        val progress = if (second != null) {
            AutoDjMix.progress(second.currentPosition, plan)
        } else {
            // A faixa que sai acabou antes do fim do plano: o resto segue pelo relógio.
            CrossfadeCurve.progress(((now - rampStart) * baseSpeed).toLong(), length)
        }
        val values = AutoDjMix.values(progress, ready.profile)
        main.volume = values.incoming * AutoDjMix.incomingGain(progress, plan, settings.audioNormalization)
        second?.volume = values.outgoing
        if (second != null && main.playbackState == Player.STATE_READY && now - lastCorrectionAt >= PHASE_TICK_MS) {
            lastCorrectionAt = now
            correctPhase(second.currentPosition, plan)
        }
        if (progress >= 1.0) finish()
    }

    /**
     * Mantém a faixa que entra no compasso da que sai: um empurrão de até 1,2% na velocidade,
     * como no Windows, ou um salto quando ela ficou para trás de vez (ao carregar, por exemplo).
     */
    private fun correctPhase(outgoingPositionMs: Long, plan: TransitionPlan) {
        val outgoingStart = plan.outgoingStartMs ?: return
        val incomingStart = plan.incomingStartMs ?: return
        val expected = incomingStart + maxOf(0L, outgoingPositionMs - outgoingStart) * plan.tempoRatio
        val actual = main.currentPosition
        if (abs(expected - actual) > plan.incomingBeatMs * 2 && syncSeeks < MAX_SYNC_SEEKS) {
            syncSeeks++
            main.seekTo(expected.toLong())
            return
        }
        val correction = AutoDjMix.phaseCorrection(outgoingPositionMs, actual, plan)
        val speed = (baseSpeed * plan.tempoRatio * (1 + correction)).toFloat()
        if (abs(main.playbackParameters.speed - speed) > 0.0005f) main.setPlaybackSpeed(speed)
    }

    /** Fim da transição do AutoDJ: a faixa nova volta à velocidade do usuário. */
    private fun endMix() {
        mix = null
        if (!drivesSpeed) return
        main.setPlaybackSpeed(baseSpeed)
        drivesSpeed = false
        mixChanged()
    }

    /**
     * Os volumes do crossfade comum a cada passo. A faixa que entra sobe pelo relógio desde
     * que o som dela saiu (enquanto ela carrega, a que sai continua inteira); a que sai desce
     * junto, mas sem nunca passar do fim dela ainda alta: chega ao silêncio quando acaba.
     */
    private fun ramp() {
        mix?.let { return rampMix(it) }
        val now = SystemClock.elapsedRealtime()
        if (helper?.playbackState == Player.STATE_ENDED) releaseHelper()
        if (incomingStartedAt == null && main.isPlaying) incomingStartedAt = now
        val second = helper
        val volumes = CrossfadeCurve.volumes(
            incomingElapsedMs = incomingStartedAt?.let { now - it },
            outgoingRemainingMs = second?.let(::remainingMs),
            lengthMs = lengthMs,
        )
        main.volume = volumes.incoming
        second?.volume = volumes.outgoing
        if (volumes.done) finish()
    }

    /** Quanto falta da faixa no segundo player, em tempo real (na velocidade dele), ou null se não se sabe. */
    private fun remainingMs(player: ExoPlayer): Long? {
        val duration = player.duration
        if (duration == C.TIME_UNSET) return null
        val speed = player.playbackParameters.speed.takeIf { it > 0f } ?: 1f
        return ((duration - player.currentPosition).coerceAtLeast(0L) / speed).toLong()
    }

    /** Termina o crossfade em andamento: a faixa nova fica no volume cheio. */
    private fun finish() {
        releaseHelper()
        main.volume = FULL_VOLUME
        endMix()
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
        endMix()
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

    private fun manualLeadFor(item: MediaItem): Long =
        if (isStream(item)) CrossfadeCurve.MANUAL_STREAM_LEAD_MS else CrossfadeCurve.MANUAL_LOCAL_LEAD_MS

    private fun timeoutFor(item: MediaItem): Long =
        if (isStream(item)) CrossfadeCurve.STREAM_TIMEOUT_MS else CrossfadeCurve.LOCAL_TIMEOUT_MS

    private companion object {
        const val FULL_VOLUME = 1f
        const val WATCH_TICK_MS = 250L
        const val RAMP_TICK_MS = 20L
        /** Quanto a faixa pode passar do ponto do crossfade antes de ele ser deixado. */
        const val LATE_MS = 500L
        /** A diferença entre os dois players a partir da qual o segundo é acertado. */
        const val ALIGN_MS = 60L
        /** Quantas vezes o segundo player é acertado em silêncio antes de seguir assim mesmo. */
        const val MAX_ALIGNMENTS = 2
        /** Quanto o segundo player tem para o som sair depois de começar a tocar. */
        const val START_TIMEOUT_MS = 1_500L
        /** Na troca manual, o mínimo que precisa sobrar da faixa para o crossfade valer a pena. */
        const val MIN_REMAINING_MS = 1_000L
        /** De quanto em quanto a faixa que entra é acertada no compasso, como no Windows. */
        const val PHASE_TICK_MS = 100L
        /** Quantos saltos a faixa que entra pode dar para voltar ao compasso numa transição. */
        const val MAX_SYNC_SEEKS = 2
    }
}
