package io.github.edfe.keytune.ui

import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.SmartPlaylists
import io.github.edfe.keytune.library.LibraryRepository
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job

/**
 * Uma playlist inteligente aberta: a lista que a regra monta agora, com os arquivos da
 * biblioteca e o que o KeyTune sabe deles (favoritos, avaliações e histórico). Tocar numa
 * linha toca a lista dali em diante, como abrir a playlist no Windows.
 */
class SmartPlaylistFragment : ListScreen() {
    private val ruleName: String get() = arguments?.getString(ARG_NAME).orEmpty()

    override val screenTitle: String get() = ruleName

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        parentFragmentManager.setFragmentResultListener(SmartPlaylistEditorFragment.RESULT_RENAMED, viewLifecycleOwner) { _, result ->
            if (result.getString(SmartPlaylistEditorFragment.RESULT_OLD).equals(ruleName, ignoreCase = true)) {
                requireArguments().putString(ARG_NAME, result.getString(SmartPlaylistEditorFragment.RESULT_NEW).orEmpty())
                main.refreshTitleNow()
            }
        }
        refresh()
        // O que toca e os marcadores mudam as linhas no lugar; a regra só é montada de novo ao voltar à tela.
        watchRowState { shown?.let { (rule, found) -> show(rule, found) } }
    }

    override fun onDestroyView() {
        loaded = false
        shown = null
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    /** Já mostrou a lista uma vez: ao voltar à tela, as linhas e o cabeçalho ficam enquanto ela é refeita. */
    private var loaded = false
    /** A montagem em andamento; uma nova cancela a anterior. */
    private var buildJob: Job? = null
    /** A regra e as mídias à vista, para refazer as linhas quando a mídia que toca muda. */
    private var shown: Pair<SmartPlaylists.Rule, List<Found>>? = null

    private fun refresh() {
        if (!isViewReady) return
        val rule = app.smartPlaylists.find(ruleName)
        if (rule == null) {
            buildJob?.cancel()
            loaded = false
            shown = null
            setHeading(ruleName)
            setActions(emptyList())
            showRows(emptyList(), getString(R.string.smart_playlist_missing))
            return
        }
        if (!loaded) {
            setHeading(ruleName)
            setActions(ruleActions(rule, emptyList()))
            showRows(emptyList(), getString(R.string.loading))
        }
        val library = app.library
        val records = app.libraryMarks.marks.allRecords
        buildJob?.cancel()
        buildJob = background(
            work = { build(library, rule, records) },
            onError = {
                loaded = false
                shown = null
                setHeading(ruleName)
                setActions(ruleActions(rule, emptyList()))
                showRows(emptyList(), getString(R.string.smart_playlist_failed))
            },
        ) { found -> show(rule, found) }
    }

    /** Tocar, aleatório e fila (como em toda lista, quando há o que tocar), depois editar, Localizar e apagar a regra. */
    private fun ruleActions(rule: SmartPlaylists.Rule, items: List<MediaItem>): List<ScreenAction> =
        (if (items.isEmpty()) emptyList() else ListPlay.screenActions(this, ListPlay.now(items))) + listOf(
            ScreenAction(getString(R.string.smart_playlist_edit)) { main.push(SmartPlaylistEditorFragment.create(rule.name)) },
            findAction(),
            ScreenAction(getString(R.string.delete)) {
                PlaylistDeletion.confirmSmart(this, rule) { index -> PlaylistDeletion.closeDeleted(this, smart = true, index = index) }
            },
        )

    private fun show(rule: SmartPlaylists.Rule, found: List<Found>) {
        if (!isViewReady) return
        loaded = true
        shown = rule to found
        val items = found.map { it.item }
        val playing = currentMediaId
        setHeading(getString(R.string.playlist_heading, rule.name, found.size))
        setActions(ruleActions(rule, items))
        val rows = found.mapIndexed { index, entry ->
            Row(
                id = "smart_item_$index",
                title = entry.candidate.label,
                detail = mediaDetail(items[index].mediaId, playing = items[index].mediaId == playing, base = playCount(entry.candidate)),
                clickLabel = getString(R.string.play_from_here),
                onClick = { main.hub.play(items, index) },
                actions = TrackActions.base(this, items[index], play = { main.hub.play(items, index) }),
            )
        }
        showRows(rows, getString(R.string.smart_playlist_no_match))
    }

    /** Quantas vezes tocou; o favorito e as estrelas vêm de [mediaDetail], sempre os de agora. */
    private fun playCount(candidate: SmartPlaylists.Candidate): String = when {
        candidate.playCount == 1 -> getString(R.string.retro_play_one)
        candidate.playCount > 1 -> getString(R.string.retro_play_many, candidate.playCount)
        else -> ""
    }

    companion object {
        private const val ARG_NAME = "name"

        fun create(name: String) = SmartPlaylistFragment().apply { arguments = bundleOf(ARG_NAME to name) }

        private data class Found(val candidate: SmartPlaylists.Candidate, val item: MediaItem)

        /** As mídias da regra agora, montadas fora da thread principal, para tocar a lista sem abri-la. */
        fun loader(screen: ListScreen, rule: SmartPlaylists.Rule): ListLoader = { deliver ->
            val app = screen.requireContext().applicationContext as KeyTuneApp
            val library = app.library
            val records = app.libraryMarks.marks.allRecords
            screen.background(
                work = { build(library, rule, records).map { it.item } },
                onError = { (screen.activity as? MainActivity)?.announce(screen.getString(R.string.smart_playlist_failed)) },
            ) { items -> deliver(items) }
        }

        private fun build(
            library: LibraryRepository,
            rule: SmartPlaylists.Rule,
            records: List<LibraryMarks.MediaRecord>,
        ): List<Found> {
            val byLocation = records.associateBy { it.location }
            val files = if (library.hasAccess()) runCatching { library.index().files.filter { it.isPlayable } }.getOrDefault(emptyList()) else emptyList()
            val local = files.associateBy { it.uri.toString() }
            val candidates = files.map { file ->
                val record = byLocation[file.uri.toString()]
                SmartPlaylists.Candidate(
                    location = file.uri.toString(),
                    label = record?.label?.takeIf { it.isNotBlank() } ?: MediaTypes.baseName(file.name),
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
    }
}
