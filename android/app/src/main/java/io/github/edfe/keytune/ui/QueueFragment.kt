package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems

/** A fila de reprodução: tocar um item, mudar de lugar, tirar e limpar. */
class QueueFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.queue_title)

    private var pendingFocus: Int? = null

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_MEDIA_METADATA_CHANGED)) {
                refresh(player)
            }
        }
    }
    private val connectionListener: (MediaController) -> Unit = { refresh(it) }
    /** Um favorito ou uma avaliação mudou: as linhas mostram os marcadores. */
    private val marksListener: () -> Unit = { main.hub.controller?.let { refresh(it) } }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.queue_go_to_current)) { focusCurrent() },
                ScreenAction(getString(R.string.queue_save_as_playlist)) { saveAsPlaylist() },
                findAction(),
                ScreenAction(getString(R.string.queue_clear)) { clear() },
            ),
        )
        main.hub.addPlayerListener(listener)
        main.hub.addConnectionListener(connectionListener)
        app.libraryMarks.addListener(marksListener)
        if (main.hub.controller == null) showRows(emptyList(), getString(R.string.loading))
    }

    override fun onDestroyView() {
        main.hub.removePlayerListener(listener)
        main.hub.removeConnectionListener(connectionListener)
        app.libraryMarks.removeListener(marksListener)
        super.onDestroyView()
    }

    private fun refresh(player: Player) {
        if (!isViewReady) return
        val count = player.mediaItemCount
        val current = player.currentMediaItemIndex
        setHeading(getString(R.string.items_count, count))
        val rows = (0 until count).map { index ->
            val item = player.getMediaItemAt(index)
            val title = MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }
            // "Tocando" no que toca, os marcadores e a posição: "Tocando. Favorito, 5 estrelas. 3 de 10".
            val detail = mediaDetail(item.mediaId, playing = index == current, base = getString(R.string.position_of, index + 1, count))
            Row(
                id = "$index",
                title = title,
                detail = detail,
                clickLabel = getString(R.string.play),
                onClick = { playAt(index) },
                actions = buildList {
                    addAll(TrackActions.base(this@QueueFragment, item, play = { playAt(index) }, inQueue = true, duration = if (index == current) player.duration.takeIf { it > 0 } else null))
                    if (index > 0) add(RowAction(getString(R.string.move_up)) { move(index, index - 1) })
                    if (index < count - 1) add(RowAction(getString(R.string.move_down)) { move(index, index + 1) })
                    if (count > 2) add(RowAction(getString(R.string.move_to_position)) { askPosition(index, count) })
                    add(RowAction(getString(R.string.queue_remove)) { removeItem(index, title) })
                },
            )
        }
        val focus = pendingFocus
        pendingFocus = null
        showRows(rows, getString(R.string.queue_empty), focus)
    }

    private fun playAt(index: Int) {
        withPlayer {
            if (index !in 0 until it.mediaItemCount) return@withPlayer
            it.seekToDefaultPosition(index)
            if (it.playbackState == Player.STATE_IDLE) it.prepare()
            it.play()
        }
    }

    /** Mover para uma posição escolhida pelo número, sem passar de uma em uma. */
    private fun askPosition(index: Int, count: Int) {
        Dialogs.askText(
            requireContext(),
            getString(R.string.move_to_position),
            getString(R.string.move_to_position_label, count),
            inputType = android.text.InputType.TYPE_CLASS_NUMBER,
        ) { text ->
            val position = text.trim().toIntOrNull()
            if (position == null || position !in 1..count) announce(getString(R.string.move_to_position_invalid, count))
            else if (position - 1 != index) move(index, position - 1)
        }
    }

    private fun move(from: Int, to: Int) {
        withPlayer { player ->
            if (from !in 0 until player.mediaItemCount || to !in 0 until player.mediaItemCount) return@withPlayer
            pendingFocus = to
            player.moveMediaItem(from, to)
            announce(getString(R.string.moved_to, to + 1, player.mediaItemCount))
        }
    }

    private fun removeItem(index: Int, title: String) {
        withPlayer { player ->
            if (index !in 0 until player.mediaItemCount) return@withPlayer
            pendingFocus = index.coerceAtMost(player.mediaItemCount - 2).coerceAtLeast(0)
            player.removeMediaItem(index)
            Cues.play(Cue.QUEUE_REMOVED)
            announce(getString(R.string.removed_item, title), AnnounceKind.CONFIRMATIONS)
        }
    }

    private fun focusCurrent() {
        withPlayer { player ->
            if (player.mediaItemCount == 0) return@withPlayer
            pendingFocus = player.currentMediaItemIndex
            refresh(player)
        }
    }

    private fun saveAsPlaylist() {
        withPlayer { player ->
            val entries = (0 until player.mediaItemCount).mapNotNull { TrackActions.entryOf(player.getMediaItemAt(it)) }
            if (entries.isEmpty()) {
                announce(getString(R.string.queue_empty))
                return@withPlayer
            }
            PlaylistPicker.add(this, entries)
        }
    }

    private fun clear() {
        Dialogs.confirm(requireContext(), getString(R.string.queue_clear), getString(R.string.queue_clear_message), getString(R.string.queue_clear)) {
            withPlayer { player ->
                player.stop()
                player.clearMediaItems()
                Cues.play(Cue.QUEUE_REMOVED)
                announce(getString(R.string.queue_cleared), AnnounceKind.CONFIRMATIONS)
            }
        }
    }
}
