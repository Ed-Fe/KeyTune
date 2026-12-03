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
 * histórico, inscrições, canais, Shorts e notificações; sem ela, só a linha Conectar conta
 * do YouTube), o grupo YouTube Music (Para você e, com a conta, playlists, curtidas e
 * histórico; sem ela, a linha de conectar no lugar delas), Em alta e Moods e gêneros. A
 * busca, os grupos e as pastas abrem na mesma lista, como as pastas da biblioteca: a Pasta
 * acima no topo, o caminho no nome da lista e o som de pasta aberta; o Voltar sobe um
 * nível. A conta fica no botão Conta, no canto direito da barra do alto.
 */
class KeyTubeFragment : KeyTubeScreen(), AccountScreen {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    /**
     * Os grupos do início, como no Windows: o YouTube e o YouTube Music. Os dois aparecem
     * sempre; sem a conta, a linha de conectar fica no lugar das pastas dela (no YouTube, que
     * só tem pastas da conta, é a única linha).
     */
    private enum class Group(val label: Int) {
        YOUTUBE(R.string.keytube_group_youtube),
        MUSIC(R.string.keytube_group_music),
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

    /** Do início até o lugar aberto, com a linha de cada um de onde se entrou no de dentro. */
    private val trail = FolderTrail<Place>(Place.Root)
    private val place: Place get() = trail.current
    /** Se a conta estava aberta da última vez que a tela foi montada, e qual era. */
    private var shownSignedIn: Boolean? = null
    private var shownAccountId: String? = null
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
        // Volta da tela de login ou de uma lista: a conta pode ter mudado, ou entrado de novo.
        val account = app.keyTubeAccount
        if (!hidden && isViewReady && (shownSignedIn != account.isSignedIn || shownAccountId != account.activeId)) refreshAccount()
    }

    /** O [refreshAccount] já refaz a lista, junto com o aviso de que a conta entrou. */
    override fun reloadAfterSignIn() {}

