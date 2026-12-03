package io.github.edfe.keytune.playback

import android.os.Handler
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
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
 * tocam juntas por [Settings.crossfadeSeconds] segundos, uma subindo e a outra descendo, na
 * curva do Windows ([CrossfadeCurve]).
 *
 * Como no Windows, cada faixa toca num player só, do começo ao fim, e é decodificada uma vez
 * só; a música do KeyTube que o player que toca já começou a baixar é lida do cache pelo outro
 * ([StreamCache]), sem baixar de novo. Há dois players ([SwitchingPlayer]): a faixa que entra
 * carrega no que está livre, com uma cópia da fila, no ponto em que entra, enquanto a que sai
 * segue onde está, sem nenhum salto. Quando a que entra começa a soar, ela passa a ser a do
 * serviço (a fila, o título, a notificação, os controles, o locutor), e a que sai continua
 * sozinha no outro player, descendo, até acabar. Antes, a faixa que saía passava de um player
 * para o outro por um salto até a mesma posição; o salto do Media3 não é exato (MP3 VBR,
 * quadros de AAC e FLAC), e a mesma música, alta, tocada nos dois por um instante, soava como
 * uma picotada.
 *
 * Com [Settings.crossfadeOnManualChange], avançar e voltar de faixa pelos controles também
 * passa por aqui ([change]): a faixa escolhida carrega no outro player, e o crossfade começa
 * assim que ela fica pronta; se ela não carrega a tempo, a troca é a comum.
 *
 * Com o AutoDJ ([AutoDjEngine]), a transição segue o plano dele, como no Windows: começa na
 * batida marcada da faixa que sai, a que entra começa na fronteira de frase dela, no tempo da
 * que sai e acertando o compasso a cada 100 ms, e os volumes seguem a curva do perfil pela
 * posição da faixa que sai.
 *
 * Pausar no meio do crossfade não corta a faixa que sai: o fade curto ([ShortFade]) desce
 * as duas juntas, cada uma do volume em que está ([setFadeGain]); a que sai pausa com a outra
 * e a transição espera ([hold]). No play, as duas seguem juntas de onde pararam.
 *
 * Uma faixa mostrada com a imagem do vídeo fica fora: a imagem não passa de um player para o
 * outro no meio da faixa.
 */
