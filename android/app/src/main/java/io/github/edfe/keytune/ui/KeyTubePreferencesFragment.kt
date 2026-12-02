package io.github.edfe.keytune.ui

import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AudioLanguage
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.ContentLocale
import io.github.edfe.keytune.keytube.SponsorBlockSegments
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SponsorBlockLabels
import java.text.Collator
import java.util.Locale

/**
 * Preferências, KeyTube, como a guia KeyTube das Preferências do Windows: a reprodução, a
 * conta, o idioma e a região do conteúdo, o áudio dos vídeos dublados e o SponsorBlock.
 */
class KeyTubePreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    /** Como a guia KeyTube das Preferências do Windows, com os mesmos grupos. */
    override fun rows(): List<Row> {
        val settings = app.settings
        val enabled = settings.sponsorBlockEnabled
        val categories = settings.sponsorBlockCategories
        return buildList {
            add(heading("keytube_playback_heading", getString(R.string.settings_playback)))
            add(
                switchRow("keytube_autoplay", getString(R.string.prefs_keytube_autoplay), getString(R.string.prefs_keytube_autoplay_help), settings.keyTubeAutoplayRelated) { checked ->
                    settings.keyTubeAutoplayRelated = checked
                },
            )
            add(
                switchRow("youtube_history", getString(R.string.prefs_youtube_history), getString(R.string.prefs_youtube_history_help), settings.youTubeSaveHistory) { checked ->
                    settings.youTubeSaveHistory = checked
                },
            )
            add(heading("youtube_heading", getString(R.string.prefs_youtube_account)))
            add(
                Row(
                    id = "keytube_notify",
                    title = getString(R.string.prefs_keytube_notify),
                    detail = getString(R.string.prefs_value_help, notifyLabel(settings.keyTubeNotificationMinutes), getString(R.string.prefs_keytube_notify_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseNotificationInterval,
                ),
            )
            // Na ordem do Windows: idioma, região e, por último, o áudio dos vídeos dublados.
            add(heading("keytube_locale_heading", getString(R.string.prefs_keytube_locale)))
            add(
                Row(
                    id = "keytube_language",
                    title = getString(R.string.prefs_keytube_language),
                    detail = getString(R.string.prefs_value_help, languageLabel(settings.keyTubeContentLanguage), getString(R.string.prefs_keytube_language_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseContentLanguage,
                ),
            )
            add(
                Row(
                    id = "keytube_region",
                    title = getString(R.string.prefs_keytube_region),
                    detail = getString(R.string.prefs_value_help, regionLabel(settings.keyTubeContentRegion), getString(R.string.prefs_keytube_region_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseContentRegion,
                ),
            )
            add(
                Row(
                    id = "youtube_audio_language",
                    title = getString(R.string.yt_audio_language),
                    detail = getString(R.string.prefs_value_help, audioLanguageLabel(settings.youTubeAudioLanguage), getString(R.string.yt_audio_language_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseAudioLanguage,
                ),
            )
            add(heading("sb_heading", getString(R.string.sb_title)))
            add(
                // O modo, a contribuição e as categorias só valem com o SponsorBlock ligado.
                switchRow("sb_enabled", getString(R.string.prefs_sb_enabled), getString(R.string.prefs_sb_enabled_help), enabled, rebuild = true) { checked ->
                    settings.sponsorBlockEnabled = checked
                    sendCommand(PlaybackCommands.SB_REFRESH)
                },
            )
            if (enabled) {
                add(
                    Row(
                        id = "sb_mode",
                        title = getString(R.string.prefs_sb_mode),
                        detail = getString(R.string.prefs_value_help, modeLabel(settings.sponsorBlockMode), getString(R.string.prefs_sb_mode_help)),
                        clickLabel = getString(R.string.prefs_change),
                        onClick = ::chooseSponsorBlockMode,
                    ),
                )
                add(
                    switchRow("sb_contribute", getString(R.string.prefs_sb_contribute), getString(R.string.prefs_sb_contribute_help), settings.sponsorBlockContribute) { checked ->
                        settings.sponsorBlockContribute = checked
                    },
                )
                add(heading("sb_categories_heading", getString(R.string.prefs_sb_categories)))
                SponsorBlockSegments.CATEGORIES.forEach { category ->
                    add(
                        switchRow("sb_category_$category", SponsorBlockLabels.category(requireContext(), category), "", category in categories) { checked ->
                            val now = settings.sponsorBlockCategories.toMutableSet()
                            if (checked) now += category else now -= category
                            settings.sponsorBlockCategories = now.toList()
                            sendCommand(PlaybackCommands.SB_REFRESH)
                        },
                    )
                }
            }
        }
    }

    /** As escolhas do "Áudio dos vídeos dublados", na ordem do Windows. */
    private fun audioLanguageChoices(): List<Pair<String, String>> =
        listOf(
            AudioLanguage.DEFAULT to getString(R.string.yt_audio_language_default),
            AudioLanguage.ORIGINAL to getString(R.string.yt_audio_language_original),
        ) + AudioLanguage.LANGUAGES

    private fun audioLanguageLabel(value: String): String =
        audioLanguageChoices().firstOrNull { it.first == value }?.second ?: getString(R.string.yt_audio_language_default)

    private fun chooseAudioLanguage() {
        val settings = app.settings
        val choices = audioLanguageChoices()
        Dialogs.choose(
            requireContext(),
            getString(R.string.yt_audio_language),
            choices.map { it.second },
            choices.indexOfFirst { it.first == settings.youTubeAudioLanguage },
        ) { which ->
            settings.youTubeAudioLanguage = choices[which].first
            refresh()
            announce(getString(R.string.yt_audio_language_set, choices[which].second))
        }
    }

    private fun notifyLabel(minutes: Int): String =
        if (minutes <= 0) getString(R.string.prefs_keytube_notify_never) else getString(R.string.prefs_keytube_notify_every, minutes)

    private fun chooseNotificationInterval() {
        val settings = app.settings
        val choices = Settings.KEYTUBE_NOTIFY_CHOICES
        Dialogs.choose(requireContext(), getString(R.string.prefs_keytube_notify), choices.map(::notifyLabel), choices.indexOf(settings.keyTubeNotificationMinutes)) { which ->
            settings.keyTubeNotificationMinutes = choices[which]
            sendCommand(PlaybackCommands.YT_NOTIFY_REFRESH)
            // No Android 13 ou mais novo, a notificação do aviso pede permissão; sem ela, fica só o aviso falado.
            if (choices[which] > 0 && android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU &&
                requireContext().checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED
            ) {
                requireActivity().requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), NOTIFICATION_PERMISSION_REQUEST)
            }
            refresh()
        }
    }

    private fun languageLabel(code: String): String =
        ContentLocale.LANGUAGES.firstOrNull { it.first == code }?.second ?: getString(R.string.prefs_keytube_language_app)

    private fun chooseContentLanguage() {
        val settings = app.settings
        val codes = listOf("") + ContentLocale.LANGUAGES.map { it.first }
        Dialogs.choose(requireContext(), getString(R.string.prefs_keytube_language), codes.map(::languageLabel), codes.indexOf(settings.keyTubeContentLanguage).coerceAtLeast(0)) { which ->
            settings.keyTubeContentLanguage = codes[which]
            ContentLocale.configure(settings.keyTubeContentLanguage, settings.keyTubeContentRegion)
            refresh()
        }
    }

    private fun regionLabel(code: String): String =
        if (code.isEmpty()) getString(R.string.prefs_keytube_region_auto) else Locale("", code).displayCountry.ifEmpty { code }

    /** Os países do Em alta, como no Windows, em ordem alfabética, com Automática primeiro. */
    private fun chooseContentRegion() {
        val settings = app.settings
        val collator = Collator.getInstance()
        val countries = KeyTubeFragment.CHART_CONTINENTS.flatMap { it.second }.distinct()
            .sortedWith { a, b -> collator.compare(regionLabel(a), regionLabel(b)) }
        val codes = listOf("") + countries
        Dialogs.choose(requireContext(), getString(R.string.prefs_keytube_region), codes.map(::regionLabel), codes.indexOf(settings.keyTubeContentRegion).coerceAtLeast(0)) { which ->
            settings.keyTubeContentRegion = codes[which]
            ContentLocale.configure(settings.keyTubeContentLanguage, settings.keyTubeContentRegion)
            refresh()
        }
    }

    private fun modeLabel(mode: String): String = getString(
        if (mode == SponsorBlockSegments.MODE_NOTIFY) R.string.prefs_sb_mode_notify else R.string.prefs_sb_mode_skip,
    )

    private fun chooseSponsorBlockMode() {
        val settings = app.settings
        val modes = SponsorBlockSegments.MODES
        Dialogs.choose(requireContext(), getString(R.string.prefs_sb_mode), modes.map(::modeLabel), modes.indexOf(settings.sponsorBlockMode)) { which ->
            settings.sponsorBlockMode = modes[which]
            sendCommand(PlaybackCommands.SB_REFRESH)
            refresh()
        }
    }

    private companion object {
        const val NOTIFICATION_PERMISSION_REQUEST = 4202
    }
}
