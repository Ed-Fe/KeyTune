package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.PlaylistResume
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.MediaItems

/** Os itens de uma playlist: tocar, mudar de lugar e tirar. */
class PlaylistDetailFragment : ListScreen() {
    private val playlistId: String get() = requireArguments().getString(ARG_ID).orEmpty()
    private var playlist: Playlist? = null
    private val export = PlaylistExportFlow(this)

    override val screenTitle: String
        get() = playlist?.name ?: app.playlists.get(playlistId)?.name ?: getString(R.string.tab_playlists)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        // Na mesma ordem das linhas da aba Playlists: tocar, aleatório e fila, depois o que é desta playlist,
        // Baixar tudo e Localizar, e Apagar por último.
        setActions(
            ListPlay.screenActions(this, { deliver -> deliver(allItems()) }, resumeId = playlistId) + listOf(
                ScreenAction(getString(R.string.autodj_session_play)) { AutoDjSessionStart.start(this, playlist?.entries?.size ?: 0, playlistId) },
                ScreenAction(getString(R.string.rename)) { rename() },
                ScreenAction(getString(R.string.playlist_export)) { playlist?.let(export::exportOne) },
                ScreenAction(getString(R.string.tags_edit_playlist)) { editTags() },
                ScreenAction(getString(R.string.autodj_playlist_action)) { main.push(PlaylistAutoDjFragment.create(playlistId)) },
                ScreenAction(getString(R.string.equalizer_playlist_action)) { main.push(EqualizerFragment.forPlaylist(playlistId)) },
                ScreenAction(getString(R.string.download_all)) { DownloadActions.requestAll(main, allItems(), playlist?.name.orEmpty()) },
                failedDownloadsAction { playlist?.name.orEmpty() },
                findAction(),
                ScreenAction(getString(R.string.delete)) { delete() },
            ),
        )
        refresh()
        // O que toca e os marcadores mudam as linhas no lugar, sem ler a playlist de novo.
        watchRowState { showEntries(focusIndex = null) }
    }

    private fun refresh(focusIndex: Int? = null) {
        val current = app.playlists.get(playlistId)
        playlist = current
        if (current == null) {
            setHeading("")
            showRows(emptyList(), getString(R.string.playlist_missing_file))
            return
        }
        setHeading(getString(R.string.playlist_heading, current.name, current.entries.size))
        showEntries(focusIndex)
    }

    private fun showEntries(focusIndex: Int?) {
        val current = playlist ?: return
        val count = current.entries.size
        val playing = playingIndex(current.entries)
        val rows = current.entries.mapIndexed { index, entry ->
            Row(
                id = "$index",
                title = label(entry),
                detail = mediaDetail(item(entry).mediaId, playing = index == playing, base = getString(R.string.position_of, index + 1, count)),
                clickLabel = getString(R.string.play_from_here),
                onClick = { playFrom(index) },
                actions = buildList {
                    addAll(TrackActions.base(
                        this@PlaylistDetailFragment, item(entry), play = { playFrom(index) },
                        downloadPosition = DownloadFilename.PlaylistPosition(current.name, index + 1, count),
                    ))
                    if (index > 0) add(RowAction(getString(R.string.move_up)) { move(index, index - 1) })
                    if (index < count - 1) add(RowAction(getString(R.string.move_down)) { move(index, index + 1) })
                    add(RowAction(getString(R.string.remove_from_playlist)) { removeEntry(index) })
                },
            )
        }
        showRows(rows, getString(R.string.playlist_empty), focusIndex)
    }

    /**
     * A linha da mídia que toca. Se ela está duas vezes na playlist e a fila é esta playlist,
     * vale a posição na fila; senão, a primeira vez que ela aparece.
     */
    private fun playingIndex(entries: List<M3uEntry>): Int? {
        val player = main.hub.controller ?: return null
        val now = player.currentMediaItem ?: return null
        val id = now.mediaId.takeIf { it.isNotEmpty() } ?: return null
        val matches = entries.indices.filter { item(entries[it]).mediaId == id }
        if (matches.size <= 1) return matches.firstOrNull()
        val queueIndex = player.currentMediaItemIndex
        return if (MediaItems.playlistId(now) == playlistId && queueIndex in matches) queueIndex else matches.first()
    }

    private fun label(entry: M3uEntry): String = MediaItems.label(item(entry).mediaMetadata)

    private fun item(entry: M3uEntry) = MediaItems.fromLocation(entry.location, entry.title)

    /** As mídias da playlist, marcadas como dela: o AutoDJ, o equalizador e os modos dela valem enquanto tocam. */
    private fun allItems() = playlist?.entries.orEmpty().map { MediaItems.inPlaylist(item(it), playlistId) }

    private fun playFrom(index: Int) {
        val items = allItems()
        if (items.isEmpty()) {
            announce(getString(R.string.playlist_nothing_to_play))
            return
        }
        // Como o Enter do Windows na faixa em que a playlist parou: retoma daquele ponto.
        val point = app.playlistResume.get(playlistId)
        val resumeAt = point?.takeIf { PlaylistResume.startIndex(it, items.map(MediaItem::mediaId)) == index }
        if (resumeAt != null) main.hub.play(items, index, resumeAt.positionMs) else main.hub.play(items, index)
    }

    /** O editor de tags com os arquivos da playlist, na ordem dela (os links ficam de fora). */
    private fun editTags() {
        val targets = playlist?.entries.orEmpty().mapNotNull { TagEditorFragment.targetOf(item(it)) }.distinctBy { it.uri }
        TagEditorFragment.open(main, targets)
    }

    private fun move(from: Int, to: Int) {
        val current = playlist ?: return
        val entries = current.entries.toMutableList()
        if (from !in entries.indices || to !in entries.indices) return
        entries.add(to, entries.removeAt(from))
        if (!app.playlists.save(current.copy(entries = entries))) {
            announce(getString(R.string.playlist_save_error))
            return
        }
        refresh(focusIndex = to)
        announce(getString(R.string.moved_to, to + 1, entries.size))
    }

    private fun removeEntry(index: Int) {
        val current = playlist ?: return
        val entries = current.entries.toMutableList()
        if (index !in entries.indices) return
        val removed = entries.removeAt(index)
        if (!app.playlists.save(current.copy(entries = entries))) {
            announce(getString(R.string.playlist_save_error))
            return
        }
        refresh(focusIndex = index)
        announce(getString(R.string.removed_item, label(removed)))
    }

    private fun rename() {
        val current = playlist ?: return
        Dialogs.askText(requireContext(), getString(R.string.rename), getString(R.string.playlist_name), current.name) { name ->
            if (app.playlists.save(current.copy(name = name))) {
                refresh()
                main.refreshTitleNow()
            } else {
                announce(getString(R.string.playlist_save_error))
            }
        }
    }

    /** Apaga a playlist e volta para a aba Playlists, com o foco na playlist vizinha. */
    private fun delete() {
        val current = playlist ?: return
        PlaylistDeletion.confirm(this, current) { index -> PlaylistDeletion.closeDeleted(this, smart = false, index = index) }
    }

    companion object {
        private const val ARG_ID = "playlist_id"

        fun create(id: String) = PlaylistDetailFragment().apply { arguments = bundleOf(ARG_ID to id) }
    }
}
