package io.github.edfe.keytune.ui

import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.StartScreens
import io.github.edfe.keytune.core.UpdateChannels

/** Preferências, Geral, como a aba Geral do Windows: a abertura do app, o idioma, as atualizações e a versão. */
class GeneralPreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.prefs_general)

    /** Como a aba Geral do Windows: o que acontece ao abrir o app, o idioma, as atualizações e a versão. */
    override fun rows(): List<Row> {
        val settings = app.settings
        return buildList {
            add(heading("startup_heading", getString(R.string.prefs_startup_heading)))
            add(
                Row(
                    id = "start_screen",
                    title = getString(R.string.prefs_start_screen),
                    detail = getString(R.string.prefs_value_help, startScreenLabel(settings.startScreen), getString(R.string.prefs_start_screen_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseStartScreen,
                ),
            )
            add(
                switchRow("restore_queue", getString(R.string.settings_restore_queue), getString(R.string.settings_restore_queue_help), settings.restoreQueue) { checked ->
                    settings.restoreQueue = checked
                },
            )
            // O Android 13 ou mais novo escolhe o idioma de cada app nas configurações do sistema.
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU) {
                add(heading("language_heading", getString(R.string.prefs_language_heading)))
                add(
                    Row(
                        id = "app_language",
                        title = getString(R.string.prefs_app_language),
                        detail = getString(R.string.prefs_value_help, currentLanguageLabel(), getString(R.string.prefs_app_language_help)),
                        clickLabel = getString(R.string.open),
                        onClick = ::openLanguageSettings,
                    ),
                )
            }
            add(heading("updates_heading", getString(R.string.update_group)))
            add(
                Row(
                    id = "update_channel",
                    title = getString(R.string.update_channel),
                    detail = getString(R.string.prefs_value_help, channelLabel(settings.updateChannel), getString(R.string.update_channel_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseChannel,
                ),
            )
            add(
                Row(
                    id = "check_updates",
                    title = getString(R.string.update_check),
                    clickLabel = getString(R.string.update_check),
                    onClick = { main.updates.check(manual = true) },
                ),
            )
            add(heading("about_heading", getString(R.string.settings_about)))
            add(
                Row(
                    id = "manual",
                    title = getString(R.string.about_manual),
                    detail = getString(R.string.about_manual_help),
                    clickLabel = getString(R.string.open),
                    onClick = { main.push(AboutFragment.manual()) },
                ),
            )
            add(
                Row(
                    id = "changelog",
                    title = getString(R.string.about_changelog),
                    detail = getString(R.string.about_changelog_help),
                    clickLabel = getString(R.string.open),
                    onClick = { main.push(AboutFragment.changelog()) },
                ),
            )
            add(
                Row(
                    id = "diagnostics",
                    title = getString(R.string.about_diagnostics),
                    detail = getString(R.string.about_diagnostics_help),
                    clickLabel = getString(R.string.open),
                    onClick = { main.push(DiagnosticsFragment()) },
                ),
            )
            add(
                Row(
                    id = "credits",
                    title = getString(R.string.about_credits),
                    detail = getString(R.string.about_credits_help),
                    clickLabel = getString(R.string.open),
                    onClick = { main.push(AboutFragment.credits()) },
                ),
            )
            add(Row(id = "version", title = getString(R.string.settings_version, BuildConfig.VERSION_NAME)))
        }
    }

    private fun startScreenLabel(choice: String): String = getString(
        when (choice) {
            StartScreens.PLAYLISTS -> R.string.tab_playlists
            StartScreens.RADIOS -> R.string.tab_radios
            StartScreens.PODCASTS -> R.string.tab_podcasts
            StartScreens.PLUGINS -> R.string.portable_plugins_title
            StartScreens.KEYTUBE -> R.string.keytube_title
            StartScreens.LAST -> R.string.prefs_start_last
            else -> R.string.tab_library
        },
    )

    private fun chooseStartScreen() {
        val settings = app.settings
        val choices = StartScreens.CHOICES
        Dialogs.choose(requireContext(), getString(R.string.prefs_start_screen), choices.map(::startScreenLabel), choices.indexOf(settings.startScreen)) { which ->
            settings.startScreen = choices[which]
            refresh()
        }
    }

    private fun currentLanguageLabel(): String {
        val locale = resources.configuration.locales[0]
        return locale.getDisplayName(locale).replaceFirstChar { if (it.isLowerCase()) it.titlecase(locale) else it.toString() }
    }

    private fun openLanguageSettings() {
        val intent = android.content.Intent(ACTION_APP_LOCALE_SETTINGS)
            .setData(android.net.Uri.fromParts("package", requireContext().packageName, null))
        runCatching { startActivity(intent) }.onFailure { announce(getString(R.string.prefs_app_language_unavailable)) }
    }

    private fun chooseChannel() {
        val settings = app.settings
        val channels = UpdateChannels.CHANNELS
        Dialogs.choose(
            requireContext(),
            getString(R.string.update_channel),
            channels.map(::channelLabel),
            channels.indexOf(settings.updateChannel),
        ) { which ->
            val chosen = channels[which]
            if (chosen == UpdateChannels.ALPHA && settings.updateChannel != UpdateChannels.ALPHA) {
                // Como no Windows: passar para o alfa pede confirmação, voltar ao estável não.
                Dialogs.confirm(
                    requireContext(),
                    getString(R.string.update_channel),
                    getString(R.string.update_alpha_confirm),
                    getString(R.string.update_switch_to_alpha),
                ) {
                    settings.updateChannel = chosen
                    refresh()
                    announce(getString(R.string.update_channel_button, channelLabel(chosen)))
                }
            } else {
                settings.updateChannel = chosen
                refresh()
            }
        }
    }

    private fun channelLabel(channel: String): String = getString(
        if (channel == UpdateChannels.ALPHA) R.string.update_channel_alpha else R.string.update_channel_stable,
    )

    private companion object {
        /** Settings.ACTION_APP_LOCALE_SETTINGS, do Android 13. */
        const val ACTION_APP_LOCALE_SETTINGS = "android.settings.APP_LOCALE_SETTINGS"
    }
}
