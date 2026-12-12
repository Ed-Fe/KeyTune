package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.os.SystemClock
import androidx.media3.common.C
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer
import io.github.edfe.keytune.playback.repeatLabel
import java.text.NumberFormat
import kotlin.math.abs

/**
 * Os textos do estado do player que o teclado (os anúncios do T e do S) e as opções do player
 * dizem do mesmo jeito: a velocidade, o tom, o tempo, a repetição A-B e o temporizador.
 */
object PlayerStateText {
    /** Uma rádio ou transmissão ao vivo: não há onde andar nem tempo total. */
    fun isLive(player: Player): Boolean = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)

    /** A velocidade com até duas casas, como "1,25x". */
    fun speedText(speed: Float): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 2
        return format.format(speed.toDouble()) + "x"
    }

    /** "Tom original" ou os semitons com o sinal, como "+2 semitons" e "-1 semitom". */
    fun pitchText(context: Context, semitones: Int): String {
        if (semitones == 0) return context.getString(R.string.pitch_original)
        val signed = (if (semitones > 0) "+" else "") + semitones
        return context.getString(if (abs(semitones) == 1) R.string.pitch_semitone else R.string.pitch_semitones, signed)
    }

    /**
     * Os minutos que faltam no temporizador, arredondados para cima: com 4 minutos e meio,
     * ainda "faltam 5 minutos". Null quando ele não está contando.
     */
    fun sleepMinutesLeft(state: Bundle): Int? {
        val endAt = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1L)
        if (endAt <= 0) return null
        val leftMs = (endAt - SystemClock.elapsedRealtime()).coerceAtLeast(0)
        return ((leftMs + SleepTimer.ONE_MINUTE_MS - 1) / SleepTimer.ONE_MINUTE_MS).toInt().coerceAtLeast(1)
    }

    /** O tempo (T): onde está, a duração e a porcentagem; ao vivo, só que é ao vivo. */
    fun timeText(context: Context, player: Player): String {
        if (isLive(player)) return context.getString(R.string.live)
        val position = player.currentPosition
        val duration = player.duration
        if (duration == C.TIME_UNSET || duration <= 0) return PositionText.format(position)
        val percent = (position * 100 / duration).toInt().coerceIn(0, 100)
        return context.getString(R.string.shortcut_time, PositionText.format(position), PositionText.format(duration), percent)
    }

    /**
     * O anúncio de status (S), na ordem do Windows: o que toca, a música da rádio, onde está
     * (ou que é ao vivo), o item na fila, a repetição A-B, o volume, o que não está no padrão
     * (velocidade, tom, aleatório e repetição) e o temporizador. [volume] vazio fica de fora.
     */
    fun statusText(context: Context, player: Player, state: Bundle, volume: String): String {
        val item = player.currentMediaItem ?: return context.getString(R.string.shortcut_status_nothing)
        val name = MediaItems.label(player.mediaMetadata).ifEmpty { item.mediaId }
        val parts = mutableListOf(
            context.getString(if (player.wantsToPlay) R.string.shortcut_status_playing else R.string.shortcut_status_paused, name),
        )
        state.getString(PlaybackCommands.EXTRA_RADIO_TITLE)?.takeIf { it.isNotEmpty() }?.let {
            parts += context.getString(R.string.shortcut_status_radio, it)
        }
        parts += if (isLive(player)) {
            context.getString(R.string.shortcut_status_live)
        } else {
            timeText(context, player).let { if (it.endsWith(".")) it else "$it." }
        }
        if (player.mediaItemCount > 1) {
            parts += context.getString(R.string.shortcut_status_item, player.currentMediaItemIndex + 1, player.mediaItemCount)
        }
        abStatusText(context, state)?.let { parts += it }
        volume.takeIf { it.isNotEmpty() }?.let { parts += it }
        val speed = player.playbackParameters.speed
        if (abs(speed - 1f) > 0.01f) parts += context.getString(R.string.speed_button, speedText(speed)) + "."
        val pitch = Shortcuts.semitones(player.playbackParameters.pitch)
        if (pitch != 0) parts += context.getString(R.string.pitch_announcement, pitchText(context, pitch))
        if (player.shuffleModeEnabled) parts += context.getString(R.string.shuffle_option_on) + "."
        val repeat = RepeatModes.of(player.repeatMode, state.getBoolean(PlaybackCommands.EXTRA_REPEAT_STOP))
        if (repeat != RepeatModes.OFF) parts += context.getString(repeatLabel(repeat)) + "."
        sleepStatusText(context, state)?.let { parts += it }
        return parts.joinToString(" ")
    }

    /** A repetição A-B no status, como no Windows; null sem ela. */
    fun abStatusText(context: Context, state: Bundle): String? {
        val start = state.getLong(PlaybackCommands.EXTRA_AB_START, -1L)
        val end = state.getLong(PlaybackCommands.EXTRA_AB_END, -1L)
        if (start >= 0 && end > start) {
            return context.getString(R.string.ab_looping, PositionText.format(start), PositionText.format(end))
        }
        if (state.containsKey(PlaybackCommands.EXTRA_AB_PENDING)) {
            return context.getString(R.string.shortcut_status_ab_pending, PositionText.format(state.getLong(PlaybackCommands.EXTRA_AB_PENDING)))
        }
        return null
    }

    /** O temporizador no status; null desligado. */
    fun sleepStatusText(context: Context, state: Bundle): String? {
        if (state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)) {
            return context.getString(R.string.shortcut_status_sleep_end_of_item)
        }
        val minutes = sleepMinutesLeft(state) ?: return null
        return if (minutes == 1) context.getString(R.string.sleep_left_one) else context.getString(R.string.sleep_left_many, minutes)
    }
}
