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

    /** Uma linha para receber o foco: a [index] do grupo das playlists ou do das inteligentes. */
    private data class Focus(val smart: Boolean, val index: Int)

    /** Onde pôr o foco ao voltar para a aba, depois de apagar uma lista na tela dela. */
    private var pendingFocus: Focus? = null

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
        // Uma lista apagada na própria tela: ao voltar para cá, o foco vai para a vizinha dela.
        parentFragmentManager.setFragmentResultListener(PlaylistDeletion.RESULT_DELETED, viewLifecycleOwner) { _, result ->
            pendingFocus = Focus(result.getBoolean(PlaylistDeletion.RESULT_SMART), result.getInt(PlaylistDeletion.RESULT_INDEX))
        }
        refresh()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) {
            val focus = pendingFocus
            pendingFocus = null
            refresh(focus)
        }
    }

    /** Com [focus], o foco vai para aquela linha do grupo (ou a última dele, ou o aviso de grupo vazio). */
    private fun refresh(focus: Focus? = null) {
        val playlists = app.playlists.all().map(::playlistRow)
        val yours = listOf(Row(id = "playlists_heading", title = getString(R.string.playlists_heading), heading = true)) +
            playlists.ifEmpty { listOf(Row(id = "playlists_empty", title = getString(R.string.playlists_empty))) }
        val rules = app.smartPlaylists.all().map(::ruleRow)
        val smart = listOf(Row(id = "smart_playlists_heading", title = getString(R.string.smart_playlists_title), heading = true)) +
            rules.ifEmpty { listOf(Row(id = "smart_playlists_empty", title = getString(R.string.smart_playlists_empty))) }
        val library = SmartListFragment.rows(this) { main.push(it) }
        // A primeira linha de cada grupo é o cabeçalho; as do grupo vêm depois dele.
        val focusIndex = focus?.let {
            val group = if (it.smart) smart else yours
            val start = if (it.smart) yours.size else 0
            start + 1 + it.index.coerceIn(0, group.size - 2)
        }
        showRows(yours + smart + library, getString(R.string.playlists_empty), focusIndex)
    }

    private fun playlistRow(playlist: Playlist): Row = Row(
        id = playlist.id,
        title = playlist.name,
        detail = getString(R.string.items_count, playlist.entries.size),
        clickLabel = getString(R.string.open),
        onClick = { main.push(PlaylistDetailFragment.create(playlist.id)) },
        actions = ListPlay.rowActions(this, { deliver -> deliver(items(playlist)) }, resumeId = playlist.id) + listOf(
            RowAction(getString(R.string.autodj_session_play)) { AutoDjSessionStart.start(this, playlist.entries.size, playlist.id) },
            RowAction(getString(R.string.rename)) { rename(playlist) },
            RowAction(getString(R.string.playlist_export)) { export.exportOne(playlist) },
            RowAction(getString(R.string.delete)) {
                PlaylistDeletion.confirm(this, playlist) { index -> refresh(Focus(smart = false, index = index)) }
            },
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
            RowAction(getString(R.string.delete)) {
                PlaylistDeletion.confirmSmart(this, rule) { index -> refresh(Focus(smart = true, index = index)) }
            },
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
}
