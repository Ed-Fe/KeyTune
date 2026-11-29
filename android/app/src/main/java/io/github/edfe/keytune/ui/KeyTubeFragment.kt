package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import android.widget.PopupMenu
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind
import io.github.edfe.keytune.keytube.KeyTubeExtractor.Source
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.KeyTubePage
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.text.Collator
import java.util.Locale

/**
 * O KeyTube, organizado como no KeyTune para Windows: a busca (que também abre links
 * colados) com Onde buscar e Tipo, o nome da lista atual e uma lista só. O início mostra
 * as pastas: Para você, as da conta (playlists, curtidas e histórico, com ela
 * conectada), Em alta e Moods e gêneros. A busca e as pastas abrem na mesma lista, e o
 * Voltar volta ao início. A conta fica no botão Conta, no canto direito da barra do alto.
 */
class KeyTubeFragment : KeyTubeScreen(), AccountScreen {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    /**
     * As pastas do início, na ordem do Windows: as do YouTube Music (as da conta só com ela
     * conectada), depois Em alta e Moods e gêneros, que não precisam de conta.
     */
    private enum class Folder(val label: Int, val needsAccount: Boolean) {
        HOME(R.string.keytube_home, false),
        PLAYLISTS(R.string.keytube_playlists, true),
        LIKED(R.string.keytube_liked, true),
        HISTORY(R.string.keytube_history, true),
        CHARTS(R.string.keytube_charts, false),
        MOODS(R.string.keytube_moods, false),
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
            is Place.InFolder -> if (signedIn || !current.folder.needsAccount) openFolder(current.folder, notice) else showRoot()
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
        val signedIn = app.keyTubeAccount.isSignedIn
        val folders = Folder.entries.filter { signedIn || !it.needsAccount }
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
        if (folder == Folder.CHARTS) {
            showLoaded(chartCountries(), getString(R.string.keytube_empty_list))
            if (notice != null) announce(notice)
            return
        }
        val work: () -> KeyTubePage = when (folder) {
            Folder.HOME -> account::home
            Folder.PLAYLISTS -> account::libraryPlaylists
            Folder.LIKED -> account::likedSongs
            Folder.HISTORY -> account::history
            Folder.MOODS -> account::moodCategories
            Folder.CHARTS -> error("Em alta não carrega")
        }
        load(getString(R.string.keytube_empty_list), work, notice)
    }

    /**
     * Os países do Em alta, como no Windows: o Global primeiro e depois os continentes,
     * cada um com os seus países em ordem alfabética, pelo nome no idioma do aparelho.
     */
    private fun chartCountries(): List<KeyTubeItem> {
        val collator = Collator.getInstance()
        fun country(code: String) = KeyTubeItem(
            kind = KeyTubeItem.Kind.CATEGORY,
            title = Locale("", code).displayCountry.ifEmpty { code },
            openRef = KeyTubeItem.CHART_PREFIX + code,
        )
        val global = KeyTubeItem(
            kind = KeyTubeItem.Kind.CATEGORY,
            title = getString(R.string.keytube_charts_global),
            openRef = KeyTubeItem.CHART_PREFIX + "ZZ",
        )
        return listOf(global) + CHART_CONTINENTS.map { (label, codes) ->
            val countries = codes.map(::country).sortedWith { a, b -> collator.compare(a.title, b.title) }
            KeyTubeItem(
                kind = KeyTubeItem.Kind.SHELF,
                title = getString(label),
                subtitle = countries.take(3).joinToString(", ") { it.title },
                children = countries,
            )
        }
    }