    private fun refreshAccount() {
        val signedIn = app.keyTubeAccount.isSignedIn
        val accountId = app.keyTubeAccount.activeId
        val changed = shownSignedIn != null && (shownSignedIn != signedIn || shownAccountId != accountId)
        shownSignedIn = signedIn
        shownAccountId = accountId
        if (!signedIn || changed) nameRequested = false
        main.refreshTitleNow()
        loadAccountName()
        // Acabou de entrar: o aviso sai junto com o resultado do que a tela carrega.
        val notice = if (signedIn && changed) getString(R.string.keytube_signed_in) else null
        when (val current = place) {
            is Place.Search -> search(current.query, notice)
            is Place.InFolder -> if (signedIn || !current.folder.needsAccount) openFolder(current.folder, notice) else leaveAccountFolder(current.folder)
            is Place.InGroup -> {
                // A conta entrou ou saiu com o grupo aberto: a linha de conectar vira as pastas
                // da conta (ou o contrário), e o foco vai para a primeira delas.
                showGroup(current.group, if (changed) accountRowId(current.group) else null)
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
        shownAccountId = app.keyTubeAccount.activeId
        main.refreshTitleNow()
        if (authUser != before) accountChanged(getString(R.string.keytube_account_switched, app.keyTubeAccount.accountName.orEmpty()))
    }

    /** A conta mudou: a tela recarrega o que é da conta, e o aviso sai junto. */
    private fun accountChanged(notice: String) {
        nameRequested = false
        shownSignedIn = app.keyTubeAccount.isSignedIn
        shownAccountId = app.keyTubeAccount.activeId
        main.refreshTitleNow()
        loadAccountName()
        when (val current = place) {
            is Place.InFolder -> if (app.keyTubeAccount.isSignedIn || !current.folder.needsAccount) openFolder(current.folder, notice) else {
                leaveAccountFolder(current.folder)
                announce(notice)
            }
            is Place.InGroup -> {
                showGroup(current.group, firstGroupRowId(current.group))
                announce(notice)
            }
            else -> {
                if (current == Place.Root) showRoot()
                announce(notice)
            }
        }
    }

    // --- Lugares --------------------------------------------------------------

    /** O nome de um lugar no caminho e na Pasta acima. */
    private fun placeName(target: Place): String = when (target) {
        Place.Root -> getString(R.string.list_root)
        is Place.InGroup -> getString(target.group.label)
        is Place.InFolder -> getString(target.folder.label)
        is Place.Search -> getString(R.string.keytube_results_for, kindLabel(searchKind), target.query)
    }

    /** O nome do lugar aberto, para a Pasta acima de um álbum ou playlist aberto daqui. */
    override val listName: String get() = placeName(place)

    /** Dentro de um grupo, de uma pasta ou da busca, a primeira linha é a Pasta acima, como na biblioteca. */
    override fun leadingRows(): List<Row> {
        val parent = trail.parent ?: return emptyList()
        return listOf(upRow(placeName(parent)) { onBack() })
    }

    /** O início; o foco vai para a linha [focusId] ou, sem ela, para [focusIndex]. */
    private fun showRoot(focusId: String? = null, focusIndex: Int? = null) {
        trail.reset(Place.Root)
        setCanGoBack(false)
        setHeading(trail.path(::placeName))
        val rows = rootEntries().map { entry ->
            when (entry) {
                is Group -> folderRow(entry.name, getString(entry.label)) { enterGroup(entry) }
                is Folder -> folderRow(entry.name, getString(entry.label)) { enterFolder(entry) }
                else -> error("Entrada desconhecida")
            }
        }
        showFolders(rows, getString(R.string.keytube_start), indexOfRow(rows, focusId) ?: focusIndex)
    }

    /** O que o início mostra: o grupo do YouTube, o do YouTube Music, Em alta e Moods. */
    private fun rootEntries(): List<Any> = Group.entries + Folder.entries.filter { it.group == null }

    private fun groupFolders(group: Group): List<Folder> {
        val signedIn = app.keyTubeAccount.isSignedIn
        return Folder.entries.filter { it.group == group && (signedIn || !it.needsAccount) }
    }

    /** Entra no grupo [group], com o foco na primeira linha (a Pasta acima) e o som de pasta aberta. */
    private fun enterGroup(group: Group) {
        trail.enter(Place.InGroup(group), fromRowId = group.name)
        showGroup(group)
        Cues.play(Cue.OPEN)
    }

    /**
     * Entra na pasta [folder]; o som de pasta aberta toca quando ela chega. As notificações
     * abrem numa tela por cima, como no Windows.
     */
    private fun enterFolder(folder: Folder) {
        if (folder == Folder.YT_NOTIFICATIONS) {
            openNotifications()
            return
        }
        trail.enter(Place.InFolder(folder), fromRowId = folder.name)
        openFolder(folder, entering = true)
    }

    /** As notificações, por cima, como uma pasta do grupo aberto: a Pasta acima volta a ele. */
    private fun openNotifications() {
        main.push(KeyTubeNotificationsFragment.create(asParent()))
    }

    /** Mostra o grupo aberto; o foco vai para a linha [focusId] ou, sem ela, para a primeira. */
    private fun showGroup(group: Group, focusId: String? = null) {
        setCanGoBack(true)
        setHeading(trail.path(::placeName))
        val folders = groupFolders(group).map { folder -> folderRow(folder.name, getString(folder.label)) { enterFolder(folder) } }
        // Sem a conta, a linha de conectar fica no lugar das pastas dela, depois das que não pedem a conta.
        val inside = if (app.keyTubeAccount.isSignedIn) folders else folders + connectRow()
        val rows = leadingRows() + inside
        val empty = if (app.keyTubeAccount.isSignedIn) getString(R.string.keytube_empty_list) else getString(R.string.keytube_start)
        showFolders(rows, empty, indexOfRow(rows, focusId) ?: 0)
    }

    /**
     * A conta saiu com uma pasta dela aberta: volta ao grupo dessa pasta, com o foco na linha
     * de conectar, que ficou no lugar das pastas da conta. Sem grupo, volta ao início.
     */
    private fun leaveAccountFolder(folder: Folder) {
        val group = folder.group
        if (group == null || trail.parent != Place.InGroup(group)) {
            showRoot()
            return
        }
        trail.goUp()
        showGroup(group, CONNECT_ROW_ID)
    }

    /** A primeira linha do grupo depois da Pasta acima: a primeira pasta, ou a de conectar. */
    private fun firstGroupRowId(group: Group): String? =
        groupFolders(group).firstOrNull()?.name ?: CONNECT_ROW_ID.takeUnless { app.keyTubeAccount.isSignedIn }

    /** A conta entrou ou saiu: o foco vai para a primeira pasta dela, ou para a linha de conectar. */
    private fun accountRowId(group: Group): String? =
        if (app.keyTubeAccount.isSignedIn) groupFolders(group).firstOrNull { it.needsAccount }?.name else CONNECT_ROW_ID

    /**
     * A linha que, sem a conta, fica no lugar das pastas dela: abre o mesmo login do botão
     * Conta. Ao voltar com a conta, o grupo mostra as pastas dela (veja [refreshAccount]).
     */
    private fun connectRow() = Row(
        id = CONNECT_ROW_ID,
        title = getString(R.string.keytube_connect_youtube),
        detail = getString(R.string.keytube_connect_youtube_detail),
        clickLabel = getString(R.string.keytube_connect),
        onClick = { main.push(KeyTubeLoginFragment()) },
    )

    /** Carrega a pasta aberta; com [entering], toca o som de pasta aberta quando ela chega. */
    private fun openFolder(folder: Folder, notice: String? = null, entering: Boolean = false) {
        if (folder == Folder.YT_NOTIFICATIONS) {
            openNotifications()
            if (notice != null) announce(notice)
            return
        }
        setCanGoBack(true)
        setHeading(trail.path(::placeName))
        val account = app.keyTubeAccount
        val web = app.youTubeWeb
        if (folder == Folder.CHARTS) {
            showLoaded(chartCountries(), getString(R.string.keytube_empty_list), focusIndex = if (entering) 0 else null)
            if (entering) Cues.play(Cue.OPEN)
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
        load(getString(R.string.keytube_empty_list), work, notice) {
            if (entering) Cues.play(Cue.OPEN)
        }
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
        // A busca abre sobre o início, como no Windows: o Voltar volta direto para ele.
        trail.reset(Place.Root)
        trail.enter(Place.Search(trimmed), fromRowId = null)
        setCanGoBack(true)
        val kind = searchKind
        setHeading(trail.path(::placeName))
        load(getString(R.string.search_nothing_found), { KeyTubeExtractor.search(trimmed, kind) }, notice)
    }

    /**
     * Um link colado na busca abre direto, como no Windows: a playlist ou o mix numa lista
     * por cima, o canal com os vídeos dele, e o vídeo começa a tocar.
     */
    private fun openLink(link: String) = KeyTubeLinks.open(main, link)

    /**
     * O Voltar e a Pasta acima sobem um nível, com o foco na pasta de onde se saiu e o som
     * de volta: de uma pasta de grupo para o grupo, do grupo (ou de Em alta, Moods e da
     * busca) para o início.
     */
    override fun onBack() {
        if (!trail.goUp()) return
        Cues.play(Cue.BACK)
        val focusId = trail.returnRowId
        when (val current = place) {
            Place.Root -> showRoot(focusId, focusIndex = 0)
            is Place.InGroup -> showGroup(current.group, focusId)
            is Place.InFolder -> openFolder(current.folder)
            is Place.Search -> search(current.query)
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
     * uma guardada), Entrar de novo (a sessão venceu), Adicionar outra conta e Desconectar conta.
     */
    override fun openAccount(anchor: View) {
        val account = app.keyTubeAccount
        if (!account.isSignedIn) {
            main.push(KeyTubeLoginFragment())
            return
        }
        val popup = PopupMenu(requireContext(), anchor)
        if (account.accounts.size > 1) popup.menu.add(0, MENU_SWITCH, 0, getString(R.string.keytube_switch_account))
        popup.menu.add(0, MENU_SIGN_IN_AGAIN, 1, getString(R.string.keytube_sign_in_again))
        popup.menu.add(0, MENU_ADD, 2, getString(R.string.keytube_add_account))
        popup.menu.add(0, MENU_DISCONNECT, 3, getString(R.string.keytube_disconnect))
        popup.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                MENU_SWITCH -> chooseAccount()
                MENU_SIGN_IN_AGAIN, MENU_ADD -> main.push(KeyTubeLoginFragment())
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

    companion object {
        private const val CONNECT_ROW_ID = "connect-account"
        private const val MENU_DISCONNECT = 1
        private const val MENU_SWITCH = 2
        private const val MENU_ADD = 3
        private const val MENU_SIGN_IN_AGAIN = 4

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
