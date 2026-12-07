package io.github.edfe.keytune.ui

import io.github.edfe.keytune.R
import io.github.edfe.keytune.plugins.ui.PortablePluginsFragment

/**
 * As preferências do app, por categorias, como as abas das Preferências do Windows: a
 * primeira tela lista as categorias, e cada uma abre a própria tela por cima, que o Voltar
 * fecha. Cada categoria é uma tela própria ([GeneralPreferencesFragment],
 * [PlaybackPreferencesFragment], [AccessibilityPreferencesFragment],
 * [LibraryPreferencesFragment], [KeyTubePreferencesFragment],
 * [RadioPodcastPreferencesFragment] e [AutoDjPreferencesFragment]).
 */
class PreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.settings_title)

    override fun rows(): List<Row> = categoryRows()

    /** Na ordem das abas das Preferências do Windows; o equalizador e os atalhos vêm por último. */
    private fun categoryRows(): List<Row> = listOf(
        categoryRow(GENERAL, getString(R.string.prefs_general), getString(R.string.prefs_general_detail)),
        categoryRow(PLAYBACK, getString(R.string.settings_playback), getString(R.string.prefs_playback_detail)),
        Row(
            id = "accessibility",
            title = getString(R.string.prefs_accessibility),
            detail = getString(R.string.prefs_accessibility_detail),
            clickLabel = getString(R.string.open),
            onClick = { main.push(AccessibilityPreferencesFragment.accessibility()) },
        ),
        Row(
            id = "library",
            title = getString(R.string.prefs_library),
            detail = getString(R.string.prefs_library_detail),
            clickLabel = getString(R.string.open),
            onClick = { main.push(LibraryPreferencesFragment()) },
        ),
        categoryRow(KEYTUBE, getString(R.string.keytube_title), getString(R.string.prefs_keytube_detail)),
        categoryRow(RADIO_PODCASTS, getString(R.string.prefs_radio_podcasts), getString(R.string.prefs_radio_podcasts_detail)),
        categoryRow(AUTODJ, getString(R.string.prefs_autodj), getString(R.string.prefs_autodj_detail)),
        categoryRow(PLUGINS, getString(R.string.portable_plugins_title), getString(R.string.portable_plugins_preferences_detail)),
        Row(
            id = "audio",
            title = getString(R.string.equalizer_title),
            detail = getString(R.string.prefs_audio_detail),
            clickLabel = getString(R.string.open),
            onClick = { main.openEqualizer() },
        ),
        Row(
            id = "shortcuts",
            title = getString(R.string.shortcuts_title),
            detail = getString(R.string.prefs_shortcuts_detail),
            clickLabel = getString(R.string.open),
            onClick = { main.push(ShortcutsFragment()) },
        ),
    )

    private fun categoryRow(id: String, title: String, detail: String) = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.open),
        onClick = { main.push(newInstance(id)) },
    )

    companion object {
        const val GENERAL = "general"
        const val PLAYBACK = "playback"
        const val AUTODJ = "autodj"
        const val PLUGINS = "plugins"
        const val KEYTUBE = "keytube"
        const val RADIO_PODCASTS = "radio_podcasts"

        /**
         * A lista das categorias, ou uma categoria aberta direto, como a Reprodução a partir do
         * player. Só a lista é um [PreferencesFragment]; cada categoria tem a sua tela.
         */
        fun newInstance(category: String? = null): ListScreen = when (category) {
            GENERAL -> GeneralPreferencesFragment()
            PLAYBACK -> PlaybackPreferencesFragment()
            AUTODJ -> AutoDjPreferencesFragment()
            PLUGINS -> PortablePluginsFragment()
            KEYTUBE -> KeyTubePreferencesFragment()
            RADIO_PODCASTS -> RadioPodcastPreferencesFragment()
            else -> PreferencesFragment()
        }
    }
}
