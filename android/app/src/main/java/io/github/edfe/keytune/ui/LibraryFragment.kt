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
import io.github.edfe.keytune.core.LibrarySearch
import io.github.edfe.keytune.core.LibrarySearch.Scope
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

    /**
     * As pastas abertas, da escolhida até a atual, com a linha de onde se entrou em cada
     * subpasta, para voltar ao mesmo lugar ao sair dela. Null sem pasta escolhida.
     */
    private var trail: FolderTrail<LibraryEntry>? = null
    private var children: List<LibraryEntry> = emptyList()
    private var searchQuery: String? = null
    private var searchScope = Scope.ALL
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
        trail = null
        searchQuery = null
        searchScope = Scope.ALL
        if (isViewReady) clearSearchText()
        openRoot()
    }

    private val backCallback = object : OnBackPressedCallback(false) {
        override fun handleOnBackPressed() {
            if (searchQuery != null) {
                clearSearch()
            } else {
                goUp()
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requireActivity().onBackPressedDispatcher.addCallback(this, backCallback)
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        enableSearch(getString(R.string.library_search_hint)) { query -> search(query) }
        if (trail == null) openRoot() else showCurrentFolderOrSearch()
        // O que toca e os marcadores mudam as linhas no lugar, sem ler a pasta de novo.
        watchRowState { refreshRowState() }
    }

    /** Refaz as linhas à vista (a pasta ou a busca) com o "Tocando" e os marcadores de agora. */
    private fun refreshRowState() {
        if (loadJob?.isActive == true) return
        when {
            searchQuery != null -> showSearchResults(focusIndex = null)
            trail != null && children.isNotEmpty() -> showFolder(focusIndex = null)
        }
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        updateBack()
    }

    override val handlesBack: Boolean get() = backCallback.isEnabled

    private fun updateBack() {
        backCallback.isEnabled = !isHidden && (trail?.canGoUp == true || searchQuery != null)
        // O Voltar do alto da tela aparece enquanto há uma pasta para onde voltar.
        (activity as? MainActivity)?.refreshNavigation()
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
        trail = FolderTrail(root)
        showCurrentFolderOrSearch()
    }

    private fun showCurrentFolderOrSearch() {
        val query = searchQuery
        if (query == null) load(focusIndex = null)
        else {
            binding.searchInput.setText(query)
            search(query)
        }
    }

    private fun showNoFolder() {
        if (!isViewReady) return
        searchQuery = null
        searchScope = Scope.ALL
        searchMatches = emptyList()
        binding.searchRow.visibility = View.GONE
        setHeading(getString(R.string.library_no_folder_heading))
        setActions(listOf(ScreenAction(getString(R.string.library_choose_folder)) { pickFolder.launch(null) }))
        showRows(listOf(downloadsRow(), Row(id = "library_description", title = getString(R.string.library_no_folder_text))), "")
        updateBack()
    }

    /** Lê a pasta aberta; o foco vai para a linha [focusId] ou, sem ela, para [focusIndex]. */
    private fun load(focusIndex: Int?, focusId: String? = null) {
        val folder = trail?.current ?: return showNoFolder()
        binding.searchRow.visibility = View.VISIBLE
        setHeading(folderTitle())
        setActions(folderActions())
        // As linhas da pasta anterior saem já: nada dela fica sob o nome da pasta nova.
        children = emptyList()
        showRows(emptyList(), getString(R.string.loading))
        updateBack()
        loadJob?.cancel()
        // Um provedor lento pode responder fora de ordem; só vale a resposta da pasta que está aberta.
        fun stillWanted() = trail?.current === folder && searchQuery == null
        loadJob = background(
            work = { app.library.children(folder) },
            onError = {
                if (stillWanted()) showRows(emptyList(), getString(R.string.library_folder_error))
            },
        ) { entries ->
            if (!stillWanted()) return@background
            children = sorted(entries)
            showFolder(focusIndex, focusId)
        }
    }

    /** O caminho da pasta aberta, como "Música / Rock / Beatles". */
    private fun folderTitle(): String = trail?.path { it.name }.orEmpty()

    /**
     * Tocar a pasta, pô-la numa playlist (como o "Adicionar a pasta atual inteira à playlist" e
     * o "Abrir em nova playlist" do explorador do Windows), a classificação, as tags, trocar de
     * pasta, atualizar e, por último, Localizar.
     */
    private fun folderActions(): List<ScreenAction> = listOf(
        searchScopeAction(),
        ScreenAction(getString(R.string.library_play_folder)) { playFolder(recursive = false) },
        ScreenAction(getString(R.string.library_play_with_subfolders)) { playFolder(recursive = true) },
        ScreenAction(getString(R.string.add_to_playlist)) { currentFolderTo(Mode.PLAYLIST_ADD) },
        ScreenAction(getString(R.string.library_create_playlist)) { currentFolderTo(Mode.PLAYLIST_CREATE) },
    ) + sortActions() + listOf(
        ScreenAction(getString(R.string.conversion_folder_action)) { ConversionFragment.openFolder(main, children) },
        ScreenAction(getString(R.string.tags_edit_folder)) { editFolderTags() },
        ScreenAction(getString(R.string.library_change_folder)) { pickFolder.launch(app.library.rootUri) },
        ScreenAction(getString(R.string.library_open_downloads), ::openDownloads),
        ScreenAction(getString(R.string.refresh)) {
            app.library.invalidate()
            load(focusIndex = null)
        },
        findAction(),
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
        if (trail == null) return
        children = sorted(children)
        setActions(folderActions())
        showFolder(focusIndex = null)
        announce(getString(R.string.library_sorted, sortLabel(settings.librarySortBy), direction), AnnounceKind.CONFIRMATIONS)
    }

    private fun showFolder(focusIndex: Int?, focusId: String? = null) {
        val rows = mutableListOf<Row>()
        trail?.parent?.let { parent -> rows += upRow(parent.name) { goUp() } }
        if (trail?.parent == null) rows += downloadsRow()
        val playing = currentMediaId
        children.forEach { entry -> rows += rowFor(entry, playing) }
        val empty = getString(R.string.library_folder_empty)
        // Uma subpasta vazia: o aviso vem depois da Pasta acima, em vez de sumir.
        if (children.isEmpty() && rows.isNotEmpty()) rows += Row(id = "status", title = empty)
        showRows(rows, empty, indexOfRow(rows, focusId) ?: focusIndex)
    }

    private fun downloadsRow(): Row = folderRow(
        id = "library_downloads",
        title = getString(R.string.library_open_downloads),
        open = ::openDownloads,
    )

    private fun openDownloads() {
        asParent() // Guarda a linha atual para o foco voltar quando o usuário fechar Downloads.
        Cues.play(Cue.OPEN)
        main.push(DownloadsFragment())
    }

    /** A linha de um item da pasta; [playing] é o endereço do que toca, para a linha dele dizer "Tocando". */
    private fun rowFor(entry: LibraryEntry, playing: String?): Row = when {
        entry.isFolder -> folderRow(
            id = entry.documentId,
            title = entry.name,
            open = { enter(entry) },
            actions = listOf(
                RowAction(getString(R.string.library_play_folder)) { playEntries(entry, recursive = true, mode = Mode.PLAY) },
                RowAction(getString(R.string.add_to_queue)) { playEntries(entry, recursive = true, mode = Mode.ENQUEUE) },
                RowAction(getString(R.string.play_next)) { playEntries(entry, recursive = true, mode = Mode.NEXT) },
                RowAction(getString(R.string.add_to_playlist)) { playEntries(entry, recursive = true, mode = Mode.PLAYLIST_ADD) },
                RowAction(getString(R.string.library_create_playlist)) { playEntries(entry, recursive = true, mode = Mode.PLAYLIST_CREATE) },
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
            // "Tocando. Favorito, 5 estrelas. MP3", como o ▶ e os marcadores do explorador do Windows.
            detail = item(entry).mediaId.let { id -> mediaDetail(id, playing = id == playing, base = MediaTypes.extensionOf(entry.name).uppercase()) },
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


    /** Entra na subpasta [folder], com o foco na primeira linha (a Pasta acima), como no Windows, com o som de pasta aberta. */
    private fun enter(folder: LibraryEntry) {
        val path = trail ?: return
        path.enter(folder, fromRowId = folder.documentId)
        Cues.play(Cue.OPEN)
        load(focusIndex = 0)
    }

    /** Volta à pasta de cima, com o foco na subpasta de onde se saiu e o som de volta. */
    private fun goUp() {
        val path = trail ?: return
        if (!path.goUp()) return
        Cues.play(Cue.BACK)
        load(focusIndex = 0, focusId = path.returnRowId)
    }

    /** Toca as mídias da pasta aberta, começando pela escolhida; o resto da pasta vira a fila. */
    private fun playFrom(entry: LibraryEntry) {
        val media = children.filter { it.isPlayable }
        val start = media.indexOfFirst { it.documentId == entry.documentId }.coerceAtLeast(0)
        main.hub.play(media.map(::item), start)
    }

    private fun playFolder(recursive: Boolean) {
        val folder = trail?.current ?: return
        playEntries(folder, recursive, Mode.PLAY)
    }

    private enum class Mode { PLAY, ENQUEUE, NEXT, PLAYLIST_ADD, PLAYLIST_CREATE }

    /**
     * Põe a pasta aberta numa playlist. Com subpastas, pergunta se elas entram, como as duas
     * formas de tocar a pasta; sem elas, vai direto.
     */
    private fun currentFolderTo(mode: Mode) {
        val folder = trail?.current ?: return
        if (children.none { it.isFolder }) {
            playEntries(folder, recursive = false, mode = mode)
            return
        }
        val options = listOf(getString(R.string.library_scope_folder), getString(R.string.library_scope_subfolders))
        Dialogs.choose(requireContext(), getString(R.string.library_scope_title), options) { which ->
            playEntries(folder, recursive = which == 1, mode = mode)
        }
    }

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
                Mode.PLAYLIST_ADD -> PlaylistPicker.add(this, items.mapNotNull(TrackActions::entryOf))
                Mode.PLAYLIST_CREATE -> createPlaylist(folder.name, items)
            }
        }
    }

    /** Uma playlist nova com o nome da pasta e as mídias dela, como o "Abrir em nova playlist" do Windows. */
    private fun createPlaylist(name: String, items: List<MediaItem>) {
        val entries = items.mapNotNull(TrackActions::entryOf)
        val created = app.playlists.create(name, entries)
        if (created == null) {
            announce(getString(R.string.playlist_save_error))
            return
        }
        Cues.play(Cue.SUCCESS)
        announce(getString(R.string.library_playlist_created, created.name, entries.size), AnnounceKind.CONFIRMATIONS)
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
        val scope = searchScope
        val terms = LibrarySearch.terms(text)
        if (terms.isEmpty() && scope == Scope.ALL) {
            clearSearch()
            return
        }
        searchQuery = text
        searchMatches = emptyList()
        loadJob?.cancel()
        setHeading(if (text.isEmpty()) scopeLabel(scope) else getString(R.string.search_results_for, text))
        setActions(searchActions())
        showRows(emptyList(), getString(R.string.loading))
        updateBack()
        loadJob = background(
            work = { app.library.index().files.filter { LibrarySearch.matches(it.relativePath, terms) } },
            onError = {
                if (searchQuery == text && searchScope == scope) showRows(emptyList(), getString(R.string.library_folder_error))
            },
        ) { matches ->
            if (searchQuery != text || searchScope != scope) return@background
            // Classifica na chegada, com o que estiver escolhido agora (a pessoa pode ter mudado no meio).
            searchMatches = sorted(matches)
            val count = showSearchResults(focusIndex = 0)
            announce(getString(R.string.search_count, count))
        }
    }

    private fun scopeLabel(scope: Scope) = getString(when (scope) {
        Scope.ALL -> R.string.library_search_all
        Scope.FAVORITES -> R.string.smart_favorites
        Scope.RATED -> R.string.library_search_rated
        Scope.HISTORY -> R.string.smart_history
    })

    private fun searchScopeAction() =
        ScreenAction(getString(R.string.library_search_filter_value, scopeLabel(searchScope))) {
            val scopes = Scope.entries
            Dialogs.choose(
                requireContext(), getString(R.string.library_search_filter), scopes.map(::scopeLabel), scopes.indexOf(searchScope),
            ) { which ->
                if (!isViewReady) return@choose
                val newScope = scopes[which]
                if (newScope == searchScope) return@choose
                searchScope = newScope
                search(binding.searchInput.text?.toString().orEmpty())
            }
        }

    private fun searchActions(): List<ScreenAction> =
        listOf(searchScopeAction(), ScreenAction(getString(R.string.clear_search)) { clearSearch() }) + sortActions()

    /** Os resultados da busca, na classificação escolhida, até [MAX_RESULTS]. */
    private fun showSearchResults(focusIndex: Int?): Int {
        val found = if (searchScope == Scope.ALL) searchMatches.take(MAX_RESULTS) else {
            val marked = LibrarySearch.markedLocations(searchScope, app.libraryMarks.marks)
            searchMatches.asSequence()
                .filter { it.isPlayable && it.uri.toString() in marked }
                .take(MAX_RESULTS)
                .toList()
        }
        val playing = currentMediaId
        val rows = found.map { entry ->
            val base = rowFor(entry, playing)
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
        return found.size
    }

    private fun clearSearch() {
        // Sair da busca (Voltar ou Limpar busca) é voltar à pasta de antes, com o mesmo som.
        if (searchQuery != null) Cues.play(Cue.BACK)
        searchQuery = null
        searchScope = Scope.ALL
        searchMatches = emptyList()
        clearSearchText()
        if (trail == null) openRoot() else load(focusIndex = null)
    }

    private companion object {
        const val MAX_RESULTS = 500
    }
}
