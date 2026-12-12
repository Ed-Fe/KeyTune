package io.github.edfe.keytune.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.getSystemService
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.Opml
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.playback.Cues
import java.io.IOException

/**
 * Os podcasts, organizados como no KeyTune para Windows (src/player/podcasts/folders.py e
 * panel.py): a busca "Buscar podcast ou colar endereço do feed" com o Buscar por (Podcasts
 * ou Episódios), e no início as pastas Minhas assinaturas, Episódios novos das assinaturas,
 * Continuar ouvindo, Ouvidos recentemente, Mais populares no país e Países (os mais
 * populares de cada país da lista do Windows). O país é o "País dos podcasts" das
 * Preferências ou, sem ele, o das rádios. Um endereço de feed colado abre o podcast. As
 * pastas e a busca abrem na mesma lista, como as pastas da biblioteca: a Pasta acima no
 * topo, o caminho no nome da lista e o som de pasta aberta; o Voltar volta, com o foco no
 * item de onde se saiu. O botão Ações importa e exporta as assinaturas em OPML.
 */
class PodcastsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_podcasts)

    private enum class Kind { HOME, SUBSCRIPTIONS, NEW_EPISODES, IN_PROGRESS, RECENTS, TOP, COUNTRIES, COUNTRY, SEARCH_SHOWS, SEARCH_EPISODES }

    private data class Folder(val kind: Kind, val title: String, val query: String = "") {
        val id: String get() = "folder|${kind.name}|$query"
    }

    private sealed interface Entry
    private data class FolderEntry(val folder: Folder, val detail: String) : Entry
    private data class ShowEntry(val show: PodcastShow) : Entry
    private data class EpisodeEntry(val show: PodcastShow, val episode: PodcastEpisode) : Entry

    /** As listas abertas, do início até a atual, com o item de cada uma onde o foco volta. */
    private val trail = FolderTrail(Folder(Kind.HOME, ""))
    private val current: Folder get() = trail.current
    private var entries: List<Entry> = emptyList()
    private var loading = false
    private var request = 0
    private var searchEpisodes = false
    private var openCountry = ""

    private val importPicker = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(::importOpml) }
    private val exportPicker = registerForActivityResult(ActivityResultContracts.CreateDocument(OPML_TYPE)) { uri -> uri?.let(::exportOpml) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.podcast_import_opml)) { importPicker.launch(arrayOf("text/x-opml", "text/xml", "application/xml", "*/*")) },
                ScreenAction(getString(R.string.podcast_export_opml)) { startExport() },
            ),
        )
        enableSearch(getString(R.string.podcast_search_hint)) { text -> search(text) }
        updateSearchScope()
        open(focusId = null, focusIndex = null)
    }

    /** Ao voltar de um podcast ou do player, as assinaturas e os episódios podem ter mudado. */
    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refreshLocal()
    }

    override fun onResume() {
        super.onResume()
        if (isViewReady) refreshLocal()
    }

    private fun refreshLocal() {
        if (openCountry != country() && current.kind in CATALOG_VIEWS) {
            open(focusId = null, focusIndex = null)
            return
        }
        if (current.kind in LOCAL) entries = localEntries(current.kind)
        render(null)
    }

    private fun country(): String = app.settings.effectivePodcastCountry()

    private fun countryName(code: String): String = ContentRegions.name(code)

    private fun updateSearchScope() {
        val label = getString(if (searchEpisodes) R.string.podcast_scope_episodes else R.string.tab_podcasts)
        setSearchSource(getString(R.string.podcast_search_by_button, label)) { chooseScope() }
    }

    private fun chooseScope() {
        val options = listOf(getString(R.string.tab_podcasts), getString(R.string.podcast_scope_episodes))
        Dialogs.choose(requireContext(), getString(R.string.podcast_search_by), options, if (searchEpisodes) 1 else 0) { which ->
            searchEpisodes = which == 1
            updateSearchScope()
            announce(getString(R.string.podcast_search_by_button, options[which]))
        }
    }

    // Navegação ------------------------------------------------------------------------------

    /**
     * Abre [folder] na lista, com o foco na primeira linha (a Pasta acima); [focusId] é o
     * item da lista atual onde o foco volta ao sair dela.
     */
    private fun enter(folder: Folder, focusId: String) {
        trail.enter(folder, focusId)
        open(focusId = null, focusIndex = 0, entering = true)
    }

    /** O Voltar e a Pasta acima: a lista anterior, com o foco no item de onde se saiu. */
    override fun onBack() {
        if (!trail.goUp()) return
        Cues.play(Cue.BACK)
        open(focusId = trail.returnRowId, focusIndex = 0)
    }

    /** O nome de uma lista no caminho e na Pasta acima. */
    private fun folderName(folder: Folder): String =
        when (folder.kind) {
            Kind.HOME -> getString(R.string.list_root)
            Kind.TOP -> topTitle()
            else -> folder.title
        }

    /** O nome da lista aberta, para a Pasta acima de um podcast aberto daqui. */
    override val listName: String get() = folderName(current)

    /**
     * Mostra a lista aberta, com o foco na linha [focusId] ou, sem ela, em [focusIndex].
     * [entering] toca o som de pasta aberta quando a lista chega, como no Windows.
     */
    private fun open(focusId: String?, focusIndex: Int?, entering: Boolean = false) {
        val folder = current
        openCountry = country()
        request++
        loading = false
        setCanGoBack(trail.canGoUp)
        setHeading(trail.path(::folderName))
        when (folder.kind) {
            in LOCAL -> {
                entries = localEntries(folder.kind)
                render(focusId, focusIndex)
                if (entering) Cues.play(Cue.OPEN)
            }
            else -> load(folder, focusId, entering)
        }
    }

    private fun topTitle(): String {
        val code = country()
        return if (code.isEmpty()) getString(R.string.podcast_top) else getString(R.string.podcast_top_in, countryName(code))
    }

    /** As listas que moram no aparelho, refeitas sempre que a tela volta. */
    private fun localEntries(kind: Kind): List<Entry> = when (kind) {
        Kind.HOME -> listOf(
            FolderEntry(Folder(Kind.SUBSCRIPTIONS, getString(R.string.podcast_subscriptions)), countText(R.string.podcast_count_short, app.podcastStore.subscriptions().size)),
            FolderEntry(Folder(Kind.NEW_EPISODES, getString(R.string.podcast_new_episodes)), ""),
            FolderEntry(Folder(Kind.IN_PROGRESS, getString(R.string.podcast_in_progress)), countText(R.string.episode_count_short, inProgress().size)),
            FolderEntry(Folder(Kind.RECENTS, getString(R.string.podcast_recents)), ""),
            FolderEntry(Folder(Kind.TOP, topTitle()), ""),
            FolderEntry(Folder(Kind.COUNTRIES, getString(R.string.radio_countries_folder)), ""),
        )
        // A lista curta de países do Windows; cada um abre os mais populares de lá.
        Kind.COUNTRIES -> ContentRegions.sortedCodes().map { code ->
            FolderEntry(Folder(Kind.COUNTRY, getString(R.string.podcast_top_in, countryName(code)), code), "")
        }
        Kind.SUBSCRIPTIONS -> app.podcastStore.subscriptions().map(::ShowEntry)
        Kind.IN_PROGRESS -> inProgress().map { EpisodeEntry(it.show, it.episode) }
        Kind.RECENTS -> app.podcastHistory.all().map { EpisodeEntry(it.show, it.episode) }
        else -> emptyList()
    }

    /** Os episódios começados e ainda não terminados, do tocado por último para o mais antigo. */
    private fun inProgress() = app.podcastHistory.all().filter {
        app.resume.get(it.episode.mediaUrl) != null && !app.podcastStore.isFinished(it.episode.mediaUrl)
    }

    private fun countText(template: Int, count: Int): String = if (count > 0) getString(template, count) else ""

    private fun load(folder: Folder, focusId: String?, entering: Boolean) {
        val id = request
        entries = emptyList()
        loading = true
        render(null)
        val code = country()
        // As inscrições são lidas aqui, na thread principal, como no resto do app.
        val shows = if (folder.kind == Kind.NEW_EPISODES) app.podcastStore.subscriptions() else emptyList()
        background(
            work = {
                when (folder.kind) {
                    Kind.TOP -> app.podcasts.topShows(code).map(::ShowEntry)
                    Kind.COUNTRY -> app.podcasts.topShows(folder.query).map(::ShowEntry)
                    Kind.SEARCH_SHOWS -> app.podcasts.search(folder.query, code).map(::ShowEntry)
                    Kind.SEARCH_EPISODES -> app.podcasts.searchEpisodes(folder.query, code).map { (show, episode) -> EpisodeEntry(show, episode) }
                    else -> {
                        val (found, failed) = app.podcasts.newEpisodes(shows)
                        // Nenhum feed respondeu (sem internet, quase sempre): uma lista vazia
                        // daria a entender que não há episódios novos.
                        if (shows.isNotEmpty() && found.isEmpty() && failed == shows.size) throw IOException("no feed answered")
                        found.map { (show, episode) -> EpisodeEntry(show, episode) }
                    }
                }
            },
            onError = {
                if (id == request) {
                    loading = false
                    render(null)
                    announce(getString(if (folder.kind == Kind.NEW_EPISODES) R.string.podcast_new_episodes_failed else R.string.podcast_error))
                }
            },
        ) { found ->
            if (id != request) return@background
            loading = false
            entries = found
            render(focusId, 0)
            if (entering) Cues.play(Cue.OPEN)
            val episodes = found.count { it is EpisodeEntry }
            announce(if (episodes > 0) getString(R.string.episodes_count, episodes) else getString(R.string.podcast_count, found.size))
        }
    }

    // Busca ----------------------------------------------------------------------------------

    /** Um endereço de feed colado abre o podcast; um nome busca podcasts ou episódios. */
    private fun search(text: String) {
        val query = text.trim()
        if (query.isEmpty()) return
        if (MediaTypes.isWebUrl(query)) {
            clearSearchText()
            announce(getString(R.string.podcast_opening_feed))
            main.push(EpisodesFragment.create(PodcastShow(title = query, feedUrl = query)))
            return
        }
        // Ao sair da busca, o foco volta à linha em que estava (não à Pasta acima).
        val focusId = adapter.focusedRowId?.takeIf { id -> id != UP_ROW_ID && adapter.rows.any { it.id == id } }
            ?: adapter.rows.firstOrNull { it.id != UP_ROW_ID }?.id
        val folder = if (searchEpisodes) {
            Folder(Kind.SEARCH_EPISODES, getString(R.string.podcast_episodes_with, query), query)
        } else {
            Folder(Kind.SEARCH_SHOWS, getString(R.string.search_results_for, query), query)
        }
        // Uma busca depois de outra fica no lugar dela, para o Voltar não passar pelas duas.
        if (current.kind != Kind.SEARCH_SHOWS && current.kind != Kind.SEARCH_EPISODES) trail.enter(folder, focusId) else trail.replace(folder)
        open(focusId = null, focusIndex = 0)
    }

    // Linhas ---------------------------------------------------------------------------------

    private fun render(focusId: String?, focusIndex: Int? = null) {
        if (!isViewReady) return
        val rows = mutableListOf<Row>()
        trail.parent?.let { parent -> rows += upRow(folderName(parent)) { onBack() } }
        if (!loading) rows += entries.map(::rowFor)
        // Dentro de uma lista, o "Carregando" e a lista vazia vêm depois da Pasta acima.
        if (rows.isNotEmpty() && (loading || entries.isEmpty())) rows += Row(id = "status", title = emptyText())
        showRows(rows, emptyText(), indexOfRow(rows, focusId) ?: focusIndex)
    }

    private fun emptyText(): String = when {
        loading -> getString(R.string.loading)
        current.kind == Kind.SUBSCRIPTIONS || (current.kind == Kind.NEW_EPISODES && app.podcastStore.subscriptions().isEmpty()) ->
            getString(R.string.podcast_subscriptions_empty)
        current.kind == Kind.IN_PROGRESS -> getString(R.string.podcast_in_progress_empty)
        current.kind == Kind.RECENTS -> getString(R.string.podcast_recents_empty)
        else -> getString(R.string.search_nothing_found)
    }

    private fun rowFor(entry: Entry): Row = when (entry) {
        is FolderEntry -> folderRow(id = entry.folder.id, title = entry.folder.title, detail = entry.detail) { enter(entry.folder, entry.folder.id) }
        is ShowEntry -> showRow(entry.show)
        is EpisodeEntry -> PodcastRows.episodeRow(this, entry.show, entry.episode, withShow = true) {
            val id = "episode|${entry.episode.mediaUrl}"
            if (current.kind == Kind.IN_PROGRESS || current.kind == Kind.RECENTS) entries = localEntries(current.kind)
            render(id, adapter.rows.indexOfFirst { it.id == id }.takeIf { it >= 0 })
        }
    }

    private fun showRow(show: PodcastShow): Row {
        val subscribed = app.podcastStore.isSubscribed(show.feedUrl)
        val detail = buildList {
            if (show.author.isNotEmpty()) add(show.author)
            if (subscribed && current.kind != Kind.SUBSCRIPTIONS) add(getString(R.string.podcast_is_subscribed))
        }.joinToString(". ")
        return Row(
            id = "show|${show.feedUrl}",
            title = show.title,
            detail = detail,
            clickLabel = getString(R.string.podcast_open_episodes),
            // O podcast abre por cima desta lista como uma pasta, com a Pasta acima e o caminho.
            onClick = { main.push(EpisodesFragment.create(show, asParent())) },
            actions = listOf(
                RowAction(getString(if (subscribed) R.string.podcast_unsubscribe else R.string.podcast_subscribe)) { toggle(show) },
                RowAction(getString(R.string.podcast_details)) { showDetails(show, subscribed) },
                RowAction(getString(R.string.podcast_copy_feed)) { copyFeed(show) },
            ),
        )
    }

    private fun toggle(show: PodcastShow) {
        val id = "show|${show.feedUrl}"
        val index = adapter.rows.indexOfFirst { it.id == id }.coerceAtLeast(0)
        if (app.podcastStore.isSubscribed(show.feedUrl)) {
            app.podcastStore.unsubscribe(show.feedUrl)
            announce(getString(R.string.podcast_unsubscribed, show.title))
        } else {
            app.podcastStore.subscribe(show)
            announce(getString(R.string.podcast_subscribed, show.title))
        }
        if (current.kind == Kind.SUBSCRIPTIONS) {
            entries = localEntries(Kind.SUBSCRIPTIONS)
            render(null, index)
        } else {
            render(id)
        }
    }

    private fun showDetails(show: PodcastShow, subscribed: Boolean) {
        val lines = buildList {
            add(getString(R.string.radio_dir_preview_name, show.title))
            if (show.author.isNotEmpty()) add(getString(R.string.podcast_info_author, show.author))
            add(getString(R.string.podcast_info_feed, show.feedUrl))
            if (subscribed) add(getString(R.string.podcast_info_subscribed))
        }
        Dialogs.showText(requireContext(), getString(R.string.podcast_details), lines.joinToString("\n"))
    }

    private fun copyFeed(show: PodcastShow) {
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(show.title, show.feedUrl))
        announce(getString(R.string.podcast_feed_copied), AnnounceKind.CONFIRMATIONS)
    }

    // OPML -----------------------------------------------------------------------------------

    private fun importOpml(uri: Uri) {
        val resolver = requireContext().contentResolver
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        background(
            work = {
                val bytes = resolver.openInputStream(uri)?.use { input ->
                    val data = input.readNBytesCompat(MAX_OPML_BYTES + 1)
                    if (data.size > MAX_OPML_BYTES) throw Opml.OpmlException("file too large")
                    data
                } ?: throw IOException("cannot open")
                Opml.parse(bytes)
            },
            onError = { announce(getString(R.string.podcast_import_failed)) },
        ) { shows ->
            var added = 0
            var already = 0
            for (show in shows) {
                if (app.podcastStore.isSubscribed(show.feedUrl)) {
                    already++
                } else if (app.podcastStore.subscribe(show)) {
                    added++
                }
            }
            val message = when {
                added == 0 && already == 0 -> getString(R.string.podcast_import_empty)
                already == 0 -> getString(R.string.podcast_imported, added)
                else -> getString(R.string.podcast_imported, added) + " " + getString(R.string.podcast_import_already, already)
            }
            announce(message)
            refreshLocal()
        }
    }

    private fun startExport() {
        if (app.podcastStore.subscriptions().isEmpty()) {
            announce(getString(R.string.podcast_export_empty))
            return
        }
        exportPicker.launch(OPML_FILE_NAME)
    }

    private fun exportOpml(uri: Uri) {
        val resolver = requireContext().contentResolver
        val shows = app.podcastStore.subscriptions()
        background(
            work = {
                // "wt" corta o arquivo: um OPML maior que já estava lá não deixa sobra no fim.
                resolver.openOutputStream(uri, "wt")?.use { it.write(Opml.build(shows).toByteArray(Charsets.UTF_8)) }
                    ?: throw IOException("cannot open")
            },
            onError = { announce(getString(R.string.podcast_export_failed)) },
        ) {
            announce(getString(R.string.podcast_exported, shows.size))
        }
    }

    /** Lê até [limit] bytes; o `readNBytes` do Java só existe a partir do Android 13. */
    private fun java.io.InputStream.readNBytesCompat(limit: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(8192)
        while (out.size() < limit) {
            val read = read(buffer, 0, minOf(buffer.size, limit - out.size()))
            if (read < 0) break
            out.write(buffer, 0, read)
        }
        return out.toByteArray()
    }

    private companion object {
        const val OPML_TYPE = "text/x-opml"
        const val OPML_FILE_NAME = "keytune-podcasts.opml"
        const val MAX_OPML_BYTES = 5 * 1024 * 1024
        val CATALOG_VIEWS = setOf(Kind.TOP, Kind.SEARCH_SHOWS, Kind.SEARCH_EPISODES)
        /** As listas que moram no aparelho e não vão à internet. */
        val LOCAL = setOf(Kind.HOME, Kind.SUBSCRIPTIONS, Kind.IN_PROGRESS, Kind.RECENTS, Kind.COUNTRIES)
    }
}
