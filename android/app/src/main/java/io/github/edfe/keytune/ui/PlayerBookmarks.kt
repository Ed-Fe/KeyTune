package io.github.edfe.keytune.ui

import androidx.media3.common.Player
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Bookmarks
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.MediaItems

/** Os marcadores do que está tocando, pelo player e por Mais opções: criar um aqui e ir ao anterior ou ao próximo. */
internal object PlayerBookmarks {
    fun key(player: Player): String? = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }

    fun add(window: MainActivity, player: Player) {
        val key = key(player) ?: return
        if (player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)) {
            window.announce(window.getString(R.string.bookmark_live))
            return
        }
        val app = window.applicationContext as KeyTuneApp
        val (bookmark, created) = app.bookmarks.add(key, player.currentPosition, label = MediaItems.label(player.mediaMetadata))
        val position = PositionText.format(bookmark.positionMs)
        window.announce(window.getString(if (created) R.string.bookmark_created else R.string.bookmark_exists, position))
    }

    fun jump(window: MainActivity, player: Player, forward: Boolean) {
        val app = window.applicationContext as KeyTuneApp
        val bookmarks = app.bookmarks.bookmarksFor(key(player))
        if (bookmarks.isEmpty()) {
            window.announce(window.getString(R.string.bookmarks_none))
            return
        }
        val target = if (forward) Bookmarks.next(bookmarks, player.currentPosition) else Bookmarks.previous(bookmarks, player.currentPosition)
        if (target == null) {
            window.announce(window.getString(if (forward) R.string.bookmark_none_after else R.string.bookmark_none_before))
            return
        }
        player.seekTo(target.positionMs)
        window.announce(BookmarksFragment.describe(window, bookmarks, target))
    }
}
