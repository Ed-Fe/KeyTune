package io.github.edfe.keytune.playback

import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.TextureView
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.FlagSet
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultShuffleOrder
import androidx.media3.exoplayer.source.ShuffleOrder
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Proxy

/**
 * O player do serviço e da sessão (notificação, telas, fones, relógio, carro): por trás dele
 * há dois ExoPlayer iguais, e ele é sempre o que toca agora ([active]). O outro ([standby])
 * fica parado e vazio, pronto para o crossfade.
 *
 * No crossfade, a faixa que entra carrega no [standby], com uma cópia da fila, e começa do
 * começo dela. Quando ela começa a soar, os papéis se invertem ([swap]): ela passa a ser a do
 * serviço, com a fila, o título e os controles, e a que sai segue sozinha no outro player,
 * descendo até acabar. Nenhuma faixa troca de player no meio, e cada uma é baixada e tocada
 * uma vez só.
 *
 * Tudo o que não está aqui vai direto para o [active]. Quem ouve este player (o serviço, a
 * sessão) passa junto para o outro na troca e recebe os avisos dela, como numa passagem de
 * faixa comum. Enquanto o [standby] tem a cópia da fila ([standbyFollowsQueue]), as mudanças
 * na fila valem para os dois, para a cópia não ficar diferente.
 */
