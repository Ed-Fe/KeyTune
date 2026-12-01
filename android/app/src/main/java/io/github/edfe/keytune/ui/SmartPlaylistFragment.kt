package io.github.edfe.keytune.ui

import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists
import io.github.edfe.keytune.playback.MediaItems

/**
 * Uma playlist inteligente aberta: a lista que a regra monta agora, com os arquivos da
 * biblioteca e o que o KeyTune sabe deles (favoritos, avaliações e histórico). Tocar numa
 * linha toca a lista dali em diante, como abrir a playlist no Windows.
 */
class SmartPlaylistFragment : ListScreen() {
    private val ruleName: String get() = arguments?.getString(ARG_NAME).orEmpty()

    override val screenTitle: String get() = ruleName

    private data class Found(val candidate: SmartPlaylists.Candidate, val item: MediaItem)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        parentFragmentManager.setFragmentResultListener(SmartPlaylistEditorFragment.RESULT_RENAMED, viewLifecycleOwner) { _, result ->
            if (result.getString(SmartPlaylistEditorFragment.RESULT_OLD).equals(ruleName, ignoreCase = true)) {
                requireArguments().putString(ARG_NAME, result.getString(SmartPlaylistEditorFragment.RESULT_NEW).orEmpty())
                main.refreshTitleNow()
            }
        }
        refresh()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    private fun refresh() {
        if (!isViewReady) return
        val rule = app.smartPlaylists.find(ruleName)
        if (rule == null) {
            setHeading(ruleName)
            setActions(emptyList())
            showRows(emptyList(), getString(R.string.smart_playlist_missing))
            return
        }
        setHeading(getString(R.string.loading))
        setActions(listOf(ScreenAction(getString(R.string.smart_playlist_edit)) { main.push(SmartPlaylistEditorFragment.create(rule.name)) }))
        showRows(emptyList(), getString(R.string.loading))
        val records = app.libraryMarks.marks.allRecords
        val library = app.library
        background(
            work = { build(rule, records, library) },
            onError = { showRows(emptyList(), getString(R.string.smart_playlist_failed)) },
        ) { found -> show(rule, found) }
    }

    private fun build(
        rule: SmartPlaylists.Rule,
        records: List<io.github.edfe.keytune.core.LibraryMarks.MediaRecord>,
        library: io.github.edfe.keytune.library.LibraryRepository,
    ): List<Found> {
        val byLocation = records.associateBy { it.location }
        val files = if (library.hasAccess()) runCatching { library.index().files.filter { it.isPlayable } }.getOrDefault(emptyList()) else emptyList()
        val local = files.associateBy { it.uri.toString() }
        val candidates = files.map { file ->
            val record = byLocation[file.uri.toString()]
            SmartPlaylists.Candidate(
                location = file.uri.toString(),
                label = record?.label?.takeIf { it.isNotBlank() } ?: io.github.edfe.keytune.core.MediaTypes.baseName(file.name),
                folder = file.relativePath.substringBeforeLast('/', ""),
                isRemote = false,
                favorite = record?.favorite == true,
                rating = record?.rating ?: 0,
                playCount = record?.playCount ?: 0,
                lastPlayedAt = record?.lastPlayedAt ?: 0,
            )
        } + records.filter { it.location !in local }.map { record ->
            SmartPlaylists.Candidate(
                location = record.location,
                label = record.label.ifBlank { record.location },
                folder = null,
                isRemote = record.location.startsWith("http://") || record.location.startsWith("https://"),
                favorite = record.favorite,
                rating = record.rating,
                playCount = record.playCount,
                lastPlayedAt = record.lastPlayedAt,
            )
        }
        return SmartPlaylists.query(rule, candidates, System.currentTimeMillis()).map { candidate ->
            val file = local[candidate.location]
            val item = if (file != null) MediaItems.local(Uri.parse(candidate.location), file.name) else MediaItems.fromLocation(candidate.location, candidate.label)
            Found(candidate, item)
        }
    }

    private fun show(rule: SmartPlaylists.Rule, found: List<Found>) {
        if (!isViewReady) return
        val items = found.map { it.item }
        setHeading(getString(R.string.items_count, found.size))
        setActions(
            buildList {
                if (items.isNotEmpty()) {
                    add(ScreenAction(getString(R.string.keytube_play_all)) { main.hub.play(items, 0) })
                    add(ScreenAction(getString(R.string.play_shuffled)) { main.hub.play(items.shuffled()) })
                }
                add(ScreenAction(getString(R.string.smart_playlist_edit)) { main.push(SmartPlaylistEditorFragment.create(rule.name)) })
            },
        )
        val rows = found.mapIndexed { index, entry ->
            Row(
                id = "smart_item_$index",
                title = entry.candidate.label,
                detail = detail(entry.candidate),
                clickLabel = getString(R.string.play),
                onClick = { main.hub.play(items, index) },
                actions = TrackActions.base(this, items[index], play = { main.hub.play(items, index) }),
            )
        }
        showRows(rows, getString(R.string.smart_playlist_no_match))
    }

    private fun detail(candidate: SmartPlaylists.Candidate): String = buildList {
        if (candidate.favorite) add(getString(R.string.info_favorite))
        if (candidate.rating == 1) add(getString(R.string.marks_rating_one))
        if (candidate.rating > 1) add(getString(R.string.marks_rating_many, candidate.rating))
        if (candidate.playCount == 1) add(getString(R.string.retro_play_one))
        if (candidate.playCount > 1) add(getString(R.string.retro_play_many, candidate.playCount))
    }.joinToString(", ")

    companion object {
        private const val ARG_NAME = "name"

        fun create(name: String) = SmartPlaylistFragment().apply { arguments = bundleOf(ARG_NAME to name) }
    }
}
