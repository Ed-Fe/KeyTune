package io.github.edfe.keytune.ui

import androidx.core.os.bundleOf
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.R
import io.github.edfe.keytune.playback.PlaybackCommands

/** "Tocar com AutoDJ" nas playlists: começa a sessão AutoDJ sem mudar a playlist. */
object AutoDjSessionStart {
    /** [count] é quantas faixas a playlist tem: com menos de duas não há o que misturar, como no Windows. */
    fun start(screen: Fragment, count: Int, playlistId: String, startIndex: Int = 0) {
        val main = screen.activity as? MainActivity ?: return
        if (count < 2) {
            main.announce(screen.getString(R.string.autodj_session_too_short))
            return
        }
        screen.sendCommand(
            PlaybackCommands.AUTODJ_SESSION_START,
            bundleOf(PlaybackCommands.ARG_PLAYLIST to playlistId, PlaybackCommands.ARG_INDEX to startIndex),
            onMessage = main::announce,
        )
    }
}
