package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.MediaItems

/**
 * As playlists do usuário, guardadas em M3U8 como no KeyTune para Windows, em três grupos
 * com cabeçalho: Minhas playlists, Playlists inteligentes (as regras salvas, como
 * Biblioteca > Playlists inteligentes no Windows) e Biblioteca inteligente (Continuar
 * ouvindo, Favoritas, Histórico e as outras). Toda linha abre a lista com o toque, e as
 * ações vêm na mesma ordem nos três grupos: Tocar, Tocar em ordem aleatória, Adicionar à
 * fila, as ações próprias e Apagar por último.
 */
class PlaylistsFragment : ListScreen() {
    private val export = PlaylistExportFlow(this)

    override val screenTitle: String get() = getString(R.string.tab_playlists)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(getString(R.string.tab_playlists))
        setActions(
            listOf(
                ScreenAction(getString(R.string.playlist_new)) { createPlaylist() },
                ScreenAction(getString(R.string.smart_playlist_new)) { main.push(SmartPlaylistEditorFragment.create(null)) },
                ScreenAction(getString(R.string.playlists_export_all)) { export.exportAll() },
            ),
        )
        refresh()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    /** [focusIndex] conta só as playlists do usuário (o primeiro grupo). */
    private fun refresh(focusIndex: Int? = null) {
        val playlists = app.playlists.all().map(::playlistRow)
        val yours = listOf(Row(id = "playlists_heading", title = getString(R.string.playlists_heading), heading = true)) +
            playlists.ifEmpty { listOf(Row(id = "playlists_empty", title = getString(R.string.playlists_empty))) }
        val rules = app.smartPlaylists.all().map(::ruleRow)
        val smart = listOf(Row(id = "smart_playlists_heading", title = getString(R.string.smart_playlists_title), heading = true)) +
            rules.ifEmpty { listOf(Row(id = "smart_playlists_empty", title = getString(R.string.smart_playlists_empty))) }
        val library = SmartListFragment.rows(this) { main.push(it) }
        showRows(yours + smart + library, getString(R.string.playlists_empty), focusIndex?.let { it + 1 })
    }

    private fun playlistRow(playlist: Playlist): Row = Row(
        id = playlist.id,
        title = playlist.name,
        detail = getString(R.string.items_count, playlist.entries.size),
        clickLabel = getString(R.string.open),
        onClick = { main.push(PlaylistDetailFragment.create(playlist.id)) },
        actions = ListPlay.rowActions(this) { deliver -> deliver(items(playlist)) } + listOf(
            RowAction(getString(R.string.autodj_session_play)) { AutoDjSessionStart.start(this, playlist.entries.size, playlist.id) },
            RowAction(getString(R.string.rename)) { rename(playlist) },
            RowAction(getString(R.string.playlist_export)) { export.exportOne(playlist) },
            RowAction(getString(R.string.delete)) { delete(playlist) },
        ),
    )

    private fun ruleRow(rule: SmartPlaylists.Rule): Row = Row(
        id = "rule_${rule.name}",
        title = rule.name,
        detail = SmartPlaylistText.describe(requireContext(), rule),
        clickLabel = getString(R.string.open),
        onClick = { main.push(SmartPlaylistFragment.create(rule.name)) },
        actions = ListPlay.rowActions(this, SmartPlaylistFragment.loader(this, rule)) + listOf(
            RowAction(getString(R.string.smart_playlist_edit)) { main.push(SmartPlaylistEditorFragment.create(rule.name)) },
            RowAction(getString(R.string.delete)) { SmartPlaylistFragment.confirmDelete(this, rule) { refresh() } },
        ),
    )

    /** As mídias da playlist, marcadas como dela: o AutoDJ, o equalizador e os modos dela valem enquanto tocam. */
    private fun items(playlist: Playlist): List<MediaItem> =
        playlist.entries.map { MediaItems.inPlaylist(MediaItems.fromLocation(it.location, it.title), playlist.id) }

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
                app.settings.forgetPlaylist(playlist.id)
                announce(getString(R.string.playlist_deleted, playlist.name))
                refresh(focusIndex = 0)
            }
        }
    }
}
