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
import io.github.edfe.keytune.core.MirrorSync
import io.github.edfe.keytune.core.TransitionPlan
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.YouTubeLinks
import kotlin.math.abs

/**
 * O crossfade entre faixas, como no KeyTune para Windows: perto do fim da faixa, as duas
 * tocam juntas por [Settings.crossfadeSeconds] segundos, uma subindo e a outra descendo, na
 * curva do Windows ([CrossfadeCurve]).
 *
 * Como no Windows, a faixa que entra começa num player só dela, do começo, e a que sai segue
 * onde está, sem nenhum salto. Nenhuma das duas troca de player no meio: a que entra continua
 * no player dela até acabar. Antes, a faixa que saía passava do player principal para um
 * segundo player por um salto até a mesma posição; o salto do Media3 não é exato (MP3 VBR,
 * quadros de AAC e FLAC), e a mesma música, alta, tocada nos dois por um instante, soava como
 * uma picotada.
 *
 * O player principal é o da sessão (notificação, telas, fones, fila). Quando o som está em
 * outro player (o [lead]), ele toca a mesma faixa, no mesmo ponto, calado, e só espelha: os
 * comandos dados a ele (pausar, avançar dentro da faixa, velocidade) passam ao [lead], e se
 * os dois se afastam, o principal é levado de novo ao ponto do outro ([MirrorSync]), sem som.
 * O principal passa para a faixa que entra no começo do crossfade quando já está calado, ou
 * no fim dele quando é ele quem toca a faixa que sai; daí em diante, a fila e o título seguem
 * a faixa nova. O locutor e o aviso da troca falam a faixa nova já no começo ([started]).
 * Numa troca comum, sem crossfade, o som volta ao principal; também quando o outro player
 * trava carregando, ou com a repetição A-B, que precisa do ponto exato do principal.
 *
 * Com [Settings.crossfadeOnManualChange], avançar e voltar de faixa pelos controles também
 * passa por aqui ([change]): a faixa escolhida carrega no seu player, e o crossfade começa
 * assim que ela fica pronta; se ela não carrega a tempo, a troca é a comum.
 *
 * Com o AutoDJ ([AutoDjEngine]), a transição segue o plano dele, como no Windows: começa na
 * batida marcada da faixa que sai, a que entra começa na fronteira de frase dela, no tempo da
 * que sai e acertando o compasso a cada 100 ms, e os volumes seguem a curva do perfil pela
 * posição da faixa que sai.
 *
 * Pausar no meio do crossfade não corta a faixa que sai: o fade curto ([ShortFade]) desce
 * todas juntas, cada uma do volume em que está ([setFadeGain]); os outros players pausam com
 * o principal e a transição espera ([hold]). No play, todas seguem juntas de onde pararam.
 *
 * Uma faixa mostrada com a imagem do vídeo fica fora: o som dela tem de sair do principal,
 * junto da imagem.
 */
