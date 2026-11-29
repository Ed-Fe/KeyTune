package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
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

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.queue_go_to_current)) { focusCurrent() },
                ScreenAction(getString(R.string.queue_save_as_playlist)) { saveAsPlaylist() },
                ScreenAction(getString(R.string.queue_clear)) { clear() },
            ),
        )
        main.hub.addPlayerListener(listener)
        main.hub.addConnectionListener(connectionListener)
        if (main.hub.controller == null) showRows(emptyList(), getString(R.string.loading))
    }

    override fun onDestroyView() {
        main.hub.removePlayerListener(listener)
        main.hub.removeConnectionListener(connectionListener)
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
            val detail = buildList {
                add(getString(R.string.position_of, index + 1, count))
                if (index == current) add(getString(R.string.queue_current))
            }.joinToString(". ")
            Row(
                id = "$index",
                title = title,
                detail = detail,
                clickLabel = getString(R.string.play),
                onClick = {
                    withPlayer {
                        it.seekToDefaultPosition(index)
                        if (it.playbackState == Player.STATE_IDLE) it.prepare()
                        it.play()
                    }
                },
                actions = buildList {
                    if (index > 0) add(RowAction(getString(R.string.move_up)) { move(index, index - 1) })
                    if (index < count - 1) add(RowAction(getString(R.string.move_down)) { move(index, index + 1) })
                    add(RowAction(getString(R.string.queue_remove)) { removeItem(index, title) })
                },
            )
        }
        val focus = pendingFocus
        pendingFocus = null
        showRows(rows, getString(R.string.queue_empty), focus)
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
            announce(getString(R.string.removed_item, title))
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
            val entries = (0 until player.mediaItemCount).mapNotNull { index ->
                val item = player.getMediaItemAt(index)
                val location = item.requestMetadata.mediaUri?.toString() ?: item.mediaId
                location.takeIf { it.isNotEmpty() }?.let {
                    io.github.edfe.keytune.core.M3uEntry(it, MediaItems.label(item.mediaMetadata).ifEmpty { null })
                }
            }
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
                announce(getString(R.string.queue_cleared))
            }
        }
    }
}
