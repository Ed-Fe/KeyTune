package io.github.edfe.keytune.ui

import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues
import kotlinx.coroutines.Job
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LibrarySort
import io.github.edfe.keytune.core.M3u
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.library.LibraryEntry
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.tags.TagEditing

/**
 * A biblioteca: as pastas que o usuário escolheu, navegadas como no explorador do
 * KeyTune para Windows. Pastas primeiro, depois mídias e playlists, na classificação
 * escolhida (Classificar por e Ordem, como no Windows), que vale também na busca.
 */
class LibraryFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_library)

    private val folders = mutableListOf<LibraryEntry>()
    /** Em que linha cada pasta estava, para voltar ao mesmo lugar ao sair de uma subpasta. */
    private val focusStack = mutableListOf<Int>()
    private var children: List<LibraryEntry> = emptyList()
    private var searchQuery: String? = null
    /** Tudo o que a busca achou, na classificação escolhida; a lista mostra os primeiros. */
    private var searchMatches: List<LibraryEntry> = emptyList()
    /** A leitura da pasta ou a busca em andamento; uma nova cancela a anterior. */
    private var loadJob: Job? = null

    private val pickFolder = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree: Uri? ->
        if (tree == null) return@registerForActivityResult
        try {
            app.library.setRoot(tree)
        } catch (exc: SecurityException) {
            announce(getString(R.string.library_folder_denied))
            return@registerForActivityResult
        }
        folders.clear()
        focusStack.clear()
        searchQuery = null
        openRoot()
    }

    private val backCallback = object : OnBackPressedCallback(false) {
        override fun handleOnBackPressed() {
            if (searchQuery != null) clearSearch() else goUp()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requireActivity().onBackPressedDispatcher.addCallback(this, backCallback)
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        enableSearch(getString(R.string.library_search_hint)) { query -> search(query) }
        if (folders.isEmpty()) openRoot() else load(focusIndex = null)
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        updateBack()
    }

    private fun updateBack() {
        backCallback.isEnabled = !isHidden && (folders.size > 1 || searchQuery != null)
    }

    private fun openRoot() {
        val library = app.library
        if (!library.hasAccess()) {
            showNoFolder()
            return
        }
        val root = library.rootEntry()
        if (root == null) {
            showNoFolder()
            return
        }
        folders.clear()
        folders += root
        focusStack.clear()
        load(focusIndex = null)
    }

    private fun showNoFolder() {
        if (!isViewReady) return
        binding.searchRow.visibility = View.GONE
        setHeading(getString(R.string.library_no_folder_heading))
        setActions(listOf(ScreenAction(getString(R.string.library_choose_folder)) { pickFolder.launch(null) }))
        showRows(emptyList(), getString(R.string.library_no_folder_text))
        updateBack()
    }

    private fun load(focusIndex: Int?) {
        val folder = folders.lastOrNull() ?: return showNoFolder()
        binding.searchRow.visibility = View.VISIBLE
        setHeading(folderTitle())
        setActions(folderActions())
        // As linhas da pasta anterior saem já: nada dela fica sob o nome da pasta nova.
        children = emptyList()
        showRows(emptyList(), getString(R.string.loading))
        updateBack()
        loadJob?.cancel()
        // Um provedor lento pode responder fora de ordem; só vale a resposta da pasta que está aberta.
        fun stillWanted() = folders.lastOrNull() === folder && searchQuery == null
        loadJob = background(
            work = { app.library.children(folder) },
            onError = {
                if (stillWanted()) showRows(emptyList(), getString(R.string.library_folder_error))
            },
        ) { entries ->
            if (!stillWanted()) return@background
            children = sorted(entries)
            showFolder(focusIndex)
        }
    }

    private fun folderTitle(): String {
        val names = folders.map { it.name }
        return if (names.size <= 1) names.firstOrNull().orEmpty() else names.joinToString(" / ")
    }

    private fun folderActions(): List<ScreenAction> = listOf(
        ScreenAction(getString(R.string.library_play_folder)) { playFolder(recursive = false) },
        ScreenAction(getString(R.string.library_play_with_subfolders)) { playFolder(recursive = true) },
    ) + sortActions() + listOf(
        ScreenAction(getString(R.string.tags_edit_folder)) { editFolderTags() },
        ScreenAction(getString(R.string.library_change_folder)) { pickFolder.launch(app.library.rootUri) },
        ScreenAction(getString(R.string.refresh)) {
            app.library.invalidate()
            load(focusIndex = null)
        },
    )

    // --- Classificação ---------------------------------------------------------

    private fun sorted(entries: List<LibraryEntry>): List<LibraryEntry> =
        LibrarySort.sorted(entries, app.settings.librarySortBy, app.settings.librarySortDescending) { it.sortKey }

    private fun sortLabel(value: String): String = getString(
        when (value) {
            LibrarySort.MODIFIED -> R.string.library_sort_modified
            LibrarySort.TYPE -> R.string.library_sort_type
            LibrarySort.SIZE -> R.string.library_sort_size
            else -> R.string.library_sort_name
        },
    )

    private fun orderLabel(descending: Boolean): String =
        getString(if (descending) R.string.library_order_descending else R.string.library_order_ascending)

    /** Classificar por e Ordem, como os dois submenus do explorador do Windows; cada um diz o que está valendo. */
    private fun sortActions(): List<ScreenAction> {
        val settings = app.settings
        return listOf(
            ScreenAction(getString(R.string.library_sort_button, sortLabel(settings.librarySortBy))) {
                val options = LibrarySort.OPTIONS
                Dialogs.choose(requireContext(), getString(R.string.library_sort_title), options.map(::sortLabel), options.indexOf(settings.librarySortBy)) { which ->
                    applySort(options[which], settings.librarySortDescending)
                }
            },
            ScreenAction(getString(R.string.library_order_button, orderLabel(settings.librarySortDescending))) {
                val values = listOf(false, true)
                Dialogs.choose(requireContext(), getString(R.string.library_order_title), values.map(::orderLabel), values.indexOf(settings.librarySortDescending)) { which ->
                    applySort(settings.librarySortBy, values[which])
                }
            },
        )
    }

    private fun applySort(sortBy: String, descending: Boolean) {
        val settings = app.settings
        settings.librarySortBy = sortBy
        settings.librarySortDescending = descending
        // Com uma pasta ou uma busca carregando, só guarda a escolha: o resultado chega já classificado.
        if (loadJob?.isActive == true) {
            setActions(if (searchQuery != null) searchActions() else folderActions())
            return
        }
        val locale = resources.configuration.locales[0]
        val direction = orderLabel(descending).lowercase(locale)
        if (searchQuery != null) {
            searchMatches = sorted(searchMatches)
            setActions(searchActions())
            showSearchResults(focusIndex = null)
            announce(getString(R.string.library_search_sorted, sortLabel(settings.librarySortBy), direction), AnnounceKind.CONFIRMATIONS)
            return
        }
        if (folders.isEmpty()) return
        children = sorted(children)
        setActions(folderActions())
        showFolder(focusIndex = null)
        announce(getString(R.string.library_sorted, sortLabel(settings.librarySortBy), direction), AnnounceKind.CONFIRMATIONS)
    }

    private fun showFolder(focusIndex: Int?) {
        val rows = mutableListOf<Row>()
        if (folders.size > 1) {
            rows += Row(
                id = "up",
                title = getString(R.string.library_up),
                detail = folders[folders.size - 2].name,
                clickLabel = getString(R.string.library_up_action),
                onClick = { goUp() },
            )
        }
        val offset = rows.size
        children.forEachIndexed { index, entry -> rows += rowFor(entry, offset + index) }
        val empty = getString(R.string.library_folder_empty)
        showRows(rows, empty, focusIndex)
    }

    private fun rowFor(entry: LibraryEntry, rowIndex: Int): Row = when {
        entry.isFolder -> Row(
            id = entry.documentId,
            title = entry.name,
            detail = getString(R.string.library_kind_folder),
            clickLabel = getString(R.string.open),
            onClick = { enter(entry, rowIndex) },
            actions = listOf(
                RowAction(getString(R.string.library_play_folder)) { playEntries(entry, recursive = true, mode = Mode.PLAY) },
                RowAction(getString(R.string.add_to_queue)) { playEntries(entry, recursive = true, mode = Mode.ENQUEUE) },
                RowAction(getString(R.string.play_next)) { playEntries(entry, recursive = true, mode = Mode.NEXT) },
            ),
        )
        entry.isPlaylist -> Row(
            id = entry.documentId,
            title = MediaTypes.baseName(entry.name),
            detail = getString(R.string.library_kind_playlist),
            clickLabel = getString(R.string.play),
            onClick = { openPlaylistFile(entry, import = false) },
            actions = listOf(
                RowAction(getString(R.string.library_import_playlist)) { openPlaylistFile(entry, import = true) },
            ),
        )
        else -> Row(
            id = entry.documentId,
            title = MediaTypes.baseName(entry.name),
            detail = MediaTypes.extensionOf(entry.name).uppercase(),
            // Toca a pasta dali em diante, como uma playlist: o mesmo nome do toque em toda lista.
            clickLabel = getString(R.string.play_from_here),
            onClick = { playFrom(entry) },
            actions = TrackActions.base(this, item(entry), play = { playFrom(entry) }),
        )
    }

    private fun item(entry: LibraryEntry): MediaItem = MediaItems.local(entry.uri, entry.name)

    /** O editor de tags com as faixas desta pasta (sem as subpastas), na ordem da lista. */
    private fun editFolderTags() {
        val targets = children.filter { it.isPlayable }.map { TagEditing.Target(it.uri, it.name) }
        TagEditorFragment.open(main, targets)
    }


    private fun enter(folder: LibraryEntry, rowIndex: Int) {
        focusStack += rowIndex
        folders += folder
        load(focusIndex = 0)
    }

    private fun goUp() {
        if (folders.size <= 1) return
        folders.removeAt(folders.lastIndex)
        val focus = focusStack.removeLastOrNull() ?: 0
        load(focusIndex = focus)
    }

    /** Toca as mídias da pasta aberta, começando pela escolhida; o resto da pasta vira a fila. */
    private fun playFrom(entry: LibraryEntry) {
        val media = children.filter { it.isPlayable }
        val start = media.indexOfFirst { it.documentId == entry.documentId }.coerceAtLeast(0)
        main.hub.play(media.map(::item), start)
    }

    private fun playFolder(recursive: Boolean) {
        val folder = folders.lastOrNull() ?: return
        playEntries(folder, recursive, Mode.PLAY)
    }

    private enum class Mode { PLAY, ENQUEUE, NEXT }

    private fun playEntries(folder: LibraryEntry, recursive: Boolean, mode: Mode) {
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        val sortBy = app.settings.librarySortBy
        val descending = app.settings.librarySortDescending
        background(
            work = {
                // Uma pasta só toca na ordem em que a lista a mostra; com as subpastas, na ordem das pastas.
                if (recursive) app.library.mediaRecursively(folder)
                else LibrarySort.sorted(app.library.children(folder).filter { it.isPlayable }, sortBy, descending) { it.sortKey }
            },
            onError = { announce(getString(R.string.library_folder_error)) },
        ) { media ->
            if (media.isEmpty()) {
                announce(getString(R.string.library_no_media))
                return@background
            }
            val items = media.map(::item)
            when (mode) {
                Mode.PLAY -> {
                    main.hub.play(items)
                    announce(getString(R.string.playing_count, items.size))
                }
                Mode.ENQUEUE -> {
                    main.hub.enqueue(items)
                    Cues.play(Cue.QUEUE_ADDED)
                    announce(getString(R.string.added_count_to_queue, items.size), AnnounceKind.CONFIRMATIONS)
                }
                Mode.NEXT -> {
                    main.hub.playNext(items)
                    Cues.play(Cue.QUEUE_ADDED)
                    announce(getString(R.string.added_count_next, items.size), AnnounceKind.CONFIRMATIONS)
                }
            }
        }
    }

    /**
     * Abre uma playlist M3U da biblioteca. Os caminhos que ela traz (até os do Windows,
     * como `D:\Música\faixa.mp3`) são procurados entre os arquivos da pasta escolhida.
     */
    private fun openPlaylistFile(file: LibraryEntry, import: Boolean) {
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        val directory = file.relativePath.substringBeforeLast('/', "")
        background(
            work = {
                val document = M3u.parse(M3u.decode(app.library.readBytes(file.uri)))
                val index = app.library.index()
                var missing = 0
                val entries = document.entries.mapNotNull { entry ->
                    when {
                        MediaTypes.isRemote(entry.location) -> entry
                        else -> {
                            val found = index.paths.resolve(directory, entry.location)
                            if (found == null) {
                                missing++
                                null
                            } else {
                                M3uEntry(found.uri.toString(), entry.title ?: MediaTypes.baseName(found.name))
                            }
                        }
                    }
                }
                Triple(document, entries, missing)
            },
            onError = { announce(getString(R.string.playlist_file_error)) },
        ) { (document, entries, missing) ->
            val name = document.name ?: MediaTypes.baseName(file.name)
            if (import) {
                val created = app.playlists.create(name, entries, document.keytuneDirectives)
                announce(
                    if (created == null) getString(R.string.playlist_save_error)
                    else missingNote(getString(R.string.playlist_imported, name, entries.size), missing),
                )
                return@background
            }
            if (entries.isEmpty()) {
                announce(missingNote(getString(R.string.playlist_nothing_to_play), missing))
                return@background
            }
            main.hub.play(entries.map { MediaItems.fromLocation(it.location, it.title) })
            announce(missingNote(getString(R.string.playing_count, entries.size), missing))
        }
    }

    private fun missingNote(text: String, missing: Int): String =
        if (missing == 0) text else text + " " + getString(R.string.playlist_missing, missing)

    private fun search(query: String) {
        val text = query.trim()
        if (text.isEmpty()) {
            clearSearch()
            return
        }
        searchQuery = text
        searchMatches = emptyList()
        loadJob?.cancel()
        setHeading(getString(R.string.search_results_for, text))
        setActions(searchActions())
        showRows(emptyList(), getString(R.string.loading))
        updateBack()
        loadJob = background(
            work = {
                val needle = text.lowercase()
                app.library.index().files.filter { it.name.lowercase().contains(needle) }
            },
            onError = {
                if (searchQuery == text) showRows(emptyList(), getString(R.string.library_folder_error))
            },
        ) { matches ->
            if (searchQuery != text) return@background
            // Classifica na chegada, com o que estiver escolhido agora (a pessoa pode ter mudado no meio).
            searchMatches = sorted(matches)
            showSearchResults(focusIndex = 0)
            announce(getString(R.string.search_count, matches.size.coerceAtMost(MAX_RESULTS)))
        }
    }

    private fun searchActions(): List<ScreenAction> =
        listOf(ScreenAction(getString(R.string.clear_search)) { clearSearch() }) + sortActions()

    /** Os resultados da busca, na classificação escolhida, até [MAX_RESULTS]. */
    private fun showSearchResults(focusIndex: Int?) {
        val found = searchMatches.take(MAX_RESULTS)
        val rows = found.map { entry ->
            val base = rowFor(entry, 0)
            val folderPath = entry.relativePath.substringBeforeLast('/', "")
            val detail = listOf(base.detail, folderPath).filter { it.isNotEmpty() }.joinToString(", ")
            if (entry.isPlayable) {
                base.copy(
                    detail = detail,
                    onClick = {
                        val media = found.filter { it.isPlayable }
                        main.hub.play(media.map(::item), media.indexOf(entry).coerceAtLeast(0))
                    },
                )
            } else {
                base.copy(detail = detail)
            }
        }
        showRows(rows, getString(R.string.search_nothing_found), focusIndex)
    }

    private fun clearSearch() {
        searchQuery = null
        searchMatches = emptyList()
        clearSearchText()
        if (folders.isEmpty()) openRoot() else load(focusIndex = null)
    }

    private companion object {
        const val MAX_RESULTS = 500
    }
}
