package io.github.edfe.keytune.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.FlagSet
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import io.github.edfe.keytune.data.Settings

/**
 * O player que a sessão mostra às telas, fones, relógio, carro e tela de bloqueio: avançar
 * e voltar usam o passo das configurações na hora, mesmo depois que ele muda; pausar e
 * parar passam pelo fade curto (no meio de um crossfade, com as duas faixas juntas); e
 * trocar de faixa pelos controles passa pelo crossfade, quando ele vale também para a troca
 * manual.
 */
@OptIn(UnstableApi::class)
internal class SeekStepPlayer(
    private val exo: ExoPlayer,
    private val settings: Settings,
    private val shortFade: ShortFade,
    private val crossfader: Crossfader,
    /** A música que a rádio atual anuncia, ou vazio. */
    private val radioTitle: () -> String,
) : ForwardingPlayer(exo) {
    private val stepMs: Long get() = settings.seekStepSeconds * 1000L
    /** Quem ouve este player (a sessão), para receber a música da rádio quando ela muda. */
    private val metadataListeners = mutableListOf<Player.Listener>()

    override fun addListener(listener: Player.Listener) {
        super.addListener(listener)
        metadataListeners += listener
    }

    override fun removeListener(listener: Player.Listener) {
        super.removeListener(listener)
        metadataListeners -= listener
    }

    /** Numa rádio, a música que o stream anuncia entra na linha do artista; o título continua a estação. */
    override fun getMediaMetadata(): MediaMetadata {
        val metadata = super.getMediaMetadata()
        val title = radioTitle()
        if (title.isEmpty()) return metadata
        val radio = MediaItems.isLiveRadio(metadata) || (exo.currentMediaItem?.mediaMetadata?.let(MediaItems::isLiveRadio) ?: false)
        return if (radio) metadata.buildUpon().setArtist(title).build() else metadata
    }

    /** Avisa a sessão de que [getMediaMetadata] mudou sem o player perceber (a música da rádio). */
    fun refreshMetadata() {
        val metadata = mediaMetadata
        val events = Player.Events(FlagSet.Builder().add(Player.EVENT_MEDIA_METADATA_CHANGED).build())
        metadataListeners.toList().forEach { listener ->
            listener.onMediaMetadataChanged(metadata)
            listener.onEvents(this, events)
        }
    }

    override fun play() {
        shortFade.cancel()
        super.play()
    }

    override fun pause() {
        // No meio de um crossfade, as duas faixas descem juntas e esperam a volta, sem corte.
        crossfader.beforeFade()
        shortFade.run { exo.pause() }
    }

    override fun setPlayWhenReady(playWhenReady: Boolean) {
        if (playWhenReady) play() else pause()
    }

    override fun stop() {
        crossfader.beforeFade()
        shortFade.run {
            crossfader.settle()
            exo.stop()
        }
    }

    override fun seekToNext() {
        if (exo.hasNextMediaItem()) changeToNext() else super.seekToNext()
    }

    override fun seekToNextMediaItem() {
        if (exo.hasNextMediaItem()) changeToNext() else super.seekToNextMediaItem()
    }

    private fun changeToNext() =
        crossfader.change({ Crossfader.Target(exo.nextMediaItemIndex) }) { exo.seekToNextMediaItem() }

    private fun changeToPrevious() =
        crossfader.change({ Crossfader.Target(exo.previousMediaItemIndex) }) { exo.seekToPreviousMediaItem() }

    override fun seekToPrevious() {
        // Depois dos primeiros segundos, "anterior" volta ao começo da mesma faixa: não é troca.
        if (exo.hasPreviousMediaItem() && exo.currentPosition <= exo.maxSeekToPreviousPosition) {
            changeToPrevious()
        } else {
            super.seekToPrevious()
        }
    }

    override fun seekToPreviousMediaItem() {
        if (exo.hasPreviousMediaItem()) changeToPrevious() else super.seekToPreviousMediaItem()
    }

    override fun seekToDefaultPosition(mediaItemIndex: Int) {
        if (mediaItemIndex != exo.currentMediaItemIndex) {
            crossfader.change({ Crossfader.Target(mediaItemIndex) }) { exo.seekToDefaultPosition(mediaItemIndex) }
        } else {
            super.seekToDefaultPosition(mediaItemIndex)
        }
    }

    override fun seekTo(mediaItemIndex: Int, positionMs: Long) {
        if (mediaItemIndex != exo.currentMediaItemIndex) {
            crossfader.change({ Crossfader.Target(mediaItemIndex, positionMs) }) { exo.seekTo(mediaItemIndex, positionMs) }
        } else {
            super.seekTo(mediaItemIndex, positionMs)
        }
    }

    /**
     * A posição de onde sai o som: depois de um crossfade, o principal só espelha, calado, a
     * faixa que outro player toca, e pode estar um pouco à frente ou atrás dele.
     */
    override fun getCurrentPosition(): Long = crossfader.soundingPositionMs ?: super.getCurrentPosition()

    override fun getContentPosition(): Long =
        if (isPlayingAd) super.getContentPosition() else crossfader.soundingPositionMs ?: super.getContentPosition()

    override fun getBufferedPosition(): Long = super.getBufferedPosition().coerceAtLeast(currentPosition)

    override fun getContentBufferedPosition(): Long = super.getContentBufferedPosition().coerceAtLeast(contentPosition)

    override fun getSeekBackIncrement(): Long = stepMs

    override fun getSeekForwardIncrement(): Long = stepMs

    override fun seekBack() = seekByStep(-stepMs)

    override fun seekForward() = seekByStep(stepMs)

    private fun seekByStep(deltaMs: Long) {
        if (!isCurrentMediaItemSeekable) return
        var target = (currentPosition + deltaMs).coerceAtLeast(0)
        val length = duration
        if (length != C.TIME_UNSET) target = target.coerceAtMost(length)
        seekTo(target)
    }
}