    private fun search(text: String, notice: String? = null) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        if (YouTubeLinks.looksLikeLink(trimmed)) {
            openLink(trimmed)
            return
        }
        place = Place.Search(trimmed)
        setCanGoBack(true)
        val kind = searchKind
        setHeading(getString(R.string.keytube_results_for, kindLabel(kind), trimmed))
        load(getString(R.string.search_nothing_found), { KeyTubeExtractor.search(trimmed, kind) }, notice)
    }

    /**
     * Um link colado na busca abre direto, como no Windows: a playlist ou o mix numa lista
     * por cima, o canal com os vídeos dele, e o vídeo começa a tocar.
     */
    private fun openLink(link: String) {
        when (val target = YouTubeLinks.target(link)) {
            is YouTubeLinks.Target.Playlist -> main.push(
                KeyTubeListFragment.create(
                    KeyTubeItem(kind = KeyTubeItem.Kind.PLAYLIST, title = getString(R.string.keytube_link_playlist), openRef = target.url),
                ),
            )
            is YouTubeLinks.Target.Channel -> main.push(
                KeyTubeListFragment.create(
                    KeyTubeItem(kind = KeyTubeItem.Kind.CHANNEL, title = getString(R.string.keytube_link_channel), openRef = target.url),
                ),
            )
            is YouTubeLinks.Target.Video -> {
                val title = getString(R.string.keytube_link_video, target.videoId)
                play(listOf(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = title, videoId = target.videoId)), 0, shuffled = false)
            }
            null -> announce(getString(R.string.keytube_link_invalid))
        }
    }

    /** O Voltar sai da pasta ou da busca e volta ao início, com o foco na pasta de onde se saiu. */
    override fun onBack() {
        val signedIn = app.keyTubeAccount.isSignedIn
        val visible = Folder.entries.filter { signedIn || !it.needsAccount }
        val focus = (place as? Place.InFolder)?.folder?.let(visible::indexOf)?.coerceAtLeast(0) ?: 0
        showRoot(focusIndex = focus)
    }

    override fun onLoadError(exc: Exception) {
        if (KeyTubeException.reasonOf(exc) == KeyTubeException.Reason.SIGNED_OUT) main.refreshTitleNow()
    }

    // --- Onde buscar e Tipo ----------------------------------------------------

    private fun updateKind() {
        val kind = searchKind
        setSearchSource(getString(R.string.keytube_search_source_button, sourceLabel(kind.source))) { chooseSource() }
        setSearchOption(getString(R.string.keytube_search_kind_button, kindLabel(kind))) { chooseKind() }
    }

    /** Trocar o lugar volta o Tipo para o primeiro dele (Músicas, ou Vídeos no YouTube). */
    private fun chooseSource() {
        val sources = Source.entries
        Dialogs.choose(
            requireContext(),
            getString(R.string.keytube_search_source),
            sources.map(::sourceLabel),
            checked = sources.indexOf(searchKind.source),
        ) { which ->
            val source = sources[which]
            if (source == searchKind.source) return@choose
            app.settings.keyTubeSearchKind = SearchKind.of(source).first().name
            updateKind()
            (place as? Place.Search)?.let { search(it.query) }
        }
    }

    private fun chooseKind() {
        val kinds = SearchKind.of(searchKind.source)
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

    private fun sourceLabel(source: Source): String = getString(
        when (source) {
            Source.MUSIC -> R.string.keytube_source_music
            Source.YOUTUBE -> R.string.keytube_source_youtube
        },
    )

    private fun kindLabel(kind: SearchKind): String = getString(
        when (kind) {
            SearchKind.SONGS -> R.string.keytube_search_songs
            SearchKind.VIDEOS, SearchKind.YOUTUBE_VIDEOS -> R.string.keytube_search_videos
            SearchKind.ALBUMS -> R.string.keytube_search_albums
            SearchKind.ARTISTS -> R.string.keytube_search_artists
            SearchKind.PLAYLISTS, SearchKind.YOUTUBE_PLAYLISTS -> R.string.keytube_search_playlists
            SearchKind.YOUTUBE_LIVE -> R.string.live
            SearchKind.YOUTUBE_CHANNELS -> R.string.keytube_search_channels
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

        /** Os continentes e os países do Em alta, os mesmos do KeyTune para Windows. */
        val CHART_CONTINENTS = listOf(
            R.string.continent_south_america to listOf("BR", "AR", "BO", "CL", "CO", "EC", "PY", "PE", "UY"),
            R.string.continent_north_central_america to listOf("CA", "US", "MX", "CR", "SV", "GT", "HN", "NI", "PA", "DO"),
            R.string.continent_europe to listOf(
                "DE", "AT", "BE", "DK", "ES", "EE", "FI", "FR", "NL", "HU", "IE", "IS", "IT", "LU", "NO", "PL",
                "PT", "GB", "CZ", "RO", "RU", "SE", "CH", "UA",
            ),
            R.string.continent_asia to listOf("SA", "KR", "AE", "IN", "ID", "IL", "JP", "TR"),
            R.string.continent_africa to listOf("ZA", "EG", "NG", "KE"),
            R.string.continent_oceania to listOf("AU", "NZ"),
        )
    }
}
