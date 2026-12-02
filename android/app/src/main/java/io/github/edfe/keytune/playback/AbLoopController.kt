package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Bundle
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.PlayerMessage
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AbLoopState
import io.github.edfe.keytune.core.AbRange
import io.github.edfe.keytune.core.AbRepeat
import io.github.edfe.keytune.core.Bookmark
import io.github.edfe.keytune.core.PositionText

/**
 * A repetição A-B do player, como no Windows: o primeiro toque marca o início, o segundo o
 * fim e liga a repetição, o terceiro desliga. Também repete o trecho entre dois marcadores.
 * Cada comando devolve a frase que a tela fala.
 */
@OptIn(UnstableApi::class)
internal class AbLoopController(
    private val context: Context,
    private val player: ExoPlayer,
    private val bookmarksFor: (String) -> List<Bookmark>,
    private val changed: () -> Unit,
) {
    private val loop = AbLoopState()
    private var message: PlayerMessage? = null

    /** O trecho repetindo ou o início já marcado: o crossfade espera a repetição acabar. */
    val isActive: Boolean get() = loop.isLooping || loop.pendingStartMs != null

    fun press(): String {
        if (player.currentMediaItem == null || player.isCurrentMediaItemLive) return context.getString(R.string.ab_unavailable)
        val text = when (val result = loop.press(player.currentPosition)) {
            is AbLoopState.Result.StartMarked ->
                context.getString(R.string.ab_start_marked, PositionText.format(result.positionMs))
            is AbLoopState.Result.LoopOn -> {
                arm(result.range)
                context.getString(R.string.ab_looping, PositionText.format(result.range.startMs), PositionText.format(result.range.endMs))
            }
            AbLoopState.Result.TooShort -> context.getString(R.string.ab_too_short)
            AbLoopState.Result.Off -> {
                disarm()
                context.getString(R.string.ab_off)
            }
        }
        changed()
        return text
    }

    fun loopBetweenBookmarks(): String {
        val item = player.currentMediaItem ?: return context.getString(R.string.ab_unavailable)
        val range = AbRepeat.betweenBookmarks(bookmarksFor(item.mediaId), player.currentPosition)
            ?: return context.getString(R.string.ab_no_bookmark_after)
        loop.set(range)
        arm(range)
        changed()
        return context.getString(R.string.ab_looping, PositionText.format(range.startMs), PositionText.format(range.endMs))
    }

    fun clear(announce: Boolean): String {
        val wasActive = isActive
        loop.clear()
        disarm()
        changed()
        return context.getString(if (wasActive || announce) R.string.ab_off else R.string.ab_none)
    }

    /** O trecho e o início marcado, no estado que as telas leem. */
    fun putState(extras: Bundle) {
        loop.range?.let {
            extras.putLong(PlaybackCommands.EXTRA_AB_START, it.startMs)
            extras.putLong(PlaybackCommands.EXTRA_AB_END, it.endMs)
        }
        loop.pendingStartMs?.let { extras.putLong(PlaybackCommands.EXTRA_AB_PENDING, it) }
    }

    /** Uma mensagem do player no ponto B volta ao ponto A; ela fica valendo a cada passagem. */
    private fun arm(range: AbRange) {
        disarm()
        // A mensagem segue a faixa mesmo se a fila for reorganizada; por isso a conferência
        // é pela própria faixa, não pela posição dela na fila.
        val index = player.currentMediaItemIndex
        val item = player.currentMediaItem
        message = player.createMessage { _, _ ->
            if (loop.range == range && player.currentMediaItem === item) player.seekTo(player.currentMediaItemIndex, range.startMs)
        }
            .setLooper(Looper.getMainLooper())
            .setPosition(index, range.endMs)
            .setDeleteAfterDelivery(false)
            .send()
        if (player.currentPosition !in range.startMs until range.endMs) player.seekTo(index, range.startMs)
    }

    private fun disarm() {
        message?.cancel()
        message = null
    }
}
