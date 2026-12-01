package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import android.widget.PopupMenu
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind
import io.github.edfe.keytune.keytube.KeyTubeExtractor.Source
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.KeyTubePage
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.Cues
import java.text.Collator
import java.util.Locale

/**
 * O KeyTube, organizado como no KeyTune para Windows: a busca (que também abre links
 * colados) com Onde buscar e Tipo, o nome da lista atual e uma lista só. O início mostra
 * o grupo YouTube (com a conta: recomendados, Assistir mais tarde, vídeos curtidos,
 * histórico, inscrições, canais, Shorts e notificações), o grupo YouTube Music (Para
 * você e, com a conta, playlists, curtidas e histórico), Em alta e Moods e gêneros. A
 * busca, os grupos e as pastas abrem na mesma lista, e o Voltar sobe um nível. A conta fica no botão Conta, no canto direito da barra do alto.
 */
class KeyTubeFragment : KeyTubeScreen(), AccountScreen {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    /** Os grupos do início, como no Windows: o YouTube (só com a conta) e o YouTube Music. */
    private enum class Group(val label: Int, val needsAccount: Boolean) {
        YOUTUBE(R.string.keytube_group_youtube, true),
        MUSIC(R.string.keytube_group_music, false),
    }

    /**
     * As pastas, na ordem do Windows: as do YouTube comum e as do YouTube Music (as da
     * conta só com ela conectada), e no início Em alta e Moods e gêneros, sem grupo.
     */
    private enum class Folder(val label: Int, val needsAccount: Boolean, val group: Group?) {
        YT_HOME(R.string.keytube_yt_home, true, Group.YOUTUBE),
        YT_WATCH_LATER(R.string.keytube_yt_watch_later, true, Group.YOUTUBE),
        YT_LIKED(R.string.keytube_yt_liked, true, Group.YOUTUBE),
        YT_HISTORY(R.string.keytube_yt_history, true, Group.YOUTUBE),
        YT_SUBSCRIPTIONS(R.string.keytube_yt_subscriptions, true, Group.YOUTUBE),
        YT_CHANNELS(R.string.keytube_yt_channels, true, Group.YOUTUBE),
        YT_SHORTS(R.string.keytube_yt_shorts, true, Group.YOUTUBE),
        YT_NOTIFICATIONS(R.string.keytube_yt_notifications, true, Group.YOUTUBE),
        HOME(R.string.keytube_home, false, Group.MUSIC),
        PLAYLISTS(R.string.keytube_playlists, true, Group.MUSIC),
        LIKED(R.string.keytube_liked, true, Group.MUSIC),
        HISTORY(R.string.keytube_history, true, Group.MUSIC),
        CHARTS(R.string.keytube_charts, false, null),
        MOODS(R.string.keytube_moods, false, null),
    }

    private sealed interface Place {
        data object Root : Place
        data class InGroup(val group: Group) : Place
        data class InFolder(val folder: Folder) : Place
        data class Search(val query: String) : Place
    }

    private var place: Place = Place.Root
    /** Se a conta estava aberta da última vez que a tela foi montada. */
    private var shownSignedIn: Boolean? = null
    private var nameRequested = false

    override val playsWholeList: Boolean get() = place !is Place.Search