@OptIn(UnstableApi::class)
internal class SwitchingPlayer private constructor(
    private val slot: Slot,
    standby: ExoPlayer,
) : ExoPlayer by slot.forward {
    constructor(first: ExoPlayer, second: ExoPlayer) : this(Slot(first), second)

    /** O player que toca agora, e para onde vai tudo o que este recebe. */
    private class Slot(var active: ExoPlayer) {
        val forward: ExoPlayer = Proxy.newProxyInstance(
            ExoPlayer::class.java.classLoader,
            arrayOf(ExoPlayer::class.java),
        ) { _, method, args ->
            try {
                method.invoke(active, *(args ?: emptyArray()))
            } catch (error: InvocationTargetException) {
                throw error.targetException
            }
        } as ExoPlayer
    }

    /** O player que toca agora: o da fila, do título e dos controles. */
    val active: ExoPlayer get() = slot.active

    /** O outro player: parado e vazio, ou carregando a faixa que entra no crossfade. */
    var standby: ExoPlayer = standby
        private set

    /** Se o [standby] tem uma cópia da fila, que acompanha as mudanças nela. */
    var standbyFollowsQueue = false
        private set

    /** A fila foi trocada inteira com a cópia ainda no [standby]: ela não vale mais. */
    var onQueueReplaced: () -> Unit = {}

    private val listeners = mutableListOf<Player.Listener>()
    /** A saída de vídeo das telas, refeita no player que passa a tocar. */
    private var videoOutput: ((ExoPlayer) -> Unit)? = null
    private var preload = ExoPlayer.PreloadConfiguration.DEFAULT
    private var preloadSuspended = false

    init {
        // A mesma sessão de áudio nos dois: o equalizador vale para as duas faixas.
        standby.audioSessionId = slot.active.audioSessionId
    }

    override fun addListener(listener: Player.Listener) {
        if (listener in listeners) return
        listeners += listener
        active.addListener(listener)
    }

    override fun removeListener(listener: Player.Listener) {
        listeners -= listener
        active.removeListener(listener)
    }

    override fun release() {
        listeners.clear()
        slot.active.release()
        standby.release()
    }

    // --- O que vale para os dois players -----------------------------------------------

    /** A sessão de áudio do equalizador é a mesma nos dois. */
    override fun setAudioSessionId(audioSessionId: Int) {
        active.audioSessionId = audioSessionId
        standby.audioSessionId = audioSessionId
    }

    /** O carregamento antecipado da próxima faixa, que o crossfade suspende ([suspendPreload]). */
    override fun setPreloadConfiguration(preloadConfiguration: ExoPlayer.PreloadConfiguration) {
        preload = preloadConfiguration
        active.preloadConfiguration = activePreload()
    }

    /**
     * Com o crossfade a caminho, a próxima faixa não é carregada antes da hora pelo player que
     * toca: ela vai carregar no [standby], e seria baixada duas vezes.
     */
    fun suspendPreload(suspended: Boolean) {
        if (suspended == preloadSuspended) return
        preloadSuspended = suspended
        active.preloadConfiguration = activePreload()
    }

    private fun activePreload() = if (preloadSuspended) ExoPlayer.PreloadConfiguration.DEFAULT else preload

    // --- A fila: com a cópia no reserva, as mudanças valem para os dois ---------------

    private inline fun editQueue(edit: ExoPlayer.() -> Unit) {
        active.edit()
        if (standbyFollowsQueue) standby.edit()
    }

    private inline fun replaceQueue(replace: ExoPlayer.() -> Unit) {
        if (standbyFollowsQueue) onQueueReplaced()
        active.replace()
    }

    override fun addMediaItem(mediaItem: MediaItem) = editQueue { addMediaItem(mediaItem) }

    override fun addMediaItem(index: Int, mediaItem: MediaItem) = editQueue { addMediaItem(index, mediaItem) }

    override fun addMediaItems(mediaItems: List<MediaItem>) = editQueue { addMediaItems(mediaItems) }

    override fun addMediaItems(index: Int, mediaItems: List<MediaItem>) = editQueue { addMediaItems(index, mediaItems) }

    override fun moveMediaItem(currentIndex: Int, newIndex: Int) = editQueue { moveMediaItem(currentIndex, newIndex) }

    override fun moveMediaItems(fromIndex: Int, toIndex: Int, newIndex: Int) = editQueue { moveMediaItems(fromIndex, toIndex, newIndex) }

    override fun replaceMediaItem(index: Int, mediaItem: MediaItem) = editQueue { replaceMediaItem(index, mediaItem) }

    override fun replaceMediaItems(fromIndex: Int, toIndex: Int, mediaItems: List<MediaItem>) =
        editQueue { replaceMediaItems(fromIndex, toIndex, mediaItems) }

    override fun removeMediaItem(index: Int) = editQueue { removeMediaItem(index) }

    override fun removeMediaItems(fromIndex: Int, toIndex: Int) = editQueue { removeMediaItems(fromIndex, toIndex) }

    override fun setShuffleOrder(shuffleOrder: ShuffleOrder) = editQueue { setShuffleOrder(shuffleOrder) }

    override fun clearMediaItems() = replaceQueue { clearMediaItems() }

    override fun setMediaItem(mediaItem: MediaItem) = replaceQueue { setMediaItem(mediaItem) }

    override fun setMediaItem(mediaItem: MediaItem, startPositionMs: Long) = replaceQueue { setMediaItem(mediaItem, startPositionMs) }

    override fun setMediaItem(mediaItem: MediaItem, resetPosition: Boolean) = replaceQueue { setMediaItem(mediaItem, resetPosition) }

    override fun setMediaItems(mediaItems: List<MediaItem>) = replaceQueue { setMediaItems(mediaItems) }

    override fun setMediaItems(mediaItems: List<MediaItem>, resetPosition: Boolean) =
        replaceQueue { setMediaItems(mediaItems, resetPosition) }

    override fun setMediaItems(mediaItems: List<MediaItem>, startIndex: Int, startPositionMs: Long) =
        replaceQueue { setMediaItems(mediaItems, startIndex, startPositionMs) }

    // --- A saída de vídeo ----------------------------------------------------------------

    private fun showVideo(output: ((ExoPlayer) -> Unit)?) {
        videoOutput = output
        if (output == null) active.clearVideoSurface() else output(active)
    }

    override fun setVideoSurface(surface: Surface?) = showVideo(surface?.let { s -> { p: ExoPlayer -> p.setVideoSurface(s) } })

    override fun clearVideoSurface() = showVideo(null)

    override fun clearVideoSurface(surface: Surface?) {
        active.clearVideoSurface(surface)
        videoOutput = null
    }

    override fun setVideoSurfaceHolder(surfaceHolder: SurfaceHolder?) =
        showVideo(surfaceHolder?.let { h -> { p: ExoPlayer -> p.setVideoSurfaceHolder(h) } })

    override fun clearVideoSurfaceHolder(surfaceHolder: SurfaceHolder?) {
        active.clearVideoSurfaceHolder(surfaceHolder)
        videoOutput = null
    }

    override fun setVideoSurfaceView(surfaceView: SurfaceView?) =
        showVideo(surfaceView?.let { v -> { p: ExoPlayer -> p.setVideoSurfaceView(v) } })

    override fun clearVideoSurfaceView(surfaceView: SurfaceView?) {
        active.clearVideoSurfaceView(surfaceView)
        videoOutput = null
    }

    override fun setVideoTextureView(textureView: TextureView?) =
        showVideo(textureView?.let { v -> { p: ExoPlayer -> p.setVideoTextureView(v) } })

    override fun clearVideoTextureView(textureView: TextureView?) {
        active.clearVideoTextureView(textureView)
        videoOutput = null
    }

    // --- O crossfade --------------------------------------------------------------------

    /**
     * Põe no [standby] a fila do player que toca, os modos (repetição, aleatório na mesma
     * ordem, pausar ao fim da faixa), a velocidade, o pular silêncio e as faixas escolhidas
     * (legendas), começando em [index], [positionMs]. Ele fica parado, até o [swap].
     */
    fun copyQueueToStandby(index: Int, positionMs: Long) {
        val from = active
        val to = standby
        to.stop()
        to.setMediaItems((0 until from.mediaItemCount).map(from::getMediaItemAt), index, positionMs)
        copyModes(from, to)
        to.prepare()
        standbyFollowsQueue = true
    }

    /** Os modos e ajustes do player que toca passam ao [standby] (de novo logo antes do [swap]). */
    fun copyModesToStandby() = copyModes(active, standby)

    private fun copyModes(from: ExoPlayer, to: ExoPlayer) {
        to.repeatMode = from.repeatMode
        to.pauseAtEndOfMediaItems = from.pauseAtEndOfMediaItems
        to.skipSilenceEnabled = from.skipSilenceEnabled
        to.playbackParameters = from.playbackParameters
        to.trackSelectionParameters = from.trackSelectionParameters
        to.shuffleModeEnabled = from.shuffleModeEnabled
        if (from.shuffleModeEnabled) shuffleOrderOf(from)?.let(to::setShuffleOrder)
    }

    /** A ordem do aleatório do player, para a próxima faixa ser a mesma nos dois. */
    private fun shuffleOrderOf(player: ExoPlayer): ShuffleOrder? {
        val timeline = player.currentTimeline
        if (timeline.isEmpty) return null
        val order = ArrayList<Int>(timeline.windowCount)
        var index = timeline.getFirstWindowIndex(true)
        while (index != C.INDEX_UNSET && order.size < timeline.windowCount) {
            order += index
            index = timeline.getNextWindowIndex(index, Player.REPEAT_MODE_OFF, true)
        }
        if (order.size != timeline.windowCount) return null
        return DefaultShuffleOrder(order.toIntArray(), System.nanoTime())
    }

    /** Esvazia o [standby]: a cópia da fila deixa de valer. */
    fun clearStandby() {
        standbyFollowsQueue = false
        standby.stop()
        standby.clearMediaItems()
    }

    /**
     * A faixa que entra, no [standby], passa a ser a do serviço: ele vira o [active], com quem
     * ouve, o foco de áudio, a saída de vídeo e o aviso dos fones desconectados, e todos recebem
     * a troca de faixa ([discontinuityReason], [transitionReason]). O player de antes, que fica
     * com a faixa que sai, passa a ser o [standby] e só toca até o fim dela.
     */
    fun swap(@Player.DiscontinuityReason discontinuityReason: Int, @Player.MediaItemTransitionReason transitionReason: Int) {
        val old = active
        val next = standby
        val oldPosition = positionOf(old)
        val wasState = old.playbackState
        val wasPlayWhenReady = old.playWhenReady
        val wasPlaying = old.isPlaying
        val wasLoading = old.isLoading
        val wasParameters = old.playbackParameters
        standbyFollowsQueue = false
        for (listener in listeners) {
            old.removeListener(listener)
            next.addListener(listener)
        }
        videoOutput?.let { output ->
            old.clearVideoSurface()
            output(next)
        }
        // Só o player que toca a faixa do serviço tem o foco de áudio e para com os fones desconectados.
        old.setAudioAttributes(old.audioAttributes, false)
        old.setHandleAudioBecomingNoisy(false)
        next.setAudioAttributes(next.audioAttributes, true)
        next.setHandleAudioBecomingNoisy(true)
        old.preloadConfiguration = ExoPlayer.PreloadConfiguration.DEFAULT
        slot.active = next
        standby = old
        next.preloadConfiguration = activePreload()
        // A faixa que sai fica sozinha no player de antes: ele não passa para outra no fim dela.
        keepOnlyCurrent(old)
        announce(oldPosition, discontinuityReason, transitionReason, wasState, wasPlayWhenReady, wasPlaying, wasLoading, wasParameters)
    }

    private fun keepOnlyCurrent(player: ExoPlayer) {
        val index = player.currentMediaItemIndex
        val count = player.mediaItemCount
        if (index + 1 < count) player.removeMediaItems(index + 1, count)
        if (index > 0) player.removeMediaItems(0, index)
        player.repeatMode = Player.REPEAT_MODE_OFF
        player.shuffleModeEnabled = false
        player.pauseAtEndOfMediaItems = false
    }

    /** Os avisos de uma passagem de faixa, na ordem do ExoPlayer, para quem ouve este player. */
    private fun announce(
        oldPosition: Player.PositionInfo,
        @Player.DiscontinuityReason discontinuityReason: Int,
        @Player.MediaItemTransitionReason transitionReason: Int,
        wasState: Int,
        wasPlayWhenReady: Boolean,
        wasPlaying: Boolean,
        wasLoading: Boolean,
        wasParameters: PlaybackParameters,
    ) {
        val now = active
        val flags = FlagSet.Builder()
        val targets = listeners.toList()
        // A fila é a mesma: os outros players só precisam ler a do player novo.
        targets.forEach { it.onTimelineChanged(now.currentTimeline, Player.TIMELINE_CHANGE_REASON_SOURCE_UPDATE) }
        flags.add(Player.EVENT_TIMELINE_CHANGED)
        val newPosition = positionOf(now)
        targets.forEach { it.onPositionDiscontinuity(oldPosition, newPosition, discontinuityReason) }
        flags.add(Player.EVENT_POSITION_DISCONTINUITY)
        targets.forEach { it.onMediaItemTransition(now.currentMediaItem, transitionReason) }
        flags.add(Player.EVENT_MEDIA_ITEM_TRANSITION)
        targets.forEach { it.onTracksChanged(now.currentTracks) }
        flags.add(Player.EVENT_TRACKS_CHANGED)
        targets.forEach { it.onMediaMetadataChanged(now.mediaMetadata) }
        flags.add(Player.EVENT_MEDIA_METADATA_CHANGED)
        if (now.playbackState != wasState) {
            targets.forEach { it.onPlaybackStateChanged(now.playbackState) }
            flags.add(Player.EVENT_PLAYBACK_STATE_CHANGED)
        }
        if (now.playWhenReady != wasPlayWhenReady) {
            targets.forEach { it.onPlayWhenReadyChanged(now.playWhenReady, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST) }
            flags.add(Player.EVENT_PLAY_WHEN_READY_CHANGED)
        }
        if (now.isLoading != wasLoading) {
            targets.forEach { it.onIsLoadingChanged(now.isLoading) }
            flags.add(Player.EVENT_IS_LOADING_CHANGED)
        }
        if (now.isPlaying != wasPlaying) {
            targets.forEach { it.onIsPlayingChanged(now.isPlaying) }
            flags.add(Player.EVENT_IS_PLAYING_CHANGED)
        }
        if (now.playbackParameters != wasParameters) {
            targets.forEach { it.onPlaybackParametersChanged(now.playbackParameters) }
            flags.add(Player.EVENT_PLAYBACK_PARAMETERS_CHANGED)
        }
        targets.forEach { it.onAvailableCommandsChanged(now.availableCommands) }
        flags.add(Player.EVENT_AVAILABLE_COMMANDS_CHANGED)
        val events = Player.Events(flags.build())
        targets.forEach { it.onEvents(this, events) }
    }

    private fun positionOf(player: ExoPlayer): Player.PositionInfo {
        val timeline = player.currentTimeline
        val index = player.currentMediaItemIndex
        val periodIndex = player.currentPeriodIndex
        val window = if (timeline.isEmpty) null else timeline.getWindow(index, Timeline.Window())
        val periodUid = if (timeline.isEmpty) null else timeline.getPeriod(periodIndex, Timeline.Period(), true).uid
        return Player.PositionInfo(
            window?.uid,
            index,
            window?.mediaItem,
            periodUid,
            periodIndex,
            player.currentPosition,
            player.contentPosition,
            C.INDEX_UNSET,
            C.INDEX_UNSET,
        )
    }
}