@OptIn(UnstableApi::class)
internal class Crossfader(
    private val players: SwitchingPlayer,
    private val handler: Handler,
    private val settings: Settings,
    /** Se a faixa atual aceita crossfade agora (não é ao vivo, nem está em repetição A-B). */
    private val allowed: () -> Boolean,
    /** Se a faixa é mostrada com a imagem do vídeo (aí ela fica fora do crossfade). */
    private val showsVideo: (MediaItem) -> Boolean,
    /** O AutoDJ, com as transições planejadas e o crossfade de cada playlist. */
    private val autoDj: AutoDjEngine? = null,
    /** Uma transição do AutoDJ começou ou terminou (o pular silêncio fica de fora nela). */
    private val mixChanged: () -> Unit = {},
    /** O crossfade em andamento terminou: a faixa do serviço toca sozinha, no volume cheio. */
    private val fadeEnded: () -> Unit = {},
) {
    /** O lugar de uma troca de faixa pedida pelos controles: o item da fila e a posição nele. */
    data class Target(val index: Int, val positionMs: Long = C.TIME_UNSET)

    /**
     * IDLE: nenhum crossfade. PREPARING: a faixa que entra carrega no outro player.
     * RUNNING: as duas tocam juntas, a que entra já como a do serviço.
     */
    private enum class State { IDLE, PREPARING, RUNNING }

    private var state = State.IDLE

    /** A faixa que sai, tocando sozinha no outro player até acabar (só em RUNNING). */
    private var outgoing: ExoPlayer? = null
    /** A faixa que entra, carregando no outro player (PREPARING). */
    private var incomingItem: MediaItem? = null
    /** Se a transição é a do fim da faixa, e não uma troca pedida pelos controles. */
    private var automatic = false
    /** A troca pedida pelos controles, feita sem crossfade se a faixa escolhida não carregar. */
    private var requested: (() -> Unit)? = null

    /** Na transição automática, a posição da faixa que sai onde as duas começam juntas. */
    private var startAtMs = 0L
    private var lengthMs = 0L
    private var deadline = 0L
    private var rampStart = 0L
    /** Quanto a faixa que entra já tocou de fato (null enquanto ela não saiu). */
    private var incomingPlayedMs: Long? = null
    private var lastRampAt = 0L
    /** A que entra travou: o crossfade segue pelo relógio até o fim. */
    private var stuck = false
    /**
     * Quando o crossfade começou a fechar depressa (um salto no meio do AutoDJ, outra faixa
     * escolhida): a que sai desce e a do serviço sobe em [CLOSE_MS]; 0 fora disso.
     */
    private var closingAt = 0L
    private var closeFromIncoming = 0f
    private var closeFromOutgoing = 0f
    /**
     * A passagem (faixa que toca, próxima) cujo crossfade não deu certo (atrasou ou falhou):
     * ela fica com a troca comum, sem carregar de novo a cada passo.
     */
    private var declined: Pair<String, String>? = null

    /** A transição do AutoDJ em preparo ou em andamento. */
    private var mix: AutoDjTransition? = null
    /** O andamento da transição do AutoDJ, que só sobe. */
    private var mixProgress = 0.0
    /** A velocidade escolhida pelo usuário, que volta ao fim da transição do AutoDJ. */
    private var baseSpeed = 1f
    private var lastCorrectionAt = 0L
    private var syncSeeks = 0

    /** O volume do crossfade de cada faixa, antes do fade curto e do silêncio do SponsorBlock. */
    private var activeLevel = FULL_VOLUME
    private var outgoingLevel = 0f
    /** O ganho do fade curto de pausar e parar, sobre os dois players. */
    private var fadeGain = 1f
    /** Zero num trecho que o SponsorBlock silencia, na faixa do serviço. */
    private var muteGain = 1f
    /** O silêncio do SponsorBlock da faixa que sai, guardado quando a que entra passa a ser a do serviço. */
    private var outgoingMute = 1f

    /** Quando uma pausa segurou a faixa que sai e o crossfade ([hold]); 0 quando nada está parado. */
    private var heldAt = 0L

    /** Se o crossfade está mexendo no player do serviço agora ([own]). */
    private var changing = false
    /** Saltos do próprio crossfade no player do serviço cujo aviso ainda não chegou. */
    private var ownSeeks = 0

    /** Se a transição do AutoDJ está mexendo na velocidade. */
    var drivesSpeed = false
        private set

    /** Se as duas faixas tocam juntas agora. */
    val isMixing: Boolean get() = state == State.RUNNING

    /**
     * Se a faixa do serviço ainda sobe no crossfade, pelo caminho dele: o fecho rápido de uma
     * faixa escolhida no meio ([close]) não conta, porque acaba antes de o locutor entrar.
     */
    val isFadingIn: Boolean get() = state == State.RUNNING && closingAt == 0L

    /** Se a faixa que sai ainda soa no outro player: o fade de pausar tem o que descer. */
    val outgoingSounding: Boolean
        get() = heldAt == 0L && outgoing?.isPlaying == true

    /**
     * Se a troca de faixa de agora é a do próprio crossfade (a faixa que entra passando a ser a
     * do serviço): o serviço não leva essa faixa ao ponto onde ela tinha parado.
     */
    val isOwnChange: Boolean get() = changing

    private val tick = object : Runnable {
        override fun run() {
            step()
            schedule()
        }
    }

    /** Ouve o player do serviço: passa, com os outros ouvintes, para o player que toca. */
    private val activeListener = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) schedule()
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (!changing) followPause()
        }

        override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) {
            if (!changing) followPause()
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            declined = null
        }

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason != Player.DISCONTINUITY_REASON_SEEK) return
            if (ownSeeks > 0) {
                ownSeeks--
                return
            }
            if (changing || oldPosition.mediaItemIndex != newPosition.mediaItemIndex) return
            seekedInPlace()
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (changing) return
            when (playbackState) {
                // Parado ou com erro: nada segue tocando por fora.
                Player.STATE_IDLE -> stopAll()
                // A fila acabou: a que entra acabou junto (era curta), ou a que carregava não entra mais.
                Player.STATE_ENDED -> if (state == State.RUNNING) finishFade() else if (state == State.PREPARING) abandon()
            }
        }

        override fun onPlaybackParametersChanged(playbackParameters: PlaybackParameters) {
            // A velocidade ou o tom mudados pelo usuário valem para as duas faixas.
            if (changing || drivesSpeed) return
            if (state == State.PREPARING) players.standby.playbackParameters = playbackParameters
            outgoing?.playbackParameters = playbackParameters
        }

        override fun onSkipSilenceEnabledChanged(skipSilenceEnabled: Boolean) {
            if (state == State.PREPARING) players.standby.skipSilenceEnabled = skipSilenceEnabled
        }
    }

    /** Ouve a faixa que entra enquanto ela carrega no outro player. */
    private val incomingListener = object : Player.Listener {
        override fun onPlayerError(error: PlaybackException) {
            handler.post {
                if (state != State.PREPARING) return@post
                if (automatic) decline()
                giveUp()
            }
        }
    }

    /** Ouve a faixa que sai, sozinha no outro player. */
    private val outgoingListener = object : Player.Listener {
        override fun onPlayerError(error: PlaybackException) {
            // Ela para; o crossfade segue pelo relógio, e a que entra sobe até o fim.
            handler.post { if (state == State.RUNNING) stopOutgoing() }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_ENDED) handler.post { schedule() }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            // Ela não tem mais o foco de áudio, que passou à faixa do serviço; se ainda assim
            // uma perda de foco a parou na troca, ela volta, enquanto a do serviço toca.
            if (playWhenReady || reason != Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS) return
            handler.post {
                val leaving = outgoing ?: return@post
                if (state == State.RUNNING && heldAt == 0L && players.playWhenReady && !leaving.playWhenReady) leaving.play()
            }
        }
    }

    init {
        players.addListener(activeListener)
        // A fila trocada inteira (outra playlist): a faixa que carregava não é mais a próxima.
        players.onQueueReplaced = { if (state == State.PREPARING) abandon() }
    }

    /**
     * Uma troca de faixa pedida pelos controles, para [target]. Com o crossfade manual ligado,
     * a faixa escolhida carrega no outro player e entra com o crossfade; sem ele, [action]
     * troca na hora.
     */
    fun change(target: () -> Target?, action: () -> Unit) {
        if (state != State.IDLE) {
            // Uma troca no meio de outra: a anterior termina já (a faixa que sai desce depressa,
            // sem corte), e esta vem em seguida, sem crossfade.
            if (state == State.RUNNING) close() else settle()
            action()
            return
        }
        val crossfadeMs = crossfadeMs()
        val item = players.currentMediaItem
        val wanted = target()
        if (!settings.crossfadeOnManualChange || crossfadeMs <= 0 || item == null || wanted == null ||
            wanted.index !in 0 until players.mediaItemCount || !players.playWhenReady || !players.isPlaying ||
            !allowed() || showsVideo(item)
        ) {
            action()
            return
        }
        val next = players.getMediaItemAt(wanted.index)
        val remaining = remainingMs(players)
        if (showsVideo(next) || (remaining != null && remaining < MIN_REMAINING_MS)) {
            action()
            return
        }
        // Perto do fim, o crossfade cabe no que sobra da faixa, para ela não acabar ainda alta.
        val length = if (remaining == null) crossfadeMs else minOf(crossfadeMs, remaining)
        val position = wanted.positionMs.takeIf { it != C.TIME_UNSET } ?: 0L
        prepare(wanted.index, next, position, length, automatic = false, startAt = 0L)
        requested = action
        schedule()
    }

    /**
     * Antes do fade curto de pausar ou parar: a faixa que só carregava é deixada (a troca
     * pedida acontece já); o crossfade em andamento fica, e o fade desce as duas juntas
     * ([setFadeGain]). Pausadas, elas esperam juntas ([hold]).
     */
    fun beforeFade() {
        if (state == State.PREPARING) settle()
    }

    /** O ganho do fade curto ([ShortFade]): vale para os dois players, sobre o volume de cada um. */
    fun setFadeGain(gain: Float) {
        fadeGain = gain
        applyLevels()
    }

    /** Um trecho que o SponsorBlock silencia, na faixa do serviço, sem mexer no crossfade. */
    fun setSegmentMuted(muted: Boolean) {
        val gain = if (muted) 0f else 1f
        if (gain == muteGain) return
        muteGain = gain
        applyLevels()
    }

    /**
     * A faixa do serviço mudou sem ser pelo crossfade. O serviço chama isto antes de tratar a
     * faixa nova, para ela já ser vista sem crossfade (o ponto onde parou, o locutor): a faixa
     * que carregava é deixada, e a que ainda descia no outro player chega ao silêncio depressa
     * ([close]), ou para já se estava pausada.
     */
    fun itemChanged() {
        if (isOwnChange) return
        declined = null
        when (state) {
            // A que sai desce depressa, sem corte, e a faixa escolhida sobe junto.
            State.RUNNING -> close()
            State.PREPARING -> abandon()
            State.IDLE -> Unit
        }
    }

    /** Antes de parar ou de outra troca: o crossfade em andamento termina já, e o que só carregava é deixado. */
    fun settle() {
        when (state) {
            State.RUNNING -> finishFade()
            State.PREPARING -> giveUp()
            State.IDLE -> Unit
        }
    }

    fun release() {
        handler.removeCallbacks(tick)
        players.removeListener(activeListener)
        players.onQueueReplaced = {}
        stopOutgoing()
        players.standby.removeListener(incomingListener)
        state = State.IDLE
        requested = null
        mix = null
        drivesSpeed = false
        heldAt = 0L
    }

    private fun schedule() {
        handler.removeCallbacks(tick)
        when {
            // Pausado, nada anda até a volta ([resumeHeld]).
            heldAt != 0L -> Unit
            state != State.IDLE -> handler.postDelayed(tick, RAMP_TICK_MS)
            players.isPlaying -> handler.postDelayed(tick, WATCH_TICK_MS)
        }
    }

    private fun step() {
        if (heldAt != 0L) return
        when (state) {
            State.IDLE -> watch()
            State.PREPARING -> waitForIncoming()
            State.RUNNING -> ramp()
        }
    }

    /** O crossfade da playlist que está tocando, ou o das Preferências. */
    private fun crossfadeMs(): Long = (autoDj?.effective()?.crossfadeSeconds ?: settings.crossfadeSeconds) * 1000L

    /** Espera a faixa chegar perto do fim para carregar a próxima no outro player. */
    private fun watch() {
        val item = players.currentMediaItem
        val nextIndex = players.nextMediaItemIndex
        val next = nextIndex.takeIf { it != C.INDEX_UNSET }?.let(players::getMediaItemAt)
        val transition = autoDj?.transitionFor(item, next)
        val crossfadeMs = crossfadeMs()
        val possible = item != null && next != null && (crossfadeMs > 0 || transition != null) &&
            players.repeatMode != Player.REPEAT_MODE_ONE && !players.pauseAtEndOfMediaItems && allowed() &&
            !showsVideo(item) && !showsVideo(next)
        if (!possible || item == null || next == null || !players.playWhenReady || !players.isPlaying) return
        if (declined == item.mediaId to next.mediaId) return
        val position = players.currentPosition
        transition?.let { ready ->
            val plan = ready.plan
            val start = plan.outgoingStartMs
            val length = plan.durationMs
            val incomingStart = plan.incomingStartMs
            if (!plan.fallbackCrossfade && start != null && length != null && incomingStart != null) {
                if (position < start - leadFor(next)) return
                // Depois do ponto (o usuário avançou a faixa), fica o crossfade comum.
                if (position <= start + LATE_MS) {
                    prepare(nextIndex, next, incomingStart, length, automatic = true, startAt = start)
                    mix = ready
                    return
                }
            }
        }
        if (crossfadeMs <= 0) return
        val duration = players.duration
        // As posições são da faixa; o crossfade, em tempo real: fora de 1x, eles se convertem.
        val speed = players.playbackParameters.speed.takeIf { it > 0f } ?: 1f
        val mediaCrossfadeMs = (crossfadeMs * speed).toLong()
        if (!CrossfadeCurve.shouldPrepare(position, duration, mediaCrossfadeMs, (leadFor(next) * speed).toLong())) return
        // Começa com a folga do Windows, para a faixa que sai terminar de descer antes de acabar;
        // se a faixa chegou perto dele por um salto, começa depois do tempo de carregar.
        val planned = CrossfadeCurve.startPosition(duration, mediaCrossfadeMs)
        val lead = (leadFor(next) * speed).toLong()
        val startAt = if (position + lead <= planned + (WATCH_TICK_MS * speed).toLong()) planned else position + lead
        if (duration - startAt < (MIN_REMAINING_MS * speed).toLong()) return
        prepare(nextIndex, next, 0L, minOf(crossfadeMs, ((duration - startAt) / speed).toLong()), automatic = true, startAt = startAt)
    }

    /**
     * A faixa que entra começa a carregar no outro player, com uma cópia da fila, parada e em
     * silêncio, onde ela vai começar.
     */
    private fun prepare(index: Int, item: MediaItem, positionMs: Long, length: Long, automatic: Boolean, startAt: Long) {
        mix = null
        players.copyQueueToStandby(index, positionMs)
        val standby = players.standby
        standby.volume = 0f
        standby.addListener(incomingListener)
        incomingItem = item
        this.automatic = automatic
        startAtMs = startAt
        lengthMs = length.coerceAtLeast(1)
        deadline = SystemClock.elapsedRealtime() + timeoutFor(item)
        state = State.PREPARING
    }

    private fun waitForIncoming() {
        if (!players.playWhenReady) return giveUp()
        val standby = players.standby
        // A faixa que carrega saiu da fila ou foi trocada por outra (o AutoDJ, a fila mexida).
        if (!sameItem(standby.currentMediaItem, incomingItem)) return abandon()
        // Uma das duas passou a ser mostrada com a imagem: fica a troca comum.
        if (players.currentMediaItem?.let(showsVideo) == true || incomingItem?.let(showsVideo) == true) return giveUp()
        val ready = standby.playbackState == Player.STATE_READY
        val now = SystemClock.elapsedRealtime()
        if (!automatic) {
            if (ready) return begin()
            if (now > deadline) giveUp()
            return
        }
        // Na passagem automática, ela ainda tem de ser a próxima (a ordem pode ter mudado), e a
        // faixa ainda tem de passar para ela (repetir esta, ou parar no fim dela, não passa).
        if (!allowed() || players.nextMediaItemIndex != standby.currentMediaItemIndex ||
            players.repeatMode == Player.REPEAT_MODE_ONE || players.pauseAtEndOfMediaItems
        ) {
            return abandon()
        }
        val position = players.currentPosition
        if (ready && position >= startAtMs) return begin()
        // A faixa que sai acaba logo: atrasado demais, fica a troca comum.
        if (position > startAtMs + LATE_MS || now > deadline) {
            decline()
            abandon()
        }
    }

    /** Esta passagem fica com a troca comum: a próxima não carrega de novo até a faixa mudar. */
    private fun decline() {
        val current = players.currentMediaItem ?: return
        val next = incomingItem ?: return
        declined = current.mediaId to next.mediaId
    }

    /** Se a cópia da fila no outro player é a mesma do player que toca. */
    private fun sameQueue(): Boolean {
        val standby = players.standby
        val count = players.mediaItemCount
        if (standby.mediaItemCount != count) return false
        return (0 until count).all { players.getMediaItemAt(it).mediaId == standby.getMediaItemAt(it).mediaId }
    }

    /**
     * As duas começam a tocar juntas: a que entra do silêncio, a que sai do volume em que está.
     * A que entra passa já a ser a do serviço: a fila, o título e o locutor seguem a faixa nova
     * desde o começo do crossfade, e a que sai fica sozinha no outro player até acabar.
     */
    private fun begin() {
        val incoming = players.standby
        // Ao vivo não se mistura: fica a troca comum, sem preparar de novo a cada passo.
        if (incoming.isCurrentMediaItemLive) {
            if (automatic) decline()
            return giveUp()
        }
        // Com a cópia da fila diferente, a fila da sessão mudaria sozinha na troca: ela é
        // preparada de novo no próximo passo, com uma cópia nova.
        if (!sameQueue()) return giveUp()
        val ready = mix
        // A fila, os modos e a velocidade de agora (podem ter mudado enquanto ela carregava).
        players.copyModesToStandby()
        baseSpeed = players.playbackParameters.speed
        if (ready != null) {
            incoming.setPlaybackSpeed(baseSpeed * ready.plan.tempoRatio.toFloat())
            drivesSpeed = true
            mixProgress = 0.0
            syncSeeks = 0
            lastCorrectionAt = 0L
        }
        requested = null
        incoming.removeListener(incomingListener)
        incoming.volume = 0f
        incoming.play()
        val now = SystemClock.elapsedRealtime()
        rampStart = now
        lastRampAt = now
        incomingPlayedMs = null
        stuck = false
        closingAt = 0L
        // O silêncio do SponsorBlock da que sai fica com ela; a que entra começa do silêncio.
        outgoingMute = muteGain
        outgoingLevel = activeLevel
        activeLevel = 0f
        state = State.RUNNING
        val leaving = players.active
        outgoing = leaving
        own {
            when {
                !automatic -> players.swap(Player.DISCONTINUITY_REASON_SEEK, Player.MEDIA_ITEM_TRANSITION_REASON_SEEK)
                // A mesma faixa de novo (a repetição de uma lista de uma faixa só): não é faixa nova.
                incoming.currentMediaItemIndex == leaving.currentMediaItemIndex ->
                    players.swap(Player.DISCONTINUITY_REASON_AUTO_TRANSITION, Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT)
                else -> players.swap(Player.DISCONTINUITY_REASON_AUTO_TRANSITION, Player.MEDIA_ITEM_TRANSITION_REASON_AUTO)
            }
        }
        leaving.addListener(outgoingListener)
        incomingItem = null
        if (ready != null) {
            mixChanged()
            if (ready.sounds) autoDj?.playSound(ready.profile)
        }
        applyLevels()
    }

    /**
     * Os volumes a cada passo. A faixa que entra sobe pelo relógio desde que o som dela saiu;
     * a que sai desce junto, mas sem nunca passar do fim dela ainda alta: chega ao silêncio
     * quando acaba.
     */
    private fun ramp() {
        if (closingAt != 0L) return rampClose()
        mix?.let { return rampMix(it) }
        val incoming = players.active
        val now = SystemClock.elapsedRealtime()
        // A que entra não sai (um link que trava): o crossfade não fica preso esperando; o
        // relógio anda assim mesmo, e a que sai desce até o fim, sem corte.
        if (incomingPlayedMs == null && now - rampStart > timeoutFor(incoming.currentMediaItem)) stuck = true
        if (incoming.isPlaying || stuck) incomingPlayedMs = (incomingPlayedMs ?: 0L) + (now - lastRampAt)
        lastRampAt = now
        val volumes = CrossfadeCurve.volumes(
            incomingElapsedMs = incomingPlayedMs,
            outgoingRemainingMs = outgoing?.let(::remainingMs),
            lengthMs = lengthMs,
        )
        activeLevel = volumes.incoming
        outgoingLevel = volumes.outgoing
        applyLevels()
        if (volumes.done) finishFade()
    }

    /** O fecho rápido ([close]): a que sai desce e a do serviço sobe, em linha, até o fim. */
    private fun rampClose() {
        val t = ((SystemClock.elapsedRealtime() - closingAt).toFloat() / CLOSE_MS).coerceIn(0f, 1f)
        activeLevel = closeFromIncoming + (FULL_VOLUME - closeFromIncoming) * t
        outgoingLevel = closeFromOutgoing * (1f - t)
        applyLevels()
        if (t >= 1f) finishFade()
    }

    /**
     * O crossfade não segue o caminho dele (um salto no meio do AutoDJ, outra faixa escolhida):
     * em vez de cortar a que sai, as duas chegam ao fim em [CLOSE_MS], de onde estão. A faixa
     * do serviço volta à velocidade do usuário já.
     */
    private fun close() {
        if (state != State.RUNNING || closingAt != 0L) return
        // Pausado, não há o que descer: a que sai não volta a tocar no play.
        if (heldAt != 0L) return finishFade()
        endMix()
        closingAt = SystemClock.elapsedRealtime()
        closeFromIncoming = activeLevel
        closeFromOutgoing = outgoingLevel
        schedule()
    }

    /** Os volumes pela posição da faixa que sai e o compasso da que entra, a cada passo. */
    private fun rampMix(ready: AutoDjTransition) {
        val plan = ready.plan
        val incoming = players.active
        val now = SystemClock.elapsedRealtime()
        val out = outgoing?.takeIf { it.playbackState != Player.STATE_ENDED }
        val byClock = CrossfadeCurve.progress(((now - rampStart) * baseSpeed).toLong(), plan.durationMs ?: 1L)
        // Pela posição da que sai; se ela já acabou antes do fim do plano, o resto segue pelo relógio.
        val progress = if (out != null) AutoDjMix.progress(out.currentPosition, plan) else byClock
        mixProgress = maxOf(mixProgress, progress)
        val values = AutoDjMix.values(mixProgress, ready.profile)
        activeLevel = values.incoming * AutoDjMix.incomingGain(mixProgress, plan, settings.audioNormalization)
        outgoingLevel = values.outgoing
        applyLevels()
        if (out != null && incoming.playbackState == Player.STATE_READY && now - lastCorrectionAt >= PHASE_TICK_MS) {
            lastCorrectionAt = now
            correctPhase(incoming, out.currentPosition, plan)
        }
        if (mixProgress >= 1.0) finishFade()
    }

    /**
     * Mantém a faixa que entra no compasso da que sai: um empurrão de até 1,2% na velocidade,
     * como no Windows, ou um salto quando ela ficou para trás de vez (ao carregar, por exemplo).
     */
    private fun correctPhase(incoming: ExoPlayer, outgoingPositionMs: Long, plan: TransitionPlan) {
        val outgoingStart = plan.outgoingStartMs ?: return
        val incomingStart = plan.incomingStartMs ?: return
        val expected = incomingStart + maxOf(0L, outgoingPositionMs - outgoingStart) * plan.tempoRatio
        val actual = incoming.currentPosition
        if (abs(expected - actual) > plan.incomingBeatMs * 2 && syncSeeks < MAX_SYNC_SEEKS) {
            syncSeeks++
            own {
                ownSeeks++
                incoming.seekTo(expected.toLong())
            }
            return
        }
        val correction = AutoDjMix.phaseCorrection(outgoingPositionMs, actual, plan)
        val speed = (baseSpeed * plan.tempoRatio * (1 + correction)).toFloat()
        if (abs(incoming.playbackParameters.speed - speed) > 0.0005f) incoming.setPlaybackSpeed(speed)
    }

    /** Fim do crossfade: a que sai para, e a que entra segue no volume cheio até acabar. */
    private fun finishFade() {
        val wasRunning = state == State.RUNNING
        stopOutgoing()
        state = State.IDLE
        closingAt = 0L
        activeLevel = FULL_VOLUME
        endMix()
        applyLevels()
        if (wasRunning) fadeEnded()
    }

    /** Fim da transição do AutoDJ: a faixa nova volta à velocidade do usuário. */
    private fun endMix() {
        mix = null
        if (!drivesSpeed) return
        own { players.active.setPlaybackSpeed(baseSpeed) }
        drivesSpeed = false
        mixChanged()
    }

    /** A faixa que entra não ficou pronta: a troca pedida acontece sem crossfade. */
    private fun giveUp() {
        val pending = requested
        abandon()
        pending?.invoke()
    }

    /**
     * Deixa a faixa que só carregava: a que toca segue como está. Com o crossfade já em
     * andamento, não há para onde voltar (a que entra já é a do serviço): ele termina já.
     */
    private fun abandon() {
        if (state == State.RUNNING) return finishFade()
        clearIncoming()
        requested = null
        endMix()
        state = State.IDLE
        applyLevels()
    }

    /** Para o que toca fora do player do serviço, que volta ao volume cheio. */
    private fun stopAll() {
        val wasRunning = state == State.RUNNING
        stopOutgoing()
        clearIncoming()
        requested = null
        endMix()
        state = State.IDLE
        closingAt = 0L
        heldAt = 0L
        activeLevel = FULL_VOLUME
        applyLevels()
        if (wasRunning) fadeEnded()
    }

    /** O player do serviço avançou ou voltou dentro da faixa (pela pessoa, um capítulo, o SponsorBlock). */
    private fun seekedInPlace() {
        // Depois de um salto, a passagem pode dar certo de novo.
        declined = null
        when (state) {
            // Na faixa que entra, já a do serviço. O crossfade comum segue pelo relógio e não
            // muda; o do AutoDJ segue o compasso, que o salto desfez: ele fecha depressa.
            State.RUNNING -> if (mix != null) close()
            State.PREPARING -> if (automatic) abandon()
            State.IDLE -> Unit
        }
    }

    /** Segue a pausa e a volta do player do serviço (pela pessoa, o foco de áudio, uma ligação). */
    private fun followPause() {
        if (!players.playWhenReady || players.playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE) {
            if (state == State.PREPARING) settle()
            hold()
        } else {
            resumeHeld()
        }
    }

    /** Uma pausa: as duas param juntas, onde estão, e o crossfade espera, com os volumes guardados. */
    private fun hold() {
        if (heldAt != 0L) return
        heldAt = SystemClock.elapsedRealtime()
        handler.removeCallbacks(tick)
        outgoing?.pause()
    }

    /** A volta da pausa: as duas seguem juntas de onde pararam, e o crossfade continua. */
    private fun resumeHeld() {
        if (heldAt == 0L) return
        val now = SystemClock.elapsedRealtime()
        // O tempo parado não conta: nem para a faixa que entra, nem para o limite de espera dela.
        rampStart += now - heldAt
        if (closingAt != 0L) closingAt += now - heldAt
        lastRampAt = now
        heldAt = 0L
        outgoing?.play()
        schedule()
    }

    /** Quanto falta da faixa num player, em tempo real (na velocidade dele), ou null se não se sabe. */
    private fun remainingMs(player: Player): Long? {
        val duration = player.duration
        if (duration == C.TIME_UNSET) return null
        val speed = player.playbackParameters.speed.takeIf { it > 0f } ?: 1f
        return ((duration - player.currentPosition).coerceAtLeast(0L) / speed).toLong()
    }

    /** A faixa que sai para e o outro player fica livre, calado, para o próximo crossfade. */
    private fun stopOutgoing() {
        val leaving = outgoing ?: return
        outgoing = null
        leaving.removeListener(outgoingListener)
        leaving.volume = 0f
        players.clearStandby()
        outgoingLevel = 0f
        outgoingMute = 1f
    }

    /** A faixa que carregava sai do outro player, que fica livre. */
    private fun clearIncoming() {
        incomingItem = null
        if (outgoing != null) return
        players.standby.removeListener(incomingListener)
        players.clearStandby()
    }

    /**
     * Aplica a cada player o volume do crossfade e o fade curto. O silêncio do SponsorBlock vale
     * para a faixa do serviço; a que sai guarda o dela ([outgoingMute]).
     */
    private fun applyLevels() {
        players.active.volume = activeLevel * fadeGain * muteGain
        outgoing?.let { it.volume = outgoingLevel * fadeGain * outgoingMute }
    }

    /** A mesma faixa, ainda que em outro objeto (trocada por outra versão dela na fila). */
    private fun sameItem(a: MediaItem?, b: MediaItem?): Boolean = a != null && b != null && (a === b || a.mediaId == b.mediaId)

    /** O que o próprio crossfade faz no player do serviço: os ouvintes o reconhecem por [isOwnChange]. */
    private inline fun own(change: () -> Unit) {
        changing = true
        try {
            change()
        } finally {
            changing = false
        }
        // Dentro de um aviso do player, os avisos deste salto só chegam depois; a marca de
        // salto próprio vale até eles, e cai no próximo ciclo se nenhum vier.
        handler.post { ownSeeks = 0 }
    }

    private fun isStream(item: MediaItem?): Boolean = item != null && YouTubeLinks.videoId(item.mediaId) != null

    /** Quanto antes do crossfade a faixa que entra ([item]) começa a carregar. */
    private fun leadFor(item: MediaItem): Long =
        if (isStream(item)) CrossfadeCurve.STREAM_LEAD_MS else CrossfadeCurve.LOCAL_LEAD_MS

    private fun timeoutFor(item: MediaItem?): Long =
        if (isStream(item)) CrossfadeCurve.STREAM_TIMEOUT_MS else CrossfadeCurve.LOCAL_TIMEOUT_MS

    private companion object {
        const val FULL_VOLUME = 1f
        const val WATCH_TICK_MS = 250L
        const val RAMP_TICK_MS = 20L
        /** Quanto a faixa pode passar do ponto do crossfade antes de ele ser deixado. */
        const val LATE_MS = 500L
        /** Na troca manual, o mínimo que precisa sobrar da faixa para o crossfade valer a pena. */
        const val MIN_REMAINING_MS = 1_000L
        /** De quanto em quanto a faixa que entra é acertada no compasso, como no Windows. */
        const val PHASE_TICK_MS = 100L
        /** Quantos saltos a faixa que entra pode dar para voltar ao compasso numa transição. */
        const val MAX_SYNC_SEEKS = 2
        /** Quanto dura o fecho rápido do crossfade ([close]). */
        const val CLOSE_MS = 300L
    }
}
