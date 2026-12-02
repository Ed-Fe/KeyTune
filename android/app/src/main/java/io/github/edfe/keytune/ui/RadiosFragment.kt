package io.github.edfe.keytune.ui

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.text.InputType
import android.view.View
import androidx.core.content.getSystemService
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.radio.RadioBrowserClient
import io.github.edfe.keytune.radio.RadioGroup
import io.github.edfe.keytune.radio.RadioLanguages
import io.github.edfe.keytune.radio.RadioPage
import io.github.edfe.keytune.radio.RadioStation
import io.github.edfe.keytune.radio.RadioSubmission
import java.io.IOException
import java.util.Locale

/**
 * As rádios online, do diretório aberto Radio Browser, organizadas como no KeyTune para
 * Windows (src/player/radio/folders.py e panel.py).
 *
 * No alto, a busca "Buscar rádio ou colar endereço", com o Onde buscar (Todo o mundo ou o
 * país das rádios); um endereço de stream colado toca direto. No início, as pastas Rádios
 * favoritas, Ouvidas recentemente, Rádios do seu país, Mais ouvidas no mundo, Países,
 * Gêneros e Idiomas. Cada país abre Mais ouvidas, Por estado ou região e Todas, em ordem
 * alfabética. Pastas e resultados abrem na mesma lista, como as pastas da biblioteca: a
 * Pasta acima no topo, o caminho no nome da lista e o som de pasta aberta; o Voltar volta
 * à lista anterior, com o foco no item de onde se saiu. Adicionar rádio manualmente e
 * Adicionar rádio ao diretório ficam no botão Ações.
 */
class RadiosFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_radios)

    private enum class Kind {
        HOME, FAVORITES, RECENTS, TOP_WORLD, COUNTRIES, COUNTRY, COUNTRY_TOP, COUNTRY_STATES, COUNTRY_ALL,
        STATE, TAGS, TAG, LANGUAGES, LANGUAGE, SEARCH,
    }

    /**
     * Uma lista: [code] é o do país; [name] é o nome que o diretório usa (do país, do estado,
     * do gênero) ou o texto buscado; [variants] são as grafias de um idioma.
     */
    private data class Folder(
        val kind: Kind,
        val title: String,
        val code: String = "",
        val name: String = "",
        val variants: List<String> = emptyList(),
    ) {
        val id: String get() = listOf(kind.name, code, name).joinToString("|")
    }

    /** Um item da lista atual: uma rádio, ou uma pasta (com o que se lê dela, como o número de rádios). */
    private sealed interface Entry
    private data class StationEntry(val station: RadioStation) : Entry
    private data class FolderEntry(val folder: Folder, val detail: String) : Entry

    /** As listas abertas, do início até a atual, com o item de cada uma onde o foco volta. */
    private val trail = FolderTrail(Folder(Kind.HOME, ""))
    private val current: Folder get() = trail.current
    private var entries: List<Entry> = emptyList()
    private var offset = 0
    private var hasMore = false
    private var loading = false
    private var request = 0
    /** O país do Onde buscar; vazio é Todo o mundo. */
    private var searchCountry: String? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.radio_add_manually)) { addManually() },
                ScreenAction(getString(R.string.radio_add_directory)) { addToDirectory() },
            ),
        )
        enableSearch(getString(R.string.radio_search_hint)) { text -> search(text) }
        updateSearchSource()
        open()
    }

    /** O "Meu país" pode ter mudado nas Preferências: o Onde buscar e o início seguem o novo. */
    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (hidden || !isViewReady) return
        // Buscar no país antigo vira buscar no novo; Todo o mundo continua.
        if (!searchCountry.isNullOrEmpty() && searchCountry != country()) searchCountry = null
        updateSearchSource()
        if (current.kind == Kind.HOME) {
            entries = homeEntries()
            render(focusId = null)
        }
    }

    // País das rádios -------------------------------------------------------------------------

    private fun country(): String =
        app.settings.radioCountry?.takeIf { it.length == 2 } ?: Locale.getDefault().country.uppercase(Locale.ROOT).takeIf { it.length == 2 }.orEmpty()

    private fun countryName(code: String): String = try {
        Locale.Builder().setRegion(code).build().displayCountry.ifEmpty { code }
    } catch (exc: java.util.IllformedLocaleException) {
        code
    }

    private fun scopeCountry(): String = searchCountry ?: country()

    private fun updateSearchSource() {
        val code = scopeCountry()
        val label = if (code.isEmpty()) getString(R.string.radio_scope_world) else countryName(code)
        setSearchSource(getString(R.string.keytube_search_source_button, label)) { chooseScope() }
    }

    private fun chooseScope() {
        val code = country()
        val options = buildList {
            add(getString(R.string.radio_scope_world))
            if (code.isNotEmpty()) add(countryName(code))
        }
        val checked = if (scopeCountry().isEmpty() || code.isEmpty()) 0 else 1
        Dialogs.choose(requireContext(), getString(R.string.keytube_search_source), options, checked) { which ->
            searchCountry = if (which == 0) "" else code
            updateSearchSource()
            announce(getString(R.string.keytube_search_source_button, options[which]))
        }
    }

    private fun setCountry(code: String, name: String) {
        app.settings.radioCountry = code
        searchCountry = null
        updateSearchSource()
        announce(getString(R.string.radio_country_set, name))
        render(focusId = null)
    }

    // Navegação ------------------------------------------------------------------------------

    /**
     * Abre [folder] na lista, com o foco na primeira linha (a Pasta acima); [focus] é o item
     * da lista atual onde o foco volta ao sair dela.
     */
    private fun enter(folder: Folder, focus: String) {
        trail.enter(folder, focus)
        open(focus = 0, entering = true)
    }

    /** O Voltar e a Pasta acima: a lista anterior, com o foco no item de onde se saiu. */
    override fun onBack() {
        if (!trail.goUp()) return
        Cues.play(Cue.BACK)
        open(focus = 0, focusId = trail.returnRowId)
    }

    /** O nome de uma lista no caminho e na Pasta acima. */
    private fun folderName(folder: Folder): String =
        if (folder.kind == Kind.HOME) getString(R.string.list_root) else folder.title

    /**
     * Mostra a lista aberta. O foco vai para a linha [focusId] ou, sem ela, para [focus].
     * [entering] toca o som de pasta aberta quando a lista chega, como no Windows.
     */
    private fun open(focus: Int? = null, focusId: String? = null, entering: Boolean = false) {
        val folder = current
        request++
        entries = emptyList()
        offset = 0
        hasMore = false
        loading = false
        setCanGoBack(trail.canGoUp)
        setHeading(trail.path(::folderName))
        when (folder.kind) {
            Kind.HOME -> show(homeEntries(), focus, focusId, entering)
            Kind.FAVORITES -> show(app.radioFavorites.all().map(::StationEntry), focus, focusId, entering)
            Kind.RECENTS -> show(app.radioRecents.all().map(::StationEntry), focus, focusId, entering)
            Kind.COUNTRY -> show(countryEntries(folder), focus, focusId, entering)
            Kind.COUNTRIES, Kind.COUNTRY_STATES, Kind.LANGUAGES -> loadAll(focusId, entering)
            else -> loadPage(focusId, entering)
        }
    }

    private fun show(list: List<Entry>, focus: Int?, focusId: String?, entering: Boolean) {
        entries = list
        render(focusId = focusId, focusIndex = focus)
        if (entering) Cues.play(Cue.OPEN)
    }

    private fun folderEntry(kind: Kind, title: String, detail: String = "", code: String = "", name: String = "", variants: List<String> = emptyList()) =
        FolderEntry(Folder(kind, title, code, name, variants), detail)

    /** As pastas do início, na ordem do Windows; sem país, não há Rádios do seu país. */
    private fun homeEntries(): List<Entry> = buildList {
        val favorites = app.radioFavorites.all().size
        add(folderEntry(Kind.FAVORITES, getString(R.string.radio_favorites_folder), countText(favorites)))
        add(folderEntry(Kind.RECENTS, getString(R.string.radio_recents_folder)))
        val code = country()
        if (code.isNotEmpty()) {
            val name = countryName(code)
            add(folderEntry(Kind.COUNTRY, getString(R.string.radio_place_title, name), detail = name, code = code))
        }
        add(folderEntry(Kind.TOP_WORLD, getString(R.string.radio_top_world)))
        add(folderEntry(Kind.COUNTRIES, getString(R.string.radio_countries_folder)))
        add(folderEntry(Kind.TAGS, getString(R.string.radio_tags_folder)))
        add(folderEntry(Kind.LANGUAGES, getString(R.string.radio_languages_folder)))
    }

    private fun countryEntries(country: Folder): List<Entry> {
        val name = countryName(country.code)
        return listOf(
            folderEntry(Kind.COUNTRY_TOP, getString(R.string.radio_top_in, name), code = country.code, name = country.name),
            folderEntry(Kind.COUNTRY_STATES, getString(R.string.radio_states_title, name), code = country.code, name = country.name),
            folderEntry(Kind.COUNTRY_ALL, getString(R.string.radio_country_all_title, name), code = country.code, name = country.name),
        )
    }

    /** Como no Windows: "12 rádios", ou "cerca de" quando as grafias de um idioma se somam. */
    private fun countText(count: Int, estimate: Boolean = false): String = when {
        count <= 0 -> ""
        estimate -> getString(R.string.radio_count_estimate, count)
        else -> getString(R.string.radio_count_short, count)
    }

    // Carregar -------------------------------------------------------------------------------

    /** As listas que o diretório devolve inteiras: países, estados e idiomas. */
    private fun loadAll(focusId: String?, entering: Boolean) {
        val folder = current
        val id = request
        loading = true
        render(focusId = null)
        background(
            work = {
                when (folder.kind) {
                    // Em ordem alfabética pelo nome na língua do aparelho, que é o que a linha mostra.
                    Kind.COUNTRIES -> app.radioBrowser.countries()
                        .map { group -> countryName(group.code) to group }
                        .sortedWith(compareBy(java.text.Collator.getInstance()) { it.first })
                        .map { (name, group) ->
                            folderEntry(Kind.COUNTRY, getString(R.string.radio_place_title, name), countText(group.stationCount), group.code, group.name)
                        }
                    Kind.COUNTRY_STATES -> {
                        val directoryName = folder.name.ifEmpty { directoryCountryName(folder.code) }
                        if (directoryName.isEmpty()) emptyList()
                        else app.radioBrowser.states(directoryName).map { group ->
                            folderEntry(Kind.STATE, getString(R.string.radio_place_title, group.name), countText(group.stationCount), folder.code, group.name)
                        }
                    }
                    else -> RadioLanguages.group(app.radioBrowser.languages()).map { group ->
                        folderEntry(
                            Kind.LANGUAGE,
                            getString(R.string.radio_language_title, group.title),
                            countText(group.stationCount, group.isEstimate),
                            name = group.title,
                            variants = group.variants,
                        )
                    }
                }
            },
            onError = { failed(id) },
        ) { found ->
            if (id != request) return@background
            loading = false
            entries = found
            render(focusId = focusId, focusIndex = 0)
            if (entering) Cues.play(Cue.OPEN)
            announce(getString(R.string.radio_items_count, found.size))
        }
    }

    /** O nome do país como o diretório o escreve, para pedir os estados dele. */
    private fun directoryCountryName(code: String): String =
        app.radioBrowser.countries().firstOrNull { it.code == code }?.name.orEmpty()

    /** Uma página das listas de rádios (e dos gêneros, que vêm aos poucos). */
    private fun loadPage(focusId: String? = null, entering: Boolean = false) {
        val folder = current
        val id = request
        val start = offset
        val firstNew = entries.size
        loading = true
        // O som de mais itens só quando a lista cresce, não ao abrir a pasta.
        if (start > 0) Cues.play(Cue.LOADING)
        render(focusId = null)
        background(
            work = { fetch(folder, start) },
            onError = { failed(id) },
        ) { (found, more) ->
            if (id != request) return@background
            loading = false
            offset = start + RadioBrowserClient.PAGE_SIZE
            hasMore = more
            val known = entries.mapNotNull { (it as? StationEntry)?.station?.key }.toHashSet()
            entries = entries + found.filterNot { it is StationEntry && it.station.key in known }
            when {
                focusId != null -> render(focusId = focusId, focusIndex = 0)
                start == 0 -> render(focusId = null, focusIndex = 0)
                // O primeiro item novo; a Pasta acima, quando há, vem antes dos itens.
                else -> render(focusId = null, focusIndex = firstNew + rowOffset)
            }
            if (entering && start == 0) Cues.play(Cue.OPEN)
            val stations = found.count { it is StationEntry }
            announce(if (stations > 0 || found.isEmpty()) getString(R.string.radio_count, stations) else getString(R.string.radio_items_count, found.size))
        }
    }

    private fun failed(id: Int) {
        if (id != request) return
        loading = false
        render(focusId = null)
        announce(getString(R.string.radio_error))
    }

    @Throws(IOException::class)
    private fun fetch(folder: Folder, start: Int): Pair<List<Entry>, Boolean> {
        val client = app.radioBrowser
        val page: RadioPage = when (folder.kind) {
            Kind.TOP_WORLD -> client.searchStations(offset = start)
            Kind.COUNTRY_TOP -> client.searchStations(countryCode = folder.code, offset = start)
            Kind.COUNTRY_ALL -> client.searchStations(countryCode = folder.code, byName = true, offset = start)
            Kind.STATE -> client.searchStations(countryCode = folder.code, state = folder.name, offset = start)
            Kind.TAG -> client.searchStations(tag = folder.name, offset = start)
            Kind.SEARCH -> client.searchStations(name = folder.name, countryCode = folder.code, offset = start)
            Kind.LANGUAGE -> languagePage(folder.variants, start)
            Kind.TAGS -> {
                val groups: List<RadioGroup> = client.tags(start, RadioBrowserClient.PAGE_SIZE)
                val entries = groups.map { group ->
                    folderEntry(Kind.TAG, getString(R.string.radio_tag_title, group.name), countText(group.stationCount), name = group.name)
                }
                return entries to (groups.size >= RadioBrowserClient.PAGE_SIZE)
            }
            else -> RadioPage(emptyList(), false)
        }
        return page.stations.map(::StationEntry) to page.hasMore
    }

    /**
     * As rádios de todas as grafias de um idioma numa lista só: cada página pede a mesma
     * página de cada grafia e junta tudo das mais ouvidas para as menos.
     */
    private fun languagePage(variants: List<String>, start: Int): RadioPage {
        val pages = variants.map { app.radioBrowser.searchStations(language = it, offset = start) }
        val stations = pages.flatMap { it.stations }.distinctBy { it.key }.sortedByDescending { it.clicks }
        return RadioPage(stations, pages.any { it.hasMore })
    }

    // Busca ----------------------------------------------------------------------------------

    /** Um endereço colado toca direto; um nome busca no Onde buscar escolhido. */
    private fun search(text: String) {
        val query = text.trim()
        if (query.isEmpty()) return
        if (MediaTypes.isWebUrl(query)) {
            play(RadioStation(name = query, streamUrl = query))
            clearSearchText()
            return
        }
        val code = scopeCountry()
        // Ao sair da busca, o foco volta à linha em que estava (não à Pasta acima).
        val focusId = adapter.focusedRowId?.takeIf { id -> id != UP_ROW_ID && adapter.rows.any { it.id == id } }
            ?: adapter.rows.firstOrNull { it.id != UP_ROW_ID }?.id
        val results = Folder(Kind.SEARCH, getString(R.string.search_results_for, query), code, query)
        // Uma busca depois de outra fica no lugar dela, para o Voltar não passar pelas duas.
        if (current.kind != Kind.SEARCH) trail.enter(results, focusId) else trail.replace(results)
        open(focus = 0)
    }

    // Linhas ---------------------------------------------------------------------------------

    /** Quantas linhas vêm antes dos itens: a Pasta acima, dentro de uma lista. */
    private val rowOffset: Int get() = if (trail.canGoUp) 1 else 0

    private fun render(focusId: String?, focusIndex: Int? = null) {
        if (!isViewReady) return
        val rows = mutableListOf<Row>()
        trail.parent?.let { parent -> rows += upRow(folderName(parent)) { onBack() } }
        rows += entries.map(::rowFor)
        if (loading) {
            rows += Row(id = "more", title = getString(R.string.loading))
        } else if (hasMore) {
            rows += Row(
                id = "more",
                title = getString(R.string.keytube_load_more),
                clickLabel = getString(R.string.keytube_load_more),
                onClick = { loadPage() },
            )
        } else if (entries.isEmpty() && rows.isNotEmpty()) {
            // Uma lista vazia dentro de outra: o aviso vem depois da Pasta acima.
            rows += Row(id = "status", title = emptyText())
        }
        showRows(rows, emptyText(), indexOfRow(rows, focusId) ?: focusIndex)
    }

    private fun emptyText(): String = when {
        loading -> getString(R.string.loading)
        current.kind == Kind.FAVORITES -> getString(R.string.radio_favorites_empty)
        current.kind == Kind.RECENTS -> getString(R.string.radio_recents_empty)
        else -> getString(R.string.search_nothing_found)
    }

    private fun rowFor(entry: Entry): Row = when (entry) {
        is StationEntry -> stationRow(entry.station)
        is FolderEntry -> folderEntryRow(entry)
    }

    private fun folderEntryRow(entry: FolderEntry): Row {
        val folder = entry.folder
        val title = when (folder.kind) {
            // Na lista, o país, o estado, o gênero e o idioma aparecem só pelo nome; o título
            // completo ("Rádios de Brasil") fica para o cabeçalho da lista que eles abrem.
            Kind.COUNTRY -> if (current.kind == Kind.HOME) getString(R.string.radio_my_country_folder) else countryName(folder.code)
            Kind.STATE, Kind.TAG, Kind.LANGUAGE -> folder.name
            Kind.COUNTRY_TOP -> getString(R.string.radio_country_top)
            Kind.COUNTRY_STATES -> getString(R.string.radio_country_states)
            Kind.COUNTRY_ALL -> getString(R.string.radio_country_all)
            else -> folder.title
        }
        val actions = buildList {
            if (folder.kind == Kind.COUNTRY && current.kind == Kind.COUNTRIES && folder.code != country()) {
                val name = countryName(folder.code)
                add(RowAction(getString(R.string.radio_set_country, name)) { setCountry(folder.code, name) })
            }
        }
        return folderRow(id = folder.id, title = title, detail = entry.detail, actions = actions) { enter(folder, folder.id) }
    }

    private fun stationRow(station: RadioStation): Row {
        val favorite = app.radioFavorites.contains(station)
        val detail = buildList {
            if (station.country.isNotEmpty()) add(station.country)
            quality(station)?.let(::add)
            if (station.tags.isNotEmpty()) add(station.tags.take(3).joinToString(", "))
            if (favorite && current.kind != Kind.FAVORITES) add(getString(R.string.radio_is_favorite))
        }.joinToString(". ")
        val item = MediaItems.radio(station)
        val actions = buildList {
            // O Copiar link fica de fora: a rádio tem o Copiar o endereço do stream, com o nome do Windows.
            addAll(TrackActions.base(this@RadiosFragment, item, play = { play(station) }, extraInfo = details(station), copyLink = false))
            add(
                RowAction(getString(if (favorite) R.string.radio_remove_favorite else R.string.radio_add_favorite)) {
                    toggleFavorite(station)
                },
            )
            if (RadioSubmission.isHttpUrl(station.homepage)) {
                add(RowAction(getString(R.string.radio_open_site)) { openSite(station) })
            }
            add(RowAction(getString(R.string.radio_copy_stream)) { copyStream(station) })
            if (station.uuid.isNotEmpty()) add(RowAction(getString(R.string.radio_vote)) { vote(station) })
        }
        return Row(
            id = "station|${station.key}",
            title = station.name,
            detail = detail,
            clickLabel = getString(R.string.play),
            onClick = { play(station) },
            actions = actions,
        )
    }

    private fun quality(station: RadioStation): String? = when {
        station.codec.isEmpty() -> null
        station.bitrate > 0 -> "${station.codec} ${station.bitrate} kbps"
        else -> station.codec
    }

    /** O que Informações mostra de uma rádio, além do nome e do endereço, como os detalhes do Windows. */
    private fun details(station: RadioStation): List<String> = buildList {
        if (station.country.isNotEmpty()) add(getString(R.string.info_country, station.country))
        if (station.state.isNotEmpty()) add(getString(R.string.info_state, station.state))
        if (station.language.isNotEmpty()) add(getString(R.string.info_language, station.language))
        if (station.tags.isNotEmpty()) add(getString(R.string.info_tags, station.tags.joinToString(", ")))
        quality(station)?.let { add(getString(R.string.info_quality, it)) }
        if (station.clicks > 0) add(getString(R.string.info_listeners, station.clicks))
        if (station.homepage.isNotEmpty()) add(getString(R.string.info_site, station.homepage))
    }

    // Ações das rádios -------------------------------------------------------------------------

    private fun play(station: RadioStation) {
        main.hub.play(listOf(MediaItems.radio(station)))
        announce(getString(R.string.radio_tuning, station.name))
        app.radioRecents.remember(station)
        if (current.kind == Kind.RECENTS) {
            entries = app.radioRecents.all().map(::StationEntry)
            // A rádio tocada sobe para o topo das recentes; o foco vai junto com ela.
            render(focusId = "station|${station.key}", focusIndex = rowOffset)
        }
        background(work = { app.radioBrowser.countClick(station) }) { }
    }

    private fun toggleFavorite(station: RadioStation) {
        val rowId = "station|${station.key}"
        if (app.radioFavorites.contains(station)) {
            app.radioFavorites.remove(station)
            Cues.play(Cue.UNLIKE)
            announce(getString(R.string.radio_favorite_removed, station.name), AnnounceKind.CONFIRMATIONS)
        } else {
            app.radioFavorites.add(station)
            Cues.play(Cue.LIKE)
            announce(getString(R.string.radio_favorite_added, station.name), AnnounceKind.CONFIRMATIONS)
        }
        if (current.kind == Kind.FAVORITES) {
            val index = adapter.rows.indexOfFirst { it.id == rowId }.coerceAtLeast(0)
            entries = app.radioFavorites.all().map(::StationEntry)
            render(focusId = null, focusIndex = index)
        } else {
            render(focusId = rowId)
        }
    }

    private fun openSite(station: RadioStation) {
        // O endereço vem do diretório: só um site http(s) vai para o navegador.
        if (!RadioSubmission.isHttpUrl(station.homepage)) return
        try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(station.homepage.trim())).addCategory(Intent.CATEGORY_BROWSABLE))
            announce(getString(R.string.radio_opening_site, station.name))
        } catch (exc: ActivityNotFoundException) {
            announce(getString(R.string.radio_site_failed))
        }
    }

    private fun copyStream(station: RadioStation) {
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(station.name, station.streamUrl))
        announce(getString(R.string.radio_stream_copied), AnnounceKind.CONFIRMATIONS)
    }

    private fun vote(station: RadioStation) {
        background(
            work = { app.radioBrowser.vote(station) },
            onError = {
                Cues.play(Cue.FAILURE)
                announce(getString(R.string.radio_vote_failed), AnnounceKind.ERRORS)
            },
        ) { (accepted, detail) ->
            Cues.play(if (accepted) Cue.SUCCESS else Cue.FAILURE)
            announce(
                when {
                    accepted -> getString(R.string.radio_voted, station.name)
                    detail.isNotEmpty() -> getString(R.string.radio_vote_rejected, detail)
                    else -> getString(R.string.radio_vote_failed)
                },
                if (accepted) AnnounceKind.CONFIRMATIONS else AnnounceKind.ERRORS,
            )
        }
    }

    // Adicionar rádio --------------------------------------------------------------------------

    /** Como no Windows: nome e endereço de uma rádio fora do diretório, que vai para as favoritas. */
    private fun addManually() {
        val uri = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        Dialogs.askFields(
            requireContext(),
            getString(R.string.radio_add_manually),
            getString(R.string.radio_manual_intro),
            listOf(
                Dialogs.Field(getString(R.string.radio_manual_name)),
                Dialogs.Field(getString(R.string.radio_manual_url), inputType = uri),
            ),
        ) { (name, url) ->
            when {
                name.isEmpty() -> 0 to getString(R.string.radio_manual_name_missing)
                url.isEmpty() -> 1 to getString(R.string.radio_manual_url_missing)
                !MediaTypes.isWebUrl(url) -> 1 to getString(R.string.radio_address_invalid)
                else -> {
                    val station = RadioStation(name = name, streamUrl = url)
                    app.radioFavorites.add(station)
                    announce(getString(R.string.radio_manual_added, name))
                    if (current.kind == Kind.FAVORITES || current.kind == Kind.HOME) open(focusId = "station|${station.key}")
                    null
                }
            }
        }
    }

    /** O cadastro no diretório público, com os campos, a conferência e as mensagens do Windows. */
    private fun addToDirectory(initial: List<String> = emptyList()) {
        val uri = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        val caps = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
        fun start(index: Int) = initial.getOrNull(index).orEmpty()
        Dialogs.askFields(
            requireContext(),
            getString(R.string.radio_add_directory),
            getString(R.string.radio_directory_intro),
            listOf(
                Dialogs.Field(getString(R.string.radio_dir_name), getString(R.string.radio_dir_name_help, RadioSubmission.NAME_LIMIT), start(0)),
                Dialogs.Field(getString(R.string.radio_dir_url), getString(R.string.radio_dir_url_help), start(1), uri),
                Dialogs.Field(getString(R.string.radio_dir_country), getString(R.string.radio_dir_country_help), start(2).ifEmpty { country() }, caps),
                Dialogs.Field(getString(R.string.radio_dir_languages), getString(R.string.radio_dir_languages_help), start(3)),
                Dialogs.Field(getString(R.string.radio_tags_folder), getString(R.string.radio_dir_tags_help), start(4)),
                Dialogs.Field(getString(R.string.radio_dir_site), getString(R.string.radio_dir_url_help), start(5), uri),
                Dialogs.Field(getString(R.string.radio_dir_icon), getString(R.string.radio_dir_url_help), start(6), uri),
            ),
        ) { values ->
            val (name, url, countryCode, languages, tags, site, icon) = values
            when {
                name.isEmpty() -> 0 to getString(R.string.radio_dir_name_missing)
                name.length > RadioSubmission.NAME_LIMIT -> 0 to getString(R.string.radio_dir_name_long, RadioSubmission.NAME_LIMIT)
                url.isEmpty() -> 1 to getString(R.string.radio_dir_url_missing)
                !RadioSubmission.isHttpUrl(url) -> 1 to getString(R.string.radio_dir_url_invalid)
                countryCode.isNotEmpty() && (countryCode.length != 2 || !countryCode.all { it.isLetter() }) ->
                    2 to getString(R.string.radio_dir_country_invalid)
                site.isNotEmpty() && !RadioSubmission.isHttpUrl(site) -> 5 to getString(R.string.radio_dir_site_invalid)
                icon.isNotEmpty() && !RadioSubmission.isHttpUrl(icon) -> 6 to getString(R.string.radio_dir_icon_invalid)
                else -> {
                    val submission = RadioSubmission(
                        name = name,
                        url = url,
                        countryCode = countryCode.uppercase(Locale.ROOT),
                        languageCodes = RadioSubmission.commaList(languages).lowercase(Locale.ROOT),
                        tags = RadioSubmission.commaList(tags),
                        homepage = site,
                        favicon = icon,
                    )
                    confirmSubmission(submission, values)
                    null
                }
            }
        }
    }

    private operator fun <T> List<T>.component6(): T = this[5]
    private operator fun <T> List<T>.component7(): T = this[6]

    private fun confirmSubmission(submission: RadioSubmission, values: List<String>) {
        val lines = buildList {
            add(getString(R.string.radio_dir_preview_name, submission.name))
            add(getString(R.string.radio_dir_preview_url, submission.url))
            if (submission.countryCode.isNotEmpty()) add(getString(R.string.radio_dir_preview_country, submission.countryCode))
            if (submission.languageCodes.isNotEmpty()) add(getString(R.string.radio_dir_preview_languages, submission.languageCodes))
            if (submission.tags.isNotEmpty()) add(getString(R.string.info_tags, submission.tags))
            if (submission.homepage.isNotEmpty()) add(getString(R.string.info_site, submission.homepage))
            if (submission.favicon.isNotEmpty()) add(getString(R.string.radio_dir_preview_icon, submission.favicon))
            add("")
            add(getString(R.string.radio_dir_public))
        }
        com.google.android.material.dialog.MaterialAlertDialogBuilder(requireContext())
            .setTitle(R.string.radio_dir_confirm_title)
            .setMessage(lines.joinToString("\n"))
            .setPositiveButton(R.string.radio_dir_publish) { _, _ -> submit(submission) }
            // Voltar ao formulário com o que foi digitado, para corrigir.
            .setNeutralButton(R.string.radio_dir_edit) { _, _ -> addToDirectory(values) }
            .setNegativeButton(R.string.cancel, null)
            .show()
        Cues.play(Cue.QUESTION)
    }

    private fun submit(submission: RadioSubmission) {
        announce(getString(R.string.radio_dir_sending, submission.name))
        background(
            work = check@{
                // Primeiro confere se o endereço já está no diretório; sem essa conferência, nada é enviado.
                val existing = try {
                    app.radioBrowser.stationsByUrl(submission.url)
                } catch (exc: IOException) {
                    return@check Outcome.CheckFailed
                }
                existing.firstOrNull()?.let { return@check Outcome.Duplicate(it.name) }
                try {
                    val (accepted, detail) = app.radioBrowser.addStation(submission)
                    if (accepted) Outcome.Added else Outcome.Rejected(detail)
                } catch (exc: IOException) {
                    Outcome.Unknown
                }
            },
        ) { result ->
            announce(
                when (result) {
                    Outcome.CheckFailed -> getString(R.string.radio_dir_check_failed)
                    is Outcome.Duplicate -> if (result.name.isNotEmpty()) getString(R.string.radio_dir_duplicate, result.name) else getString(R.string.radio_dir_duplicate_plain)
                    Outcome.Added -> getString(R.string.radio_dir_added, submission.name)
                    is Outcome.Rejected -> if (result.detail.isNotEmpty()) getString(R.string.radio_dir_rejected, result.detail) else getString(R.string.radio_dir_rejected_plain)
                    Outcome.Unknown -> getString(R.string.radio_dir_unknown, submission.name)
                },
            )
        }
    }

    private sealed interface Outcome {
        data object CheckFailed : Outcome
        data class Duplicate(val name: String) : Outcome
        data object Added : Outcome
        data class Rejected(val detail: String) : Outcome
        data object Unknown : Outcome
    }
}