@OptIn(UnstableApi::class)
internal class Crossfader(
    private val main: ExoPlayer,
    private val handler: Handler,
    private val settings: Settings,
    /** Cria um player para a faixa que entra, igual ao principal, sem foco de áudio próprio. */
    private val newPlayer: () -> ExoPlayer,
    /** Se a faixa atual aceita crossfade agora (não é ao vivo, nem está em repetição A-B). */
    private val allowed: () -> Boolean,
    /** Se a faixa é mostrada com a imagem do vídeo (aí o som dela fica no player principal). */
    private val showsVideo: (MediaItem) -> Boolean,
    /** A faixa que saiu pelo crossfade automático tocou até o fim. */
    private val finished: (MediaItem) -> Unit,
    /** O AutoDJ, com as transições planejadas e o crossfade de cada playlist. */
    private val autoDj: AutoDjEngine? = null,
    /** Uma transição do AutoDJ começou ou terminou (o pular silêncio fica de fora nela). */
    private val mixChanged: () -> Unit = {},
    /**
     * A faixa que entra começou a soar enquanto o principal segue na que sai (ele só passa
     * para ela no fim do crossfade): o locutor e o aviso da troca já falam dela. [automatic]
     * diz se a troca é a do fim da faixa ou uma pedida pelos controles.
     */
    private val started: (item: MediaItem, automatic: Boolean) -> Unit = { _, _ -> },
) {
    /** O lugar de uma troca de faixa pedida pelos controles: o item da fila e a posição nele. */
    data class Target(val index: Int, val positionMs: Long = C.TIME_UNSET)

    /** IDLE: nenhum crossfade. PREPARING: a faixa que entra carrega. RUNNING: as duas tocam juntas. */
    private enum class State { IDLE, PREPARING, RUNNING }

    private var state = State.IDLE

    /** O player que dá o som enquanto o principal o espelha, calado; null quando o som é do principal. */
    private var lead: ExoPlayer? = null
    /** A faixa que entra: carregando (PREPARING) ou subindo (RUNNING). */
    private var incoming: ExoPlayer? = null
    private var incomingItem: MediaItem? = null
    private var incomingIndex = C.INDEX_UNSET
    /** O fim da faixa anterior, que ainda soa, descendo, depois que o principal começou a seguinte. */
    private var draining: ExoPlayer? = null
    private var drainStart = 0L
    private var drainUntil = 0L
    private var drainFrom = 0f

    /** No crossfade, se a faixa que sai ainda está no principal (ele passa para a que entra no fim). */
    private var outgoingOnMain = false
    /** A faixa que sai, até o principal deixá-la. */
    private var outgoingItem: MediaItem? = null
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

    /** A transição do AutoDJ em preparo ou em andamento. */
    private var mix: AutoDjTransition? = null
    /** O andamento da transição do AutoDJ, que só sobe. */
    private var mixProgress = 0.0
    /** A velocidade escolhida pelo usuário, que volta ao fim da transição do AutoDJ. */
    private var baseSpeed = 1f
    private var lastCorrectionAt = 0L
    private var syncSeeks = 0

    /** O volume do crossfade de cada player, antes do fade curto e do silêncio do SponsorBlock. */
    private var mainLevel = FULL_VOLUME
    private var leadLevel = FULL_VOLUME
    private var incomingLevel = 0f
    private var drainLevel = 0f
    /** O ganho do fade curto de pausar e parar, sobre todos os players. */
    private var fadeGain = 1f
    /** Zero num trecho que o SponsorBlock silencia, na faixa em que o principal está. */
    private var muteGain = 1f
    /** O silêncio do SponsorBlock da faixa que sai, guardado quando o principal passa para a que entra. */
    private var outgoingMute = 1f

    /** Quando uma pausa segurou os players e o crossfade ([hold]); 0 quando nada está parado. */
    private var heldAt = 0L
    private var lastResyncAt = 0L
    private var resyncs = 0
    /** Quanto à frente o principal vai num acerto, pelo tempo que ele levou para voltar a tocar no anterior. */
    private var lagMs = 0L
    /** Se o atraso do principal depois do último acerto ainda vai ser medido. */
    private var measureLag = false
    /** Quando o principal foi levado ao fim da faixa porque o [lead] acabou antes dele; 0 se não foi. */
    private var endedAt = 0L
    /** Desde quando o [lead] carrega com o principal tocando; 0 se não carrega. */
    private var stalledSince = 0L

    /** Se o crossfade está mexendo no player principal agora ([own]). */
    private var changing = false
    /** Saltos do próprio crossfade no principal cujo aviso ainda não chegou. */
    private var ownSeeks = 0
    /**
     * Uma troca de faixa do principal que é do crossfade, embora não feita por ele agora: a
     * que entra chegou ao principal pelo fim natural da que sai ([adopt]), ou o serviço trocou
     * a faixa por outra versão dela ([replacingCurrent]). Vale só para a faixa [ownItemId] e
     * até o próximo ciclo: uma troca pedida logo depois, para outra faixa, não é do crossfade.
     */
    private var ownTransition = false
    private var ownItemId: String? = null

    /** Se a transição do AutoDJ está mexendo na velocidade. */
    var drivesSpeed = false
        private set

    /** Se as duas faixas tocam juntas agora. */
    val isMixing: Boolean get() = state == State.RUNNING

    /** Se sai som de algum player além do principal: o fade de pausar tem o que descer. */
    val helperSounding: Boolean
        get() = heldAt == 0L && listOfNotNull(lead, incoming, draining).any { it.isPlaying }

    /**
     * Se a troca de faixa de agora é a do próprio crossfade (a próxima entrando no ponto
     * planejado): o serviço não leva essa faixa ao ponto onde ela tinha parado.
     */
    val isOwnChange: Boolean
        get() = changing || (ownTransition && main.currentMediaItem?.mediaId == ownItemId)

    /** Se [mediaId] é a faixa que entra no crossfade de agora, com o principal ainda na que sai. */
    fun isStarting(mediaId: String): Boolean = state == State.RUNNING && outgoingOnMain && incomingItem?.mediaId == mediaId

    /**
     * A posição de onde sai o som da faixa do principal, quando ele só a espelha, calado (o
     * principal pode estar um pouco à frente ou atrás); null quando o som é do próprio principal.
     */
    val soundingPositionMs: Long?
        get() {
            val owner = owner()
            if (owner === main || !sameItem(owner.currentMediaItem, main.currentMediaItem)) return null
            return owner.currentPosition
        }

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

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = followPause()

        override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) = followPause()

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason != Player.DISCONTINUITY_REASON_SEEK) return
            if (ownSeeks > 0) {
                ownSeeks--
                return
            }
            if (changing || oldPosition.mediaItemIndex != newPosition.mediaItemIndex) return
            seekedInPlace(newPosition.positionMs)
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            when (playbackState) {
                // Parado ou com erro: nada segue tocando por fora.
                Player.STATE_IDLE -> stopAll()
                Player.STATE_ENDED -> {
                    if (state == State.RUNNING && !outgoingOnMain) finishFade() else if (state != State.IDLE) abandon()
                    endMirror(drain = true)
                }
            }
        }

        override fun onPlaybackParametersChanged(playbackParameters: PlaybackParameters) {
            // A velocidade ou o tom mudados pelo usuário valem para quem dá o som.
            if (changing || drivesSpeed) return
            lead?.playbackParameters = playbackParameters
            incoming?.playbackParameters = playbackParameters
        }

        override fun onSkipSilenceEnabledChanged(skipSilenceEnabled: Boolean) {
            lead?.skipSilenceEnabled = skipSilenceEnabled
            incoming?.skipSilenceEnabled = skipSilenceEnabled
        }
    }

    init {
        main.addListener(mainListener)
    }

    /**
     * Uma troca de faixa pedida pelos controles, para [target]. Com o crossfade manual ligado,
     * a faixa escolhida carrega no seu player e entra com o crossfade; sem ele, [action] troca
     * na hora.
     */
    fun change(target: () -> Target?, action: () -> Unit) {
        if (state != State.IDLE) {
            // Uma troca no meio de outra: a anterior termina já, sem crossfade, e esta vem em seguida.
            settle()
            action()
            return
        }
        val crossfadeMs = crossfadeMs()
        val item = main.currentMediaItem
        val source = lead ?: main
        val wanted = target()
        if (!settings.crossfadeOnManualChange || crossfadeMs <= 0 || item == null || wanted == null ||
            wanted.index !in 0 until main.mediaItemCount || !main.playWhenReady || !source.isPlaying ||
            !allowed() || showsVideo(item)
        ) {
            action()
            return
        }
        val next = main.getMediaItemAt(wanted.index)
        val remaining = remainingMs(source)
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
     * pedida acontece já); o crossfade em andamento fica, e o fade desce todas juntas
     * ([setFadeGain]). Pausadas, elas esperam juntas ([hold]).
     */
    fun beforeFade() {
        if (state == State.PREPARING) settle()
    }

    /** O ganho do fade curto ([ShortFade]): vale para todos os players, sobre o volume de cada um. */
    fun setFadeGain(gain: Float) {
        fadeGain = gain
        applyLevels()
    }

    /** Um trecho que o SponsorBlock silencia: vale para todos os players, sem mexer no crossfade. */
    fun setSegmentMuted(muted: Boolean) {
        val gain = if (muted) 0f else 1f
        if (gain == muteGain) return
        muteGain = gain
        applyLevels()
    }

    /**
     * A faixa do principal mudou. O serviço chama isto antes de tratar a faixa nova, para ela
     * já ser vista sem crossfade (o ponto onde parou, o locutor). Uma troca escolhida pela
     * pessoa termina tudo: a faixa que saía não segue, e o som volta ao principal. Uma passagem
     * automática (fim da faixa, repetição) deixa o fim da anterior soar, descendo.
     */
    fun itemChanged(reason: Int) {
        if (isOwnChange) return
        val automatic = reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO ||
            reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT
        when (state) {
            State.RUNNING -> when {
                // A que sai acabou no principal e ele passou sozinho para a que entra: ele a espelha.
                outgoingOnMain && reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO &&
                    sameItem(main.currentMediaItem, incomingItem) -> return adopt()
                // A que entra, já no principal, acabou junto com ele (era curta).
                !outgoingOnMain && automatic && mix == null -> finishFade()
                else -> return stopAll()
            }
            State.PREPARING -> abandon()
            State.IDLE -> Unit
        }
        endMirror(drain = automatic)
    }

    /**
     * O serviço troca a faixa atual por outra versão dela mesma (um vídeo que se revelou ao
     * vivo): isso não conta como faixa nova. O erro que levou a isso para tudo ([stopAll]).
     */
    fun replacingCurrent(change: () -> Unit) {
        if (state == State.IDLE && lead == null) return change()
        // Chamado de dentro de um aviso do player (um erro), a troca de faixa chega depois
        // dele; a marca vale até ela, e cai no próximo ciclo se nenhuma troca vier.
        markOwnTransition(main.currentMediaItem?.mediaId)
        change()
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
        main.removeListener(mainListener)
        releaseIncoming()
        releaseLead()
        releaseDraining()
        state = State.IDLE
        requested = null
        mix = null
        outgoingMute = 1f
        drivesSpeed = false
        heldAt = 0L
    }

    private fun schedule() {
        handler.removeCallbacks(tick)
        when {
            // Pausado, nada anda até a volta ([resumeHeld]).
            heldAt != 0L -> Unit
            state != State.IDLE || draining != null -> handler.postDelayed(tick, RAMP_TICK_MS)
            main.isPlaying || lead != null -> handler.postDelayed(tick, WATCH_TICK_MS)
        }
    }

    private fun step() {
        if (heldAt != 0L) return
        drain()
        when (state) {
            State.IDLE -> watch()
            State.PREPARING -> {
                keepMirror()
                waitForIncoming()
            }
            State.RUNNING -> ramp()
        }
    }

    /** O crossfade da playlist que está tocando, ou o das Preferências. */
    private fun crossfadeMs(): Long = (autoDj?.effective()?.crossfadeSeconds ?: settings.crossfadeSeconds) * 1000L

    /** Espera a faixa chegar perto do fim para carregar a próxima no seu player. */
    private fun watch() {
        keepMirror()
        val source = lead ?: main
        if (!main.playWhenReady || !source.isPlaying || !main.hasNextMediaItem()) return
        if (main.repeatMode == Player.REPEAT_MODE_ONE || main.pauseAtEndOfMediaItems || !allowed()) return
        val item = main.currentMediaItem ?: return
        val nextIndex = main.nextMediaItemIndex
        val next = main.getMediaItemAt(nextIndex)
        if (showsVideo(item) || showsVideo(next)) return
        val position = source.currentPosition
        autoDj?.transitionFor(item, next)?.let { ready ->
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
        val crossfadeMs = crossfadeMs()
        if (crossfadeMs <= 0) return
        val duration = source.duration
        // As posições são da faixa; o crossfade, em tempo real: fora de 1x, eles se convertem.
        val speed = source.playbackParameters.speed.takeIf { it > 0f } ?: 1f
        val mediaCrossfadeMs = (crossfadeMs * speed).toLong()
        if (!CrossfadeCurve.shouldPrepare(position, duration, mediaCrossfadeMs, (leadFor(next) * speed).toLong())) return
        // Começa com a folga do Windows, para a faixa que sai terminar de descer antes de acabar.
        val startAt = CrossfadeCurve.startPosition(duration, mediaCrossfadeMs).coerceAtLeast(position)
        prepare(nextIndex, next, 0L, minOf(crossfadeMs, ((duration - startAt) / speed).toLong()), automatic = true, startAt = startAt)
    }

    /** A faixa que entra começa a carregar no seu player, parada e em silêncio, onde ela vai começar. */
    private fun prepare(index: Int, item: MediaItem, positionMs: Long, length: Long, automatic: Boolean, startAt: Long) {
        releaseIncoming()
        mix = null
        val second = newPlayer()
        second.playbackParameters = (lead ?: main).playbackParameters
        second.skipSilenceEnabled = main.skipSilenceEnabled
        second.volume = 0f
        second.addListener(helperListener(second))
        second.setMediaItem(item, positionMs)
        second.prepare()
        incoming = second
        incomingItem = item
        incomingIndex = index
        incomingLevel = 0f
        outgoingItem = main.currentMediaItem
        this.automatic = automatic
        startAtMs = startAt
        lengthMs = length.coerceAtLeast(1)
        deadline = SystemClock.elapsedRealtime() + timeoutFor(item)
        state = State.PREPARING
    }

    private fun waitForIncoming() {
        val second = incoming ?: return giveUp()
        if (!main.playWhenReady) return giveUp()
        val ready = second.playbackState == Player.STATE_READY
        val now = SystemClock.elapsedRealtime()
        if (!automatic) {
            if (ready) return begin(second)
            if (now > deadline) giveUp()
            return
        }
        if (!allowed()) return abandon()
        val position = (lead ?: main).currentPosition
        if (ready && position >= startAtMs) return begin(second)
        // A faixa que sai acaba logo: atrasado demais, fica a troca comum.
        if (position > startAtMs + LATE_MS || now > deadline) abandon()
    }

    /** As duas começam a tocar juntas: a que entra do silêncio, a que sai do volume em que está. */
    private fun begin(second: ExoPlayer) {
        // Ao vivo não se mistura: fica a troca comum.
        if (second.isCurrentMediaItemLive) return giveUp()
        val ready = mix
        outgoingOnMain = lead == null
        baseSpeed = (lead ?: main).playbackParameters.speed
        if (ready != null) {
            second.setPlaybackSpeed(baseSpeed * ready.plan.tempoRatio.toFloat())
            drivesSpeed = true
            mixProgress = 0.0
            syncSeeks = 0
            lastCorrectionAt = 0L
        }
        requested = null
        incomingLevel = 0f
        second.play()
        val now = SystemClock.elapsedRealtime()
        rampStart = now
        lastRampAt = now
        incomingPlayedMs = null
        stuck = false
        state = State.RUNNING
        if (outgoingOnMain) {
            // O principal segue na que sai até o fim do crossfade: o locutor e o aviso já falam da
            // nova (não a mesma faixa de novo, como na repetição de uma lista de uma faixa só).
            incomingItem?.takeIf { it.mediaId != main.currentMediaItem?.mediaId }?.let { started(it, automatic) }
        } else {
            // O principal já está calado, espelhando a que sai: ele passa já para a que entra. O
            // silêncio do SponsorBlock da que sai fica com ela, no [lead].
            outgoingMute = muteGain
            if (!moveMainTo(second.currentPosition)) return
        }
        if (ready != null) {
            mixChanged()
            if (ready.sounds) autoDj?.playSound(ready.profile)
        }
        applyLevels()
    }

    /**
     * O principal, calado, passa para a faixa que entra, em [positionMs] (o ponto em que ela
     * está tocando no player dela): a fila, o título e o locutor seguem a faixa nova. Se ela
     * saiu da fila, para tudo e devolve false. A troca chega aos ouvintes dentro do salto,
     * marcada por [changing].
     */
    private fun moveMainTo(positionMs: Long): Boolean {
        val index = incomingIndexNow() ?: run {
            stopAll()
            return false
        }
        val speed = incoming?.playbackParameters?.speed
        mainLevel = 0f
        applyLevels()
        own {
            ownSeeks++
            main.seekTo(index, positionMs)
            if (drivesSpeed && speed != null) main.setPlaybackSpeed(speed)
        }
        // Os avisos da troca chegam dentro do salto; se um dia ele vier de dentro de um aviso do
        // player, eles chegam depois, e a marca, só desta faixa, os reconhece.
        markOwnTransition(incomingItem?.mediaId)
        val left = outgoingItem
        outgoingItem = null
        if (automatic && left != null) finished(left)
        return true
    }

    /**
     * Onde a faixa que entra está na fila agora, ou null se saiu dela. Ela pode ter mudado de
     * lugar, ou ter sido trocada por outra versão dela mesma (com legendas, por exemplo): vale
     * o mesmo item primeiro, depois a mesma faixa no mesmo lugar, depois a mesma faixa em outro.
     */
    private fun incomingIndexNow(): Int? {
        val item = incomingItem ?: return null
        val count = main.mediaItemCount
        val inPlace = incomingIndex in 0 until count
        if (inPlace && main.getMediaItemAt(incomingIndex) === item) return incomingIndex
        (0 until count).firstOrNull { main.getMediaItemAt(it) === item }?.let { return it }
        if (inPlace && sameItem(main.getMediaItemAt(incomingIndex), item)) return incomingIndex
        return (0 until count).firstOrNull { sameItem(main.getMediaItemAt(it), item) }
    }

    /**
     * A faixa que sai acabou no principal e ele passou sozinho para a que entra: ele vai,
     * calado, ao ponto dela, e o crossfade segue até o fim com ela no player dela.
     */
    private fun adopt() {
        val second = incoming ?: return stopAll()
        markOwnTransition(main.currentMediaItem?.mediaId)
        outgoingOnMain = false
        outgoingItem = null
        mainLevel = 0f
        applyLevels()
        own {
            ownSeeks++
            main.seekTo(second.currentPosition)
            if (drivesSpeed) main.setPlaybackSpeed(second.playbackParameters.speed)
        }
    }

    /**
     * Os volumes a cada passo. A faixa que entra sobe pelo relógio desde que o som dela saiu;
     * a que sai desce junto, mas sem nunca passar do fim dela ainda alta: chega ao silêncio
     * quando acaba.
     */
    private fun ramp() {
        if (lead?.playbackState == Player.STATE_ENDED && !outgoingOnMain) releaseLead()
        mix?.let { return rampMix(it) }
        val second = incoming ?: return finishFade()
        val now = SystemClock.elapsedRealtime()
        // A que entra não sai (um link que trava): o crossfade não fica preso esperando; o
        // relógio anda assim mesmo, e a que sai desce até o fim, sem corte.
        if (incomingPlayedMs == null && now - rampStart > timeoutFor(second.currentMediaItem)) stuck = true
        if (second.isPlaying || stuck) incomingPlayedMs = (incomingPlayedMs ?: 0L) + (now - lastRampAt)
        lastRampAt = now
        val volumes = CrossfadeCurve.volumes(
            incomingElapsedMs = incomingPlayedMs,
            outgoingRemainingMs = outgoingPlayer()?.let(::remainingMs),
            lengthMs = lengthMs,
        )
        incomingLevel = volumes.incoming
        if (outgoingOnMain) mainLevel = volumes.outgoing else leadLevel = volumes.outgoing
        applyLevels()
        if (volumes.done) finishFade()
    }

    /** Os volumes pela posição da faixa que sai e o compasso da que entra, a cada passo. */
    private fun rampMix(ready: AutoDjTransition) {
        val plan = ready.plan
        val second = incoming ?: return finishFade()
        val now = SystemClock.elapsedRealtime()
        val out = outgoingPlayer()?.takeIf { it.playbackState != Player.STATE_ENDED }
        val byClock = CrossfadeCurve.progress(((now - rampStart) * baseSpeed).toLong(), plan.durationMs ?: 1L)
        // Pela posição da que sai; se ela já acabou antes do fim do plano, o resto segue pelo relógio.
        val progress = if (out != null) AutoDjMix.progress(out.currentPosition, plan) else byClock
        mixProgress = maxOf(mixProgress, progress)
        val values = AutoDjMix.values(mixProgress, ready.profile)
        incomingLevel = values.incoming * AutoDjMix.incomingGain(mixProgress, plan, settings.audioNormalization)
        if (outgoingOnMain) mainLevel = values.outgoing else leadLevel = values.outgoing
        applyLevels()
        if (out != null && second.playbackState == Player.STATE_READY && now - lastCorrectionAt >= PHASE_TICK_MS) {
            lastCorrectionAt = now
            correctPhase(second, out.currentPosition, plan)
        }
        if (mixProgress >= 1.0) finishFade()
    }

    /**
     * Mantém a faixa que entra no compasso da que sai: um empurrão de até 1,2% na velocidade,
     * como no Windows, ou um salto quando ela ficou para trás de vez (ao carregar, por exemplo).
     */
    private fun correctPhase(second: ExoPlayer, outgoingPositionMs: Long, plan: TransitionPlan) {
        val outgoingStart = plan.outgoingStartMs ?: return
        val incomingStart = plan.incomingStartMs ?: return
        val expected = incomingStart + maxOf(0L, outgoingPositionMs - outgoingStart) * plan.tempoRatio
        val actual = second.currentPosition
        if (abs(expected - actual) > plan.incomingBeatMs * 2 && syncSeeks < MAX_SYNC_SEEKS) {
            syncSeeks++
            second.seekTo(expected.toLong())
            return
        }
        val correction = AutoDjMix.phaseCorrection(outgoingPositionMs, actual, plan)
        val speed = (baseSpeed * plan.tempoRatio * (1 + correction)).toFloat()
        if (abs(second.playbackParameters.speed - speed) > 0.0005f) second.setPlaybackSpeed(speed)
    }

    /**
     * Fim do crossfade: a que sai para, e a que entra segue no player dela, no volume cheio,
     * até acabar; o principal, se ainda estava na que saía, passa para ela, calado.
     */
    private fun finishFade() {
        val second = incoming
        if (!outgoingOnMain) releaseLead()
        incoming = null
        incomingLevel = 0f
        state = State.IDLE
        if (second == null) {
            mainLevel = FULL_VOLUME
            endMix()
            applyLevels()
            return
        }
        // A que entra nunca saiu (um link que travou): o principal toca ela ele mesmo, em vez
        // de espelhar, calado, um player sem som.
        if (stuck && !second.isPlaying) return finishOnMain(second)
        if (outgoingOnMain) {
            outgoingOnMain = false
            // O principal passa antes de o som ser entregue a ela: o silêncio do SponsorBlock é da faixa do principal.
            if (!moveMainTo(second.currentPosition)) return second.release()
        }
        lead = second
        leadLevel = FULL_VOLUME
        mainLevel = 0f
        endMix()
        incomingItem = null
        startMirror()
        applyLevels()
    }

    /** O fim do crossfade em que a que entra não saiu: ela deixa o player dela, e o principal a toca. */
    private fun finishOnMain(second: ExoPlayer) {
        val position = second.currentPosition
        second.release()
        if (outgoingOnMain) {
            outgoingOnMain = false
            if (!moveMainTo(position)) return
        } else {
            // O principal já estava nela, calado, desde o começo do crossfade: volta ao ponto
            // em que ela parou, para não começar a soar já no meio.
            own {
                ownSeeks++
                main.seekTo(position)
            }
        }
        mainLevel = FULL_VOLUME
        endMix()
        incomingItem = null
        outgoingMute = 1f
        applyLevels()
    }

    /** O principal começa a espelhar o [lead]: os acertos e as marcas da faixa recomeçam. */
    private fun startMirror() {
        lastResyncAt = SystemClock.elapsedRealtime()
        resyncs = 0
        // O atraso aprendido numa faixa (um link lento) não vale para a próxima (um arquivo).
        lagMs = 0L
        measureLag = false
        endedAt = 0L
        stalledSince = 0L
        outgoingMute = 1f
    }

    /** Fim da transição do AutoDJ: a faixa nova volta à velocidade do usuário. */
    private fun endMix() {
        mix = null
        if (!drivesSpeed) return
        lead?.setPlaybackSpeed(baseSpeed)
        incoming?.setPlaybackSpeed(baseSpeed)
        own { main.setPlaybackSpeed(baseSpeed) }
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
     * Deixa o crossfade que ainda não terminou: a faixa que sai volta ao volume cheio onde
     * está. Se o principal já passou para a que entra, não há para onde voltar: para tudo.
     */
    private fun abandon() {
        if (state == State.RUNNING && !outgoingOnMain) return stopAll()
        releaseIncoming()
        requested = null
        if (state == State.RUNNING) mainLevel = FULL_VOLUME
        outgoingOnMain = false
        outgoingItem = null
        incomingItem = null
        endMix()
        state = State.IDLE
        applyLevels()
    }

    /** Para tudo o que toca fora do principal, que volta ao volume cheio. */
    private fun stopAll() {
        releaseIncoming()
        releaseLead()
        releaseDraining()
        requested = null
        outgoingOnMain = false
        outgoingItem = null
        incomingItem = null
        endMix()
        state = State.IDLE
        heldAt = 0L
        mainLevel = FULL_VOLUME
        applyLevels()
    }

    /**
     * O som volta ao principal (uma troca comum de faixa). Com [drain], numa passagem
     * automática, o último pedaço da faixa no [lead] ainda soa, descendo, se for curto.
     */
    private fun endMirror(drain: Boolean) {
        val old = lead
        lead = null
        mainLevel = FULL_VOLUME
        endedAt = 0L
        stalledSince = 0L
        // Uma faixa escolhida: nem o fim da anterior segue soando.
        if (!drain) releaseDraining()
        if (old != null) {
            val remaining = remainingMs(old)
            if (drain && heldAt == 0L && old.playbackState != Player.STATE_ENDED && MirrorSync.shouldDrain(remaining)) {
                releaseDraining()
                val now = SystemClock.elapsedRealtime()
                draining = old
                drainFrom = leadLevel
                drainLevel = leadLevel
                drainStart = now
                drainUntil = now + (remaining ?: 0L)
            } else {
                old.release()
            }
        }
        applyLevels()
        schedule()
    }

    /** O fim da faixa anterior desce até o silêncio enquanto acaba. */
    private fun drain() {
        val old = draining ?: return
        val now = SystemClock.elapsedRealtime()
        if (old.playbackState == Player.STATE_ENDED || now >= drainUntil) return releaseDraining()
        drainLevel = MirrorSync.drainLevel(drainFrom, now - drainStart, drainUntil - drainStart)
        applyLevels()
    }

    /**
     * Mantém o principal, calado, no ponto do player que dá o som. Se este acabou a faixa antes
     * dele, o principal vai ao fim dela, para a próxima começar já. O som volta ao principal
     * quando o outro trava carregando, quando o principal não consegue ir ao fim da faixa, ou
     * com a repetição A-B, que marca e volta pelo ponto do principal.
     */
    private fun keepMirror() {
        val source = lead ?: return
        if (!sameItem(main.currentMediaItem, source.currentMediaItem)) return endMirror(drain = false)
        val now = SystemClock.elapsedRealtime()
        if (source.playbackState == Player.STATE_ENDED) return reachEnd(now)
        if (!allowed()) return handBack(source)
        // O outro travou carregando, e o principal toca: o som volta ao principal, de onde ele está.
        if (source.playbackState == Player.STATE_BUFFERING && main.isPlaying) {
            if (stalledSince == 0L) stalledSince = now
            if (now - stalledSince > MirrorSync.STALL_MS) endMirror(drain = false)
            return
        }
        stalledSince = 0L
        if (!main.isPlaying || !source.isPlaying) return
        val behind = source.currentPosition - main.currentPosition
        if (measureLag && now - lastResyncAt >= MirrorSync.LAG_SETTLE_MS) {
            measureLag = false
            lagMs = MirrorSync.nextLag(lagMs, behind)
        }
        val left = remainingMs(source)
        // Perto do fim, um salto à frente faria o principal passar para a próxima antes da hora.
        if (left != null && left < lagMs + END_GUARD_MS) return
        if (MirrorSync.needsResync(main.currentPosition, source.currentPosition, now - lastResyncAt, resyncs)) {
            lastResyncAt = now
            resyncs++
            measureLag = true
            val duration = main.duration
            var target = source.currentPosition + lagMs
            if (duration != C.TIME_UNSET) target = target.coerceAtMost(duration - 1)
            own {
                ownSeeks++
                main.seekTo(target)
            }
        }
    }

    /**
     * O [lead] acabou a faixa antes do principal: o principal vai ao fim dela, calado, para a
     * próxima começar já. Se ele não pode ir (uma faixa sem salto, a duração desconhecida) ou
     * não sai dela logo, o som volta a ele para tocar o pouco que falta.
     */
    private fun reachEnd(now: Long) {
        if (!main.playWhenReady) return
        if (endedAt != 0L) {
            if (now - endedAt > MirrorSync.END_WAIT_MS) endMirror(drain = false)
            return
        }
        val duration = main.duration
        if (duration == C.TIME_UNSET || !main.isCurrentMediaItemSeekable) return endMirror(drain = false)
        endedAt = now
        if (main.currentPosition < duration) {
            own {
                ownSeeks++
                main.seekTo(duration)
            }
        }
    }

    /** O som volta ao principal no ponto exato do outro, para o que depende da posição dele (a repetição A-B). */
    private fun handBack(source: ExoPlayer) {
        val position = source.currentPosition
        own {
            ownSeeks++
            main.seekTo(position)
        }
        endMirror(drain = false)
    }

    /** O principal avançou ou voltou dentro da faixa (pela pessoa, um capítulo, o SponsorBlock). */
    private fun seekedInPlace(positionMs: Long) {
        when (state) {
            State.RUNNING -> {
                // Na faixa que sai: o crossfade é deixado, e ela segue. Na que entra: ele termina já.
                if (outgoingOnMain) return abandon()
                finishFade()
            }
            State.PREPARING -> if (automatic) abandon()
            State.IDLE -> Unit
        }
        lead?.seekTo(positionMs)
        if (lead != null) startMirror()
    }

    /** Segue a pausa e a volta do principal (pela pessoa, o foco de áudio, uma ligação). */
    private fun followPause() {
        if (!main.playWhenReady || main.playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE) {
            if (state == State.PREPARING) settle()
            hold()
        } else {
            resumeHeld()
        }
    }

    /** Uma pausa: todos param juntos, onde estão, e o crossfade espera, com os volumes guardados. */
    private fun hold() {
        if (heldAt != 0L) return
        heldAt = SystemClock.elapsedRealtime()
        handler.removeCallbacks(tick)
        releaseDraining()
        lead?.pause()
        incoming?.pause()
    }

    /** A volta da pausa: todos seguem juntos de onde pararam, e o crossfade continua. */
    private fun resumeHeld() {
        if (heldAt == 0L) return
        val now = SystemClock.elapsedRealtime()
        // O tempo parado não conta: nem para a faixa que entra, nem para o limite de espera dela.
        rampStart += now - heldAt
        lastRampAt = now
        lastResyncAt = now
        measureLag = false
        if (endedAt != 0L) endedAt = now
        stalledSince = 0L
        heldAt = 0L
        lead?.play()
        if (state == State.RUNNING) incoming?.play()
        schedule()
    }

    /** O player com a faixa que sai: o principal, ou o [lead] que o principal espelhava. */
    private fun outgoingPlayer(): ExoPlayer? = if (outgoingOnMain) main else lead

    private fun helperListener(player: ExoPlayer) = object : Player.Listener {
        override fun onPlayerError(error: PlaybackException) {
            handler.post { helperFailed(player) }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_ENDED) handler.post { schedule() }
        }
    }

    /** Um dos outros players falhou: o som volta ao principal, ou a troca fica a comum. */
    private fun helperFailed(player: ExoPlayer) {
        when {
            player === incoming && state == State.PREPARING -> giveUp()
            player === incoming -> stopAll()
            player === lead && state == State.RUNNING -> releaseLead()
            player === lead -> endMirror(drain = false)
            player === draining -> releaseDraining()
        }
    }

    /** Quanto falta da faixa num player, em tempo real (na velocidade dele), ou null se não se sabe. */
    private fun remainingMs(player: Player): Long? {
        val duration = player.duration
        if (duration == C.TIME_UNSET) return null
        val speed = player.playbackParameters.speed.takeIf { it > 0f } ?: 1f
        return ((duration - player.currentPosition).coerceAtLeast(0L) / speed).toLong()
    }

    private fun releaseIncoming() {
        incoming?.release()
        incoming = null
        incomingLevel = 0f
    }

    private fun releaseLead() {
        lead?.release()
        lead = null
        leadLevel = FULL_VOLUME
        outgoingMute = 1f
    }

    private fun releaseDraining() {
        draining?.release()
        draining = null
        drainLevel = 0f
    }

    /**
     * Aplica a cada player o volume do crossfade e o fade curto. O silêncio do SponsorBlock vale
     * só para o player de onde sai o som da faixa do principal ([owner]); no crossfade em que o
     * principal já passou para a que entra, a que sai guarda o dela ([outgoingMute]).
     */
    private fun applyLevels() {
        val owner = owner()
        fun gainOf(player: Player) = fadeGain * (if (player === owner) muteGain else 1f)
        val leadMute = if (state == State.RUNNING && !outgoingOnMain) outgoingMute else 1f
        main.volume = mainLevel * gainOf(main)
        lead?.let { it.volume = leadLevel * gainOf(it) * leadMute }
        incoming?.let { it.volume = incomingLevel * gainOf(it) }
        draining?.let { it.volume = drainLevel * fadeGain }
    }

    /** O player de onde sai o som da faixa em que o principal está. */
    private fun owner(): Player = when {
        state == State.RUNNING && !outgoingOnMain -> incoming ?: main
        else -> lead ?: main
    }

    /** A mesma faixa, ainda que em outro objeto (trocada por outra versão dela na fila). */
    private fun sameItem(a: MediaItem?, b: MediaItem?): Boolean = a != null && b != null && (a === b || a.mediaId == b.mediaId)

    private fun markOwnTransition(mediaId: String?) {
        ownTransition = true
        ownItemId = mediaId
        handler.post {
            ownTransition = false
            ownItemId = null
        }
    }

    /** O que o próprio crossfade faz no principal: os ouvintes o reconhecem por [isOwnChange]. */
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
        /** Perto do fim da faixa, além do avanço, o principal calado não é mais acertado. */
        const val END_GUARD_MS = 2_000L
    }
}
