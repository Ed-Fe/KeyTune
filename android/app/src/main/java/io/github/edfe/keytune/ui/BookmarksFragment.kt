package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.view.View
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Bookmark
import io.github.edfe.keytune.core.Bookmarks
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.MediaItems

/** Os marcadores da mídia que está tocando, como na janela de marcadores do Windows. */
class BookmarksFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.bookmarks_title)

    private var mediaKey: String? = null
    private var pendingFocus: Int? = null

    private val playerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_TIMELINE_CHANGED)) refresh(player)
        }
    }
    private val connectionListener: (MediaController) -> Unit = { refresh(it) }
    private val storeListener: () -> Unit = { main.hub.controller?.let(::refresh) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(listOf(ScreenAction(getString(R.string.bookmark_new_here)) { addHere() }))
        main.hub.addPlayerListener(playerListener)
        main.hub.addConnectionListener(connectionListener)
        app.bookmarks.addListener(storeListener)
    }

    override fun onDestroyView() {
        main.hub.removePlayerListener(playerListener)
        main.hub.removeConnectionListener(connectionListener)
        app.bookmarks.removeListener(storeListener)
        super.onDestroyView()
    }

    private fun refresh(player: Player) {
        if (!isViewReady) return
        val key = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }
        mediaKey = key
        setHeading(MediaItems.label(player.mediaMetadata).ifEmpty { getString(R.string.nothing_playing) })
        val bookmarks = app.bookmarks.bookmarksFor(key)
        val rows = bookmarks.map { bookmark ->
            Row(
                id = bookmark.id,
                title = describe(requireContext(), bookmarks, bookmark),
                clickLabel = getString(R.string.bookmark_go),
                onClick = {
                    withPlayer { it.seekTo(bookmark.positionMs) }
                    announce(PositionText.format(bookmark.positionMs))
                },
                actions = listOf(
                    RowAction(getString(R.string.rename)) { rename(bookmark) },
                    RowAction(getString(R.string.delete)) { delete(bookmarks, bookmark) },
                ),
            )
        }
        val focus = pendingFocus
        pendingFocus = null
        showRows(rows, getString(if (key == null) R.string.nothing_playing else R.string.bookmarks_none), focus)
    }

    private fun addHere() {
        withPlayer { player ->
            val key = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }
            if (key == null || player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)) {
                announce(getString(R.string.bookmark_live))
                return@withPlayer
            }
            val (bookmark, created) = app.bookmarks.add(key, player.currentPosition, label = MediaItems.label(player.mediaMetadata))
            pendingFocus = Bookmarks.sorted(app.bookmarks.bookmarksFor(key)).indexOfFirst { it.id == bookmark.id }.takeIf { it >= 0 }
            refresh(player)
            val position = PositionText.format(bookmark.positionMs)
            announce(getString(if (created) R.string.bookmark_created else R.string.bookmark_exists, position))
        }
    }

    private fun rename(bookmark: Bookmark) {
        val key = mediaKey ?: return
        Dialogs.askText(requireContext(), getString(R.string.rename), getString(R.string.bookmark_name), bookmark.name, allowEmpty = true) { name ->
            app.bookmarks.rename(key, bookmark.id, name)
        }
    }

    private fun delete(bookmarks: List<Bookmark>, bookmark: Bookmark) {
        val key = mediaKey ?: return
        pendingFocus = bookmarks.indexOf(bookmark).coerceAtMost(bookmarks.size - 2).coerceAtLeast(0)
        if (app.bookmarks.remove(key, bookmark.id)) announce(getString(R.string.bookmark_deleted))
    }

    companion object {
        /** "Marcador 2, 1:30, Refrão": número, posição e nome, como o Windows anuncia. */
        fun describe(context: Context, bookmarks: Collection<Bookmark>, bookmark: Bookmark): String {
            val number = Bookmarks.number(bookmarks, bookmark)
            val position = PositionText.format(bookmark.positionMs)
            return if (bookmark.name.isEmpty()) context.getString(R.string.bookmark_label, number, position)
            else context.getString(R.string.bookmark_label_named, number, position, bookmark.name)
        }
    }
}
