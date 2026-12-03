package io.github.edfe.keytune.ui

import androidx.fragment.app.Fragment
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.PlaylistResume
import io.github.edfe.keytune.playback.Cues

/** Como as mídias de uma lista chegam: na hora, ou depois de montada (uma playlist inteligente). */
typealias ListLoader = ((List<MediaItem>) -> Unit) -> Unit

/**
 * As ações de tocar uma lista inteira (playlist, playlist inteligente ou lista da
 * biblioteca inteligente), com os mesmos nomes e na mesma ordem em todas as telas:
 * Tocar, Tocar em ordem aleatória e Adicionar à fila. As ações próprias de cada lista
 * vêm depois delas, e Apagar por último.
 *
 * Numa playlist salva ([resumeId]), como no Windows, Tocar retoma a faixa e a posição em que
 * ela parou, e Recomeçar do início, logo depois, toca do primeiro item.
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

    fun rowActions(fragment: Fragment, load: ListLoader, resumeId: String? = null): List<RowAction> =
        modes(fragment, resumeId).map { (label, run) -> RowAction(label) { load { run(it) } } }

    fun screenActions(fragment: Fragment, load: ListLoader, resumeId: String? = null): List<ScreenAction> =
        modes(fragment, resumeId).map { (label, run) -> ScreenAction(label) { load { run(it) } } }

    private fun modes(fragment: Fragment, resumeId: String?): List<Pair<String, (List<MediaItem>) -> Unit>> = buildList {
        Mode.entries.forEach { mode -> add(label(fragment, mode) to { items: List<MediaItem> -> run(fragment, items, mode, resumeId) }) }
        if (resumeId != null) {
            add(1, fragment.getString(R.string.playlist_restart) to { items: List<MediaItem> -> restart(fragment, items, resumeId) })
        }
    }

    private fun resumes(fragment: Fragment) = (fragment.context?.applicationContext as? KeyTuneApp)?.playlistResume

    /** Uma lista já pronta. */
    fun now(items: List<MediaItem>): ListLoader = { deliver -> deliver(items) }

    fun run(fragment: Fragment, items: List<MediaItem>, mode: Mode, resumeId: String? = null) {
        val main = fragment.activity as? MainActivity ?: return
        if (items.isEmpty()) {
            main.announce(fragment.getString(R.string.playlist_nothing_to_play))
            return
        }
        when (mode) {
            Mode.PLAY -> {
                val point = resumeId?.let { resumes(fragment)?.get(it) }
                val start = point?.let { PlaylistResume.startIndex(it, items.map(MediaItem::mediaId)) }
                if (point != null && start != null) main.hub.play(items, start, point.positionMs) else main.hub.play(items)
            }
            Mode.SHUFFLE -> main.hub.play(items.shuffled())
            Mode.ENQUEUE -> {
                main.hub.enqueue(items)
                Cues.play(Cue.QUEUE_ADDED)
                main.announce(fragment.getString(R.string.added_count_to_queue, items.size), AnnounceKind.CONFIRMATIONS)
            }
        }
    }

    /** Esquece onde a playlist parou e toca do primeiro item. */
    private fun restart(fragment: Fragment, items: List<MediaItem>, resumeId: String) {
        resumes(fragment)?.remove(resumeId)
        run(fragment, items, Mode.PLAY)
    }
}
