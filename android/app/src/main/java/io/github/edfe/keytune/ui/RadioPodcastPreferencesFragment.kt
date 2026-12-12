package io.github.edfe.keytune.ui

import io.github.edfe.keytune.R

/** Preferências, Rádios e podcasts: os países dos dois catálogos, como no Windows. */
class RadioPodcastPreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.prefs_radio_podcasts)

    override fun rows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("radio_heading", getString(R.string.prefs_radio_heading)),
            Row(
                id = "radio_country",
                title = getString(R.string.prefs_radio_country),
                detail = getString(R.string.prefs_value_help, radioCountryLabel(settings.radioCountry.orEmpty()), getString(R.string.prefs_radio_country_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseRadioCountry,
            ),
            heading("podcast_heading", getString(R.string.tab_podcasts)),
            Row(
                id = "podcast_country",
                title = getString(R.string.prefs_podcast_country),
                detail = getString(R.string.prefs_value_help, podcastCountryLabel(settings.podcastCountry), getString(R.string.prefs_podcast_country_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::choosePodcastCountry,
            ),
        )
    }

    /** Vazio (ou um código que não é de país) segue o aparelho, como o "Automático" do Windows. */
    private fun radioCountryLabel(code: String): String =
        if (code.length == 2) ContentRegions.name(code) else getString(R.string.prefs_radio_country_auto)

    /** A lista curta do Windows; um país escolhido na aba Rádios, fora dela, também aparece. */
    private fun chooseRadioCountry() {
        val settings = app.settings
        val saved = settings.radioCountry?.takeIf { it.length == 2 }.orEmpty()
        val regions = ContentRegions.sortedCodes()
        val codes = listOf("") + (if (saved.isEmpty() || saved in regions) regions else regions + saved)
        Dialogs.choose(requireContext(), getString(R.string.prefs_radio_country), codes.map(::radioCountryLabel), codes.indexOf(saved).coerceAtLeast(0)) { which ->
            settings.radioCountry = codes[which]
            refresh()
        }
    }

    private fun podcastCountryLabel(code: String): String {
        if (code.isNotEmpty()) return ContentRegions.name(code)
        val radio = app.settings.effectiveRadioCountry()
        return if (radio.isEmpty()) getString(R.string.prefs_podcast_country_follow)
        else getString(R.string.prefs_podcast_country_follow_named, ContentRegions.name(radio))
    }

    private fun choosePodcastCountry() {
        val settings = app.settings
        val codes = listOf("") + ContentRegions.sortedCodes()
        Dialogs.choose(requireContext(), getString(R.string.prefs_podcast_country), codes.map(::podcastCountryLabel), codes.indexOf(settings.podcastCountry).coerceAtLeast(0)) { which ->
            settings.podcastCountry = codes[which]
            refresh()
        }
    }
}
