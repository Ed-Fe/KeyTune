package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import android.widget.PopupMenu
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind
import io.github.edfe.keytune.keytube.KeyTubePage

/**
 * O KeyTube, organizado como no KeyTune para Windows: a busca com o Tipo, o nome da lista
 * atual e uma lista só. No início, com a conta conectada, a lista mostra as pastas do
 * YouTube Music (Para você, playlists, curtidas e histórico); a busca e as pastas abrem
 * na mesma lista, e o Voltar volta ao início. A conta fica no botão Conta, no canto
 * direito da barra do alto.
 */
class KeyTubeFragment : KeyTubeScreen(), AccountScreen {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    /** As pastas do início, na ordem do Windows. */
    private enum class Folder(val label: Int, val load: (io.github.edfe.keytune.keytube.YouTubeMusicAccount) -> KeyTubePage) {
        HOME(R.string.keytube_home, { it.home() }),
        PLAYLISTS(R.string.keytube_playlists, { it.libraryPlaylists() }),
        LIKED(R.string.keytube_liked, { it.likedSongs() }),
        HISTORY(R.string.keytube_history, { it.history() }),
    }

    private sealed interface Place {
        data object Root : Place
        data class InFolder(val folder: Folder) : Place
        data class Search(val query: String) : Place
    }

    private var place: Place = Place.Root
    /** Se a conta estava aberta da última vez que a tela foi montada. */
    private var shownSignedIn: Boolean? = null
    private var nameRequested = false

    override val playsWholeList: Boolean get() = place !is Place.Search

    private val searchKind: SearchKind
        get() = runCatching { SearchKind.valueOf(app.settings.keyTubeSearchKind) }.getOrDefault(SearchKind.SONGS)

    override val accountLabel: String
        get() {
            val account = app.keyTubeAccount
            if (!account.isSignedIn) return getString(R.string.keytube_connect)
            val name = account.accountName
            return if (name != null) getString(R.string.keytube_account_named, name) else getString(R.string.keytube_account_connected)
        }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        enableSearch(getString(R.string.keytube_search_hint)) { text -> search(text) }
        updateKind()
        refreshAccount()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // Volta da tela de login ou de uma lista: a conta pode ter mudado.
        if (!hidden && isViewReady && shownSignedIn != app.keyTubeAccount.isSignedIn) refreshAccount()
    }

    private fun refreshAccount() {
        val signedIn = app.keyTubeAccount.isSignedIn
        val changed = shownSignedIn != null && shownSignedIn != signedIn
        shownSignedIn = signedIn
        if (!signedIn) nameRequested = false
        main.refreshTitleNow()
        loadAccountName()
        // Acabou de entrar: o aviso sai junto com o resultado do que a tela carrega.
        val notice = if (signedIn && changed) getString(R.string.keytube_signed_in) else null
        when (val current = place) {
            is Place.Search -> search(current.query, notice)
            is Place.InFolder -> if (signedIn) openFolder(current.folder, notice) else showRoot()
            Place.Root -> {
                showRoot()
                if (notice != null) announce(notice)
            }
        }
    }

    /** Busca o nome da conta uma vez, para o botão Conta dizer "Conta: nome", como no Windows. */
    private fun loadAccountName() {
        val account = app.keyTubeAccount
        if (!account.isSignedIn || account.accountName != null || nameRequested) return
        nameRequested = true
        background(work = { account.loadAccountName() }, onError = { }) { main.refreshTitleNow() }
    }

    // --- Lugares --------------------------------------------------------------

    private fun showRoot(focusIndex: Int? = null) {
        place = Place.Root
        setCanGoBack(false)
        setHeading(getString(R.string.list_root))
        val folders = if (app.keyTubeAccount.isSignedIn) Folder.entries else emptyList()
        val rows = folders.map { folder ->
            Row(
                id = folder.name,
                title = getString(folder.label),
                detail = getString(R.string.library_kind_folder),
                clickLabel = getString(R.string.keytube_open),
                onClick = { openFolder(folder) },
            )
        }
        showFolders(rows, getString(R.string.keytube_start), focusIndex)
    }

    private fun openFolder(folder: Folder, notice: String? = null) {
        place = Place.InFolder(folder)
        setCanGoBack(true)
        setHeading(getString(folder.label))
        val account = app.keyTubeAccount
        load(getString(R.string.keytube_empty_list), { folder.load(account) }, notice)
    }

    private fun search(text: String, notice: String? = null) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        place = Place.Search(trimmed)
        setCanGoBack(true)
        val kind = searchKind
        setHeading(getString(R.string.keytube_results_for, kindLabel(kind), trimmed))
        load(getString(R.string.search_nothing_found), { KeyTubeExtractor.search(trimmed, kind) }, notice)
    }

    /** O Voltar sai da pasta ou da busca e volta ao início, com o foco na pasta de onde se saiu. */
    override fun onBack() {
        val focus = (place as? Place.InFolder)?.folder?.ordinal ?: 0
        showRoot(focusIndex = focus)
    }

    override fun onLoadError(exc: Exception) {
        if (KeyTubeException.reasonOf(exc) == KeyTubeException.Reason.SIGNED_OUT) main.refreshTitleNow()
    }

    // --- Tipo da busca --------------------------------------------------------

    private fun updateKind() {
        setSearchOption(getString(R.string.keytube_search_kind_button, kindLabel(searchKind))) { chooseKind() }
    }

    private fun chooseKind() {
        val kinds = SearchKind.entries
        Dialogs.choose(
            requireContext(),
            getString(R.string.keytube_search_kind),
            kinds.map(::kindLabel),
            checked = kinds.indexOf(searchKind),
        ) { which ->
            app.settings.keyTubeSearchKind = kinds[which].name
            updateKind()
            (place as? Place.Search)?.let { search(it.query) }
        }
    }

    private fun kindLabel(kind: SearchKind): String = getString(
        when (kind) {
            SearchKind.SONGS -> R.string.keytube_search_songs
            SearchKind.VIDEOS -> R.string.keytube_search_videos
            SearchKind.ALBUMS -> R.string.keytube_search_albums
            SearchKind.PLAYLISTS -> R.string.keytube_search_playlists
        },
    )

    // --- Conta ----------------------------------------------------------------

    /** Sem conta, o botão abre o login; com a conta, um menu com Desconectar conta. */
    override fun openAccount(anchor: View) {
        if (!app.keyTubeAccount.isSignedIn) {
            main.push(KeyTubeLoginFragment())
            return
        }
        val popup = PopupMenu(requireContext(), anchor)
        popup.menu.add(0, MENU_DISCONNECT, 0, getString(R.string.keytube_disconnect))
        popup.setOnMenuItemClickListener { item ->
            if (item.itemId == MENU_DISCONNECT) confirmSignOut()
            true
        }
        popup.show()
    }

    private fun confirmSignOut() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.keytube_disconnect),
            getString(R.string.keytube_sign_out_message),
            getString(R.string.keytube_disconnect),
        ) {
            app.keyTubeAccount.signOut()
            KeyTubeLoginFragment.clearBrowserSession()
            announce(getString(R.string.keytube_signed_out))
            refreshAccount()
        }
    }

    private companion object {
        const val MENU_DISCONNECT = 1
    }
}
