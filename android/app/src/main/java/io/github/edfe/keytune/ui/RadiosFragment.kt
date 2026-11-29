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
 * As rádios online, do diretório aberto Radio Browser (o mesmo do KeyTune para
 * Windows): favoritas, mais ouvidas no país, busca pelo nome e um endereço colado.
 */
class RadiosFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_radios)

    private enum class Mode { FAVORITES, TOP, SEARCH }

    private var mode = Mode.FAVORITES
    private var stations: List<RadioStation> = emptyList()
    private var query = ""
    private var request = 0

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.radio_favorites)) { showFavorites() },
                ScreenAction(getString(R.string.radio_top)) { showTop() },
                ScreenAction(getString(R.string.radio_country)) { chooseCountry() },
                ScreenAction(getString(R.string.radio_play_address)) { playAddress() },
            ),
        )
        enableSearch(getString(R.string.radio_search_hint)) { text -> search(text) }
        when (mode) {
            Mode.FAVORITES -> showFavorites()
            Mode.TOP -> showTop()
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

    private fun showFavorites(focusIndex: Int? = null) {
        mode = Mode.FAVORITES
        request++
        stations = app.radioFavorites.all()
        setHeading(getString(R.string.radio_favorites))
        showRows(stations.map(::rowFor), getString(R.string.radio_favorites_empty), focusIndex)
    }

    private fun showTop() {
        mode = Mode.TOP
        val code = country()
        setHeading(getString(R.string.radio_top_in, countryName(code)))
        load { app.radioBrowser.search("", code) }
    }

    private fun search(text: String) {
        val name = text.trim()
        if (name.isEmpty()) {
            showFavorites()
            return
        }
        mode = Mode.SEARCH
        query = name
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
            showTop()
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
