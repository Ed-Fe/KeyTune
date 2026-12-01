package io.github.edfe.keytune.ui

import androidx.fragment.app.Fragment
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues

/** Como as mídias de uma lista chegam: na hora, ou depois de montada (uma playlist inteligente). */
typealias ListLoader = ((List<MediaItem>) -> Unit) -> Unit

/**
 * As ações de tocar uma lista inteira (playlist, playlist inteligente ou lista da
 * biblioteca inteligente), com os mesmos nomes e na mesma ordem em todas as telas:
 * Tocar, Tocar em ordem aleatória e Adicionar à fila. As ações próprias de cada lista
 * vêm depois delas, e Apagar por último.
 */
object ListPlay {
    enum class Mode { PLAY, SHUFFLE, ENQUEUE }

    private fun label(fragment: Fragment, mode: Mode): String = fragment.getString(
        when (mode) {
            Mode.PLAY -> R.string.play
            Mode.SHUFFLE -> R.string.play_shuffled
            Mode.ENQUEUE -> R.string.add_to_queue
        },
    )

    fun rowActions(fragment: Fragment, load: ListLoader): List<RowAction> =
        Mode.entries.map { mode -> RowAction(label(fragment, mode)) { load { run(fragment, it, mode) } } }

    fun screenActions(fragment: Fragment, load: ListLoader): List<ScreenAction> =
        Mode.entries.map { mode -> ScreenAction(label(fragment, mode)) { load { run(fragment, it, mode) } } }

    /** Uma lista já pronta. */
    fun now(items: List<MediaItem>): ListLoader = { deliver -> deliver(items) }

    fun run(fragment: Fragment, items: List<MediaItem>, mode: Mode) {
        val main = fragment.activity as? MainActivity ?: return
        if (items.isEmpty()) {
            main.announce(fragment.getString(R.string.playlist_nothing_to_play))
            return
        }
        when (mode) {
            Mode.PLAY -> main.hub.play(items)
            Mode.SHUFFLE -> main.hub.play(items.shuffled())
            Mode.ENQUEUE -> {
                main.hub.enqueue(items)
                Cues.play(Cue.QUEUE_ADDED)
                main.announce(fragment.getString(R.string.added_count_to_queue, items.size), AnnounceKind.CONFIRMATIONS)
            }
        }
    }
}