    override val ownsPlaylists: Boolean get() = place == Place.InFolder(Folder.PLAYLISTS)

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
            is Place.InGroup -> {
                if (signedIn || !current.group.needsAccount) showGroup(current.group) else showRoot()
                if (notice != null) announce(notice)
            }
            Place.Root -> {
                showRoot()
                if (notice != null) announce(notice)
            }
        }
    }

    /**
     * Busca o nome da conta uma vez, para o botão Conta dizer "Conta: nome", como no Windows.
     * Logo depois de um login, antes, pergunta ao YouTube quantas contas Google a sessão tem
     * e, com mais de uma, pergunta qual usar.
     */
    private fun loadAccountName() {
        val account = app.keyTubeAccount
        if (!account.isSignedIn || account.accountName != null || nameRequested) return
        nameRequested = true
        background(
            work = { account.discoverSession { getString(R.string.keytube_account_number, it) } },
            onError = { nameRequested = false },
        ) { found ->
            if (found.size > 1) {
                chooseSessionAccount(found)
            } else {
                loadNameOnly()
            }
        }
    }

    private fun loadNameOnly() {
        val account = app.keyTubeAccount
        if (account.accountName != null) {
            main.refreshTitleNow()
            return
        }
        background(work = { account.loadAccountName() }, onError = { }) { main.refreshTitleNow() }
    }

    /** Como o Windows: a sessão tem mais de uma conta Google, e o usuário escolhe qual usar. */
    private fun chooseSessionAccount(found: List<Pair<Int, String>>) {
        val account = app.keyTubeAccount
        val current = found.indexOfFirst { it.first == account.authUser }.coerceAtLeast(0)
        var answered = false
        val dialog = com.google.android.material.dialog.MaterialAlertDialogBuilder(requireContext())
            .setTitle(R.string.keytube_choose_account_message)
            .setSingleChoiceItems(found.map { it.second }.toTypedArray(), current) { dialog, which ->
                answered = true
                dialog.dismiss()
                useSessionAccount(found, found[which].first)
            }
            .setNegativeButton(R.string.cancel, null)
            .create()
        dialog.setOnDismissListener { if (!answered) useSessionAccount(found, found[current].first) }
        dialog.show()
    }

    private fun useSessionAccount(found: List<Pair<Int, String>>, authUser: Int) {
        val before = app.keyTubeAccount.authUser
        app.keyTubeAccount.adoptSession(found, authUser)
        main.refreshTitleNow()
        if (authUser != before) accountChanged(getString(R.string.keytube_account_switched, app.keyTubeAccount.accountName.orEmpty()))
    }

    /** A conta mudou: a tela recarrega o que é da conta, e o aviso sai junto. */
    private fun accountChanged(notice: String) {
        nameRequested = false
        shownSignedIn = app.keyTubeAccount.isSignedIn
        main.refreshTitleNow()
        loadAccountName()
        when (val current = place) {
            is Place.InFolder -> if (app.keyTubeAccount.isSignedIn || !current.folder.needsAccount) openFolder(current.folder, notice) else {
                showRoot()
                announce(notice)
            }
            is Place.InGroup -> {
                if (app.keyTubeAccount.isSignedIn || !current.group.needsAccount) showGroup(current.group) else showRoot()
                announce(notice)
            }
            else -> {
                if (current == Place.Root) showRoot()
                announce(notice)
            }
        }
    }

    // --- Lugares --------------------------------------------------------------

    private fun showRoot(focusIndex: Int? = null) {
        place = Place.Root
        setCanGoBack(false)
        setHeading(getString(R.string.list_root))
        val rows = rootEntries().map { entry ->
            when (entry) {
                is Group -> folderRow(entry.name, getString(entry.label)) { showGroup(entry) }
                is Folder -> folderRow(entry.name, getString(entry.label)) { openFolder(entry) }
                else -> error("Entrada desconhecida")
            }
        }
        showFolders(rows, getString(R.string.keytube_start), focusIndex)
    }

    /** O que o início mostra: o grupo do YouTube (só com a conta), o do YouTube Music, Em alta e Moods. */
    private fun rootEntries(): List<Any> {
        val signedIn = app.keyTubeAccount.isSignedIn
        return Group.entries.filter { signedIn || !it.needsAccount } + Folder.entries.filter { it.group == null }
    }

    private fun groupFolders(group: Group): List<Folder> {
        val signedIn = app.keyTubeAccount.isSignedIn
        return Folder.entries.filter { it.group == group && (signedIn || !it.needsAccount) }
    }

    private fun folderRow(id: String, title: String, onClick: () -> Unit) = Row(
        id = id,
        title = title,
        detail = getString(R.string.library_kind_folder),
        clickLabel = getString(R.string.keytube_open),
        onClick = onClick,
    )

    private fun showGroup(group: Group, focusIndex: Int? = null) {
        place = Place.InGroup(group)
        setCanGoBack(true)
        setHeading(getString(group.label))
        val rows = groupFolders(group).map { folder -> folderRow(folder.name, getString(folder.label)) { openFolder(folder) } }
        val empty = if (app.keyTubeAccount.isSignedIn) getString(R.string.keytube_empty_list) else getString(R.string.keytube_start)
        showFolders(rows, empty, focusIndex ?: 0)
    }

    private fun openFolder(folder: Folder, notice: String? = null) {
        if (folder == Folder.YT_NOTIFICATIONS) {
            main.push(KeyTubeNotificationsFragment())
            if (notice != null) announce(notice)
            return
        }
        place = Place.InFolder(folder)
        setCanGoBack(true)
        setHeading(getString(folder.label))
        val account = app.keyTubeAccount
        val web = app.youTubeWeb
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
            Folder.YT_HOME -> web::homeFeed
            Folder.YT_WATCH_LATER -> web::watchLater
            Folder.YT_LIKED -> web::likedVideos
            Folder.YT_HISTORY -> web::watchHistory
            Folder.YT_SUBSCRIPTIONS -> web::subscriptionVideos
            Folder.YT_CHANNELS -> web::subscribedChannels
            Folder.YT_SHORTS -> web::shorts
            Folder.CHARTS, Folder.YT_NOTIFICATIONS -> error("Esta pasta não carrega aqui")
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

    /**
     * O Voltar sobe um nível, com o foco na pasta de onde se saiu: de uma pasta de grupo
     * para o grupo, do grupo (ou de Em alta, Moods e da busca) para o início.
     */
    override fun onBack() {
        when (val current = place) {
            is Place.InFolder -> {
                val group = current.folder.group
                if (group != null && (app.keyTubeAccount.isSignedIn || !group.needsAccount)) {
                    showGroup(group, groupFolders(group).indexOf(current.folder).coerceAtLeast(0))
                } else {
                    showRoot(focusIndex = rootEntries().indexOf(current.folder).coerceAtLeast(0))
                }
            }
            is Place.InGroup -> showRoot(focusIndex = rootEntries().indexOf(current.group).coerceAtLeast(0))
            else -> showRoot(focusIndex = 0)
        }
    }

    /** No Assistir mais tarde, cada vídeo pode sair de lá, como no Windows. */
    override fun extraActions(item: KeyTubeItem): List<RowAction> {
        if (place != Place.InFolder(Folder.YT_WATCH_LATER) || !app.keyTubeAccount.isSignedIn || item.videoId == null) return emptyList()
        return listOf(RowAction(getString(R.string.yt_watch_later_remove)) {
            background(
                work = { app.youTubeWeb.removeFromPlaylist("WL", item) },
                onError = { exc -> announce(getString(R.string.yt_watch_later_remove_failed) + " " + KeyTubeException.message(requireContext(), exc)) },
            ) {
                removeItem(item)
                Cues.play(Cue.SUCCESS)
                announce(getString(R.string.yt_watch_later_removed, item.title), AnnounceKind.CONFIRMATIONS)
            }
        })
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

    /**
     * Sem conta, o botão abre o login. Com a conta, um menu: Trocar de conta (com mais de
     * uma guardada), Adicionar outra conta e Desconectar conta.
     */
    override fun openAccount(anchor: View) {
        val account = app.keyTubeAccount
        if (!account.isSignedIn) {
            main.push(KeyTubeLoginFragment())
            return
        }
        val popup = PopupMenu(requireContext(), anchor)
        if (account.accounts.size > 1) popup.menu.add(0, MENU_SWITCH, 0, getString(R.string.keytube_switch_account))
        popup.menu.add(0, MENU_ADD, 1, getString(R.string.keytube_add_account))
        popup.menu.add(0, MENU_DISCONNECT, 2, getString(R.string.keytube_disconnect))
        popup.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                MENU_SWITCH -> chooseAccount()
                MENU_ADD -> main.push(KeyTubeLoginFragment())
                MENU_DISCONNECT -> confirmSignOut()
            }
            true
        }
        popup.show()
    }

    /** Trocar de conta: a lista das contas guardadas, com a que está em uso marcada. */
    fun chooseAccount() {
        val account = app.keyTubeAccount
        val accounts = account.accounts
        if (accounts.size < 2) {
            announce(getString(R.string.keytube_only_one_account))
            return
        }
        val labels = accounts.mapIndexed { index, saved -> saved.name.ifEmpty { getString(R.string.keytube_account_number, index + 1) } }
        val current = accounts.indexOfFirst { it.id == account.activeId }
        Dialogs.choose(requireContext(), getString(R.string.keytube_switch_account), labels, current) { which ->
            val chosen = accounts[which]
            if (chosen.id == account.activeId) return@choose
            if (account.switchTo(chosen.id)) accountChanged(getString(R.string.keytube_account_switched, labels[which]))
        }
    }

    private fun confirmSignOut() {
        val account = app.keyTubeAccount
        val name = account.accountName
        Dialogs.confirm(
            requireContext(),
            getString(R.string.keytube_disconnect),
            if (account.accounts.size > 1) getString(R.string.keytube_sign_out_one_message, name ?: getString(R.string.keytube_account_connected))
            else getString(R.string.keytube_sign_out_message),
            getString(R.string.keytube_disconnect),
        ) {
            val next = account.signOut()
            KeyTubeLoginFragment.clearBrowserSession()
            if (next == null) {
                announce(getString(R.string.keytube_signed_out))
                refreshAccount()
            } else {
                val label = next.name.ifEmpty { getString(R.string.keytube_account_connected) }
                accountChanged(getString(R.string.keytube_signed_out_switched, label))
            }
        }
    }

    private companion object {
        const val MENU_DISCONNECT = 1
        const val MENU_SWITCH = 2
        const val MENU_ADD = 3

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
