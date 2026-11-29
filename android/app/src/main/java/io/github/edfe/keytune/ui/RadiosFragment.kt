package io.github.edfe.keytune.ui

import android.os.Bundle
import android.text.InputType
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.radio.RadioStation
import java.util.Locale

/**
 * As rádios online, do diretório aberto Radio Browser, organizadas como no KeyTune para
 * Windows: a busca no alto, e no início as pastas Rádios favoritas, Mais ouvidas do país
 * e Mais ouvidas no mundo. As pastas e a busca abrem na mesma lista, e o Voltar volta ao
 * início. País das rádios e Tocar endereço ficam no botão Ações.
 */
class RadiosFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_radios)

    private enum class Mode { ROOT, FAVORITES, TOP_COUNTRY, TOP_WORLD, SEARCH }

    private var mode = Mode.ROOT
    private var stations: List<RadioStation> = emptyList()
    private var query = ""
    private var request = 0

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.radio_country)) { chooseCountry() },
                ScreenAction(getString(R.string.radio_play_address)) { playAddress() },
            ),
        )
        enableSearch(getString(R.string.radio_search_hint)) { text -> search(text) }
        when (mode) {
            Mode.ROOT -> showRoot()
            Mode.FAVORITES -> showFavorites()
            Mode.TOP_COUNTRY -> showTop(country())
            Mode.TOP_WORLD -> showTop("")
            Mode.SEARCH -> search(query)
        }
    }

    private fun country(): String =
        app.settings.radioCountry?.takeIf { it.length == 2 } ?: Locale.getDefault().country.uppercase().takeIf { it.length == 2 }.orEmpty()

    private fun countryName(code: String): String =
        if (code.isEmpty()) getString(R.string.radio_all_countries)
        else try {
            Locale.Builder().setRegion(code).build().displayCountry.ifEmpty { code }
        } catch (exc: java.util.IllformedLocaleException) {
            code
        }

    /** As pastas do início, na ordem do Windows; sem país definido, fica só a do mundo. */
    private fun showRoot(focusIndex: Int? = null) {
        mode = Mode.ROOT
        request++
        stations = emptyList()
        setCanGoBack(false)
        setHeading(getString(R.string.list_root))
        val code = country()
        val rows = buildList {
            add(folderRow(Mode.FAVORITES, getString(R.string.radio_favorites_folder), getString(R.string.library_kind_folder)) { showFavorites() })
            if (code.isNotEmpty()) {
                add(folderRow(Mode.TOP_COUNTRY, getString(R.string.radio_top_in, countryName(code)), getString(R.string.library_kind_folder)) { showTop(code) })
            }
            add(folderRow(Mode.TOP_WORLD, getString(R.string.radio_top_world), getString(R.string.library_kind_folder)) { showTop("") })
        }
        showRows(rows, "", focusIndex)
    }

    private fun folderRow(target: Mode, title: String, detail: String, open: () -> Unit) = Row(
        id = target.name,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.open),
        onClick = open,
    )

    /** O Voltar sai da pasta ou da busca e volta ao início, com o foco na pasta de onde se saiu. */
    override fun onBack() {
        val from = mode
        showRoot()
        val index = adapter.rows.indexOfFirst { it.id == from.name }
        if (index >= 0) showRows(adapter.rows, "", focusIndex = index)
    }

    private fun showFavorites(focusIndex: Int? = null) {
        mode = Mode.FAVORITES
        request++
        setCanGoBack(true)
        stations = app.radioFavorites.all()
        setHeading(getString(R.string.radio_favorites_folder))
        showRows(stations.map(::rowFor), getString(R.string.radio_favorites_empty), focusIndex)
    }

    private fun showTop(code: String) {
        mode = if (code.isEmpty()) Mode.TOP_WORLD else Mode.TOP_COUNTRY
        setCanGoBack(true)
        setHeading(if (code.isEmpty()) getString(R.string.radio_top_world) else getString(R.string.radio_top_in, countryName(code)))
        load { app.radioBrowser.search("", code) }
    }

    private fun search(text: String) {
        val name = text.trim()
        if (name.isEmpty()) return
        mode = Mode.SEARCH
        query = name
        setCanGoBack(true)
        setHeading(getString(R.string.search_results_for, name))
        load { app.radioBrowser.search(name) }
    }

    private fun load(work: () -> List<RadioStation>) {
        val id = ++request
        showRows(emptyList(), getString(R.string.loading))
        background(
            work = work,
            onError = {
                if (id == request) {
                    showRows(emptyList(), getString(R.string.radio_error))
                    announce(getString(R.string.radio_error))
                }
            },
        ) { found ->
            if (id != request) return@background
            stations = found
            showRows(found.map(::rowFor), getString(R.string.search_nothing_found), focusIndex = 0)
            announce(getString(R.string.radio_count, found.size))
        }
    }

    private fun rowFor(station: RadioStation): Row {
        val favorite = app.radioFavorites.contains(station)
        val detail = buildList {
            if (station.country.isNotEmpty()) add(station.country)
            if (station.codec.isNotEmpty()) add(if (station.bitrate > 0) "${station.codec} ${station.bitrate} kbps" else station.codec)
            if (station.tags.isNotEmpty()) add(station.tags.take(3).joinToString(", "))
            if (favorite && mode != Mode.FAVORITES) add(getString(R.string.radio_is_favorite))
        }.joinToString(". ")
        return Row(
            id = station.key,
            title = station.name,
            detail = detail,
            clickLabel = getString(R.string.play),
            onClick = { play(station) },
            actions = listOf(
                if (favorite) {
                    RowAction(getString(R.string.radio_remove_favorite)) { toggleFavorite(station) }
                } else {
                    RowAction(getString(R.string.radio_add_favorite)) { toggleFavorite(station) }
                },
                RowAction(getString(R.string.add_to_queue)) {
                    main.hub.enqueue(listOf(MediaItems.radio(station)))
                    announce(getString(R.string.added_to_queue))
                },
            ),
        )
    }

    private fun play(station: RadioStation) {
        main.hub.play(listOf(MediaItems.radio(station)))
        announce(getString(R.string.radio_tuning, station.name))
        background(work = { app.radioBrowser.countClick(station) }) { }
    }

    private fun toggleFavorite(station: RadioStation) {
        val index = stations.indexOfFirst { it.key == station.key }
        if (app.radioFavorites.contains(station)) {
            app.radioFavorites.remove(station)
            announce(getString(R.string.radio_favorite_removed, station.name))
        } else {
            app.radioFavorites.add(station)
            announce(getString(R.string.radio_favorite_added, station.name))
        }
        if (mode == Mode.FAVORITES) {
            showFavorites(focusIndex = index.coerceAtLeast(0))
        } else {
            showRows(stations.map(::rowFor), getString(R.string.search_nothing_found), index.takeIf { it >= 0 })
        }
    }

    private fun chooseCountry() {
        Dialogs.askText(
            requireContext(),
            getString(R.string.radio_country),
            getString(R.string.radio_country_label),
            country(),
            InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS,
            allowEmpty = true,
        ) { text ->
            val code = text.trim().uppercase()
            if (code.isNotEmpty() && (code.length != 2 || !code.all { it in 'A'..'Z' })) {
                announce(getString(R.string.radio_country_invalid))
                return@askText
            }
            app.settings.radioCountry = code.ifEmpty { null }
            val chosen = country()
            if (chosen.isEmpty()) showRoot() else showTop(chosen)
        }
    }

    private fun playAddress() {
        Dialogs.askText(
            requireContext(),
            getString(R.string.radio_play_address),
            getString(R.string.radio_address_label),
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI,
        ) { text ->
            if (!MediaTypes.isWebUrl(text)) {
                announce(getString(R.string.radio_address_invalid))
                return@askText
            }
            main.hub.play(listOf(MediaItems.radio(RadioStation(name = text, streamUrl = text))))
            announce(getString(R.string.radio_tuning, text))
        }
    }
}
