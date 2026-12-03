package io.github.edfe.keytune.ui

import androidx.core.os.bundleOf
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists
import io.github.edfe.keytune.data.Playlist

/**
 * Apagar uma playlist ou uma playlist inteligente, com a mesma confirmação na aba
 * Playlists e na tela da lista. As mídias ficam onde estão; só a lista é apagada.
 * [after] recebe em que lugar do grupo a lista estava, para o foco ir para a vizinha.
 */
object PlaylistDeletion {
    /** O aviso que a tela de uma lista apagada deixa para a aba Playlists, que põe o foco no grupo dela. */
    const val RESULT_DELETED = "playlist_deleted"
    const val RESULT_SMART = "smart"
    const val RESULT_INDEX = "index"

    fun confirm(fragment: Fragment, playlist: Playlist, after: (index: Int) -> Unit) {
        val context = fragment.requireContext()
        val app = context.applicationContext as KeyTuneApp
        Dialogs.confirm(
            context,
            context.getString(R.string.playlist_delete_title),
            context.getString(R.string.playlist_delete_message, playlist.name),
            context.getString(R.string.delete),
        ) {
            val index = app.playlists.all().indexOfFirst { it.id == playlist.id }.coerceAtLeast(0)
            if (app.playlists.delete(playlist.id)) {
                app.settings.forgetPlaylist(playlist.id)
                app.playlistResume.remove(playlist.id)
                (fragment.activity as? MainActivity)?.announce(context.getString(R.string.playlist_deleted, playlist.name))
                after(index)
            }
        }
    }

    fun confirmSmart(fragment: Fragment, rule: SmartPlaylists.Rule, after: (index: Int) -> Unit) {
        val context = fragment.requireContext()
        val app = context.applicationContext as KeyTuneApp
        Dialogs.confirm(
            context,
            context.getString(R.string.smart_playlist_delete),
            context.getString(R.string.smart_playlist_delete_message, rule.name),
            context.getString(R.string.delete),
        ) {
            val index = app.smartPlaylists.all().indexOfFirst { it.name.equals(rule.name, ignoreCase = true) }.coerceAtLeast(0)
            app.smartPlaylists.delete(rule.name)
            (fragment.activity as? MainActivity)?.announce(context.getString(R.string.smart_playlist_deleted, rule.name))
            after(index)
        }
    }

    /** Fecha a tela da lista apagada e diz à aba Playlists onde pôr o foco. */
    fun closeDeleted(fragment: Fragment, smart: Boolean, index: Int) {
        val manager = fragment.parentFragmentManager
        manager.setFragmentResult(RESULT_DELETED, bundleOf(RESULT_SMART to smart, RESULT_INDEX to index))
        manager.popBackStack()
    }
}
