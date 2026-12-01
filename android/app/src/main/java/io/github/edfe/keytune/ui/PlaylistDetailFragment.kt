package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.Cues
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
        setActions(
            listOf(
                ScreenAction(getString(R.string.play)) { playFrom(0, shuffled = false) },
                ScreenAction(getString(R.string.play_shuffled)) { playFrom(0, shuffled = true) },
                ScreenAction(getString(R.string.autodj_session_play)) { AutoDjSessionStart.start(this, playlist?.entries?.size ?: 0, playlistId) },
                ScreenAction(getString(R.string.add_to_queue)) { enqueueAll() },
                ScreenAction(getString(R.string.rename)) { rename() },
                ScreenAction(getString(R.string.playlist_export)) { playlist?.let(export::exportOne) },
                ScreenAction(getString(R.string.tags_edit_playlist)) { editTags() },
                ScreenAction(getString(R.string.autodj_playlist_action)) { main.push(PlaylistAutoDjFragment.create(playlistId)) },
            ),
        )
        refresh()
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
        val count = current.entries.size
        val rows = current.entries.mapIndexed { index, entry ->
            Row(
                id = "$index",
                title = label(entry),
                detail = getString(R.string.position_of, index + 1, count),
                clickLabel = getString(R.string.play_from_here),
                onClick = { playFrom(index, shuffled = false) },
                actions = buildList {
                    addAll(TrackActions.base(this@PlaylistDetailFragment, item(entry), play = { playFrom(index, shuffled = false) }))
                    if (index > 0) add(RowAction(getString(R.string.move_up)) { move(index, index - 1) })
                    if (index < count - 1) add(RowAction(getString(R.string.move_down)) { move(index, index + 1) })
                    add(RowAction(getString(R.string.remove_from_playlist)) { removeEntry(index) })
                },
            )
        }
        showRows(rows, getString(R.string.playlist_empty), focusIndex)
    }

    private fun label(entry: M3uEntry): String = MediaItems.label(item(entry).mediaMetadata)

    private fun item(entry: M3uEntry) = MediaItems.fromLocation(entry.location, entry.title)

    private fun playFrom(index: Int, shuffled: Boolean) {
        val entries = playlist?.entries.orEmpty()
        if (entries.isEmpty()) {
            announce(getString(R.string.playlist_nothing_to_play))
            return
        }
        val items = entries.map { MediaItems.inPlaylist(item(it), playlistId) }
        if (shuffled) main.hub.play(items.shuffled()) else main.hub.play(items, index)
    }

    /** O editor de tags com os arquivos da playlist, na ordem dela (os links ficam de fora). */
    private fun editTags() {
        val targets = playlist?.entries.orEmpty().mapNotNull { TagEditorFragment.targetOf(item(it)) }.distinctBy { it.uri }
        TagEditorFragment.open(main, targets)
    }

    private fun enqueueAll() {
        val items = playlist?.entries.orEmpty().map(::item)
        if (items.isEmpty()) return
        main.hub.enqueue(items)
        Cues.play(Cue.QUEUE_ADDED)
        announce(getString(R.string.added_count_to_queue, items.size), AnnounceKind.CONFIRMATIONS)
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

    companion object {
        private const val ARG_ID = "playlist_id"

        fun create(id: String) = PlaylistDetailFragment().apply { arguments = bundleOf(ARG_ID to id) }
    }
}
