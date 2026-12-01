package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.MediaItems

/** As playlists do usuário, guardadas em M3U8 como no KeyTune para Windows. */
class PlaylistsFragment : ListScreen() {
    private val export = PlaylistExportFlow(this)

    override val screenTitle: String get() = getString(R.string.tab_playlists)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(getString(R.string.tab_playlists))
        setActions(
            listOf(
                ScreenAction(getString(R.string.playlist_new)) { createPlaylist() },
                ScreenAction(getString(R.string.playlists_export_all)) { export.exportAll() },
            ),
        )
        refresh()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    private fun refresh(focusIndex: Int? = null) {
        val rows = app.playlists.all().map { playlist ->
            Row(
                id = playlist.id,
                title = playlist.name,
                detail = getString(R.string.items_count, playlist.entries.size),
                clickLabel = getString(R.string.open),
                onClick = { main.push(PlaylistDetailFragment.create(playlist.id)) },
                actions = listOf(
                    RowAction(getString(R.string.play)) { play(playlist, shuffled = false) },
                    RowAction(getString(R.string.play_shuffled)) { play(playlist, shuffled = true) },
                    RowAction(getString(R.string.autodj_session_play)) { AutoDjSessionStart.start(this, playlist.entries.size, playlist.id) },
                    RowAction(getString(R.string.rename)) { rename(playlist) },
                    RowAction(getString(R.string.playlist_export)) { export.exportOne(playlist) },
                    RowAction(getString(R.string.delete)) { delete(playlist) },
                ),
            )
        }
        // No alto, as listas da biblioteca inteligente (Continuar ouvindo, Favoritas, Histórico).
        val smart = SmartListFragment.rows(this) { main.push(it) }
        val yours = Row(id = "playlists_heading", title = getString(R.string.playlists_heading), heading = true)
        val empty = Row(id = "playlists_empty", title = getString(R.string.playlists_empty))
        showRows(smart + yours + rows.ifEmpty { listOf(empty) }, getString(R.string.playlists_empty), focusIndex?.let { it + smart.size + 1 })
    }

    private fun play(playlist: Playlist, shuffled: Boolean) {
        val items = playlist.entries.map { MediaItems.inPlaylist(MediaItems.fromLocation(it.location, it.title), playlist.id) }
        if (items.isEmpty()) {
            announce(getString(R.string.playlist_nothing_to_play))
            return
        }
        main.hub.play(if (shuffled) items.shuffled() else items)
    }

    private fun createPlaylist() {
        Dialogs.askText(requireContext(), getString(R.string.playlist_new), getString(R.string.playlist_name)) { name ->
            val created = app.playlists.create(name)
            if (created == null) {
                announce(getString(R.string.playlist_save_error))
            } else {
                announce(getString(R.string.playlist_created, name))
                refresh()
            }
        }
    }

    private fun rename(playlist: Playlist) {
        Dialogs.askText(requireContext(), getString(R.string.rename), getString(R.string.playlist_name), playlist.name) { name ->
            if (app.playlists.save(playlist.copy(name = name))) refresh() else announce(getString(R.string.playlist_save_error))
        }
    }

    private fun delete(playlist: Playlist) {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.playlist_delete_title),
            getString(R.string.playlist_delete_message, playlist.name),
            getString(R.string.delete),
        ) {
            if (app.playlists.delete(playlist.id)) {
                announce(getString(R.string.playlist_deleted, playlist.name))
                refresh(focusIndex = 0)
            }
        }
    }
}
