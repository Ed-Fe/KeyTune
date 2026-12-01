package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AudioLanguage
import io.github.edfe.keytune.core.AutoDj
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.UpdateChannels
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.ContentLocale
import io.github.edfe.keytune.keytube.SponsorBlockSegments
import java.text.Collator
import java.util.Locale
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SponsorBlockLabels

/**
 * As preferências do app, por categorias, como as abas das Preferências do Windows: a
 * primeira tela lista as categorias, e cada uma abre a própria lista por cima, que o Voltar
 * fecha. Tudo são linhas comuns, iguais às das outras telas: uma chave diz Ligado ou
 * Desligado, uma escolha mostra o valor atual no detalhe e abre a lista de opções.
 */
class PreferencesFragment : ListScreen() {
    private val category: String? get() = arguments?.getString(ARG_CATEGORY)

    override val screenTitle: String
        get() = when (category) {
            GENERAL -> getString(R.string.prefs_general)
            PLAYBACK -> getString(R.string.settings_playback)
            AUTODJ -> getString(R.string.prefs_autodj)
            KEYTUBE -> getString(R.string.keytube_title)
            else -> getString(R.string.settings_title)
        }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    private fun refresh() {
        if (!isViewReady) return
        val rows = when (category) {
            GENERAL -> generalRows()
            PLAYBACK -> playbackRows()
            AUTODJ -> autoDjRows()
            KEYTUBE -> keyTubeRows()
            else -> categoryRows()
        }
        showRows(rows, "")
    }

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
        categoryRow(AUTODJ, getString(R.string.prefs_autodj), getString(R.string.prefs_autodj_detail)),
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

    // --- Reprodução ------------------------------------------------------------

    /** Como a aba Reprodução do Windows. Pular silêncio fica nos efeitos do equalizador, e a retomada, na Biblioteca. */
    private fun playbackRows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("transition_heading", getString(R.string.settings_transition)),
            Row(
                id = "seek_step",
                title = getString(R.string.settings_seek_step_title),
                detail = getString(R.string.seconds, settings.seekStepSeconds),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseSeekStep,
            ),
            Row(
                id = "crossfade",
                title = getString(R.string.settings_crossfade_title),
                detail = crossfadeDetail(),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseCrossfade,
            ),
            switchRow(
                "crossfade_manual",
                getString(R.string.settings_crossfade_manual),
                getString(R.string.settings_crossfade_manual_help),
                settings.crossfadeOnManualChange,
            ) { checked -> settings.crossfadeOnManualChange = checked },
            // A Reprodução automática do Windows, com o mesmo nome do Mais opções: desligada, o que você escolhe toca e para.
            switchRow("autoplay_next", getString(R.string.autoplay_next_title), getString(R.string.autoplay_next_help), settings.autoplayNext) { checked ->
                settings.autoplayNext = checked
                sendCommand(PlaybackCommands.SET_AUTOPLAY_NEXT, bundleOf(PlaybackCommands.ARG_ENABLED to checked))
            },
            heading("video_heading", getString(R.string.prefs_video_heading)),
            switchRow("show_video", getString(R.string.prefs_show_video), getString(R.string.prefs_show_video_help), settings.showVideo) { checked ->
                settings.showVideo = checked
            },
            heading("subtitles_heading", getString(R.string.prefs_subtitles_heading)),
            switchRow("read_subtitles", getString(R.string.prefs_read_subtitles), getString(R.string.prefs_read_subtitles_help), settings.readSubtitles) { checked ->
                settings.readSubtitles = checked
            },
        )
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

    private fun crossfadeDetail(): String {
        val seconds = app.settings.crossfadeSeconds
        val help = getString(R.string.settings_crossfade_help)
        return if (seconds == 0) getString(R.string.prefs_crossfade_off, help) else getString(R.string.prefs_seconds_help, seconds, help)
    }

    private fun chooseSeekStep() {
        val settings = app.settings
        val labels = STEPS.map { getString(R.string.seconds, it) }
        Dialogs.choose(requireContext(), getString(R.string.settings_seek_step_title), labels, STEPS.indexOf(settings.seekStepSeconds)) { which ->
            settings.seekStepSeconds = STEPS[which]
            refresh()
        }
    }

    private fun chooseCrossfade() {
        val settings = app.settings
        val seconds = (0..CrossfadeCurve.MAX_SECONDS).toList()
        val labels = seconds.map { if (it == 0) getString(R.string.prefs_off) else if (it == 1) getString(R.string.one_second) else getString(R.string.seconds, it) }
        Dialogs.choose(requireContext(), getString(R.string.settings_crossfade_title), labels, settings.crossfadeSeconds) { which ->
            settings.crossfadeSeconds = seconds[which]
            refresh()
        }
    }

    // --- AutoDJ ----------------------------------------------------------------

    /** Como o grupo AutoDJ das Preferências do Windows; cada playlist pode mudar tudo isso. */
    private fun autoDjRows(): List<Row> {
        val settings = app.settings
        return listOf(
            switchRow("autodj_enabled", getString(R.string.autodj_enabled), getString(R.string.autodj_enabled_help), settings.autoDjEnabled) { checked ->
                settings.autoDjEnabled = checked
                refreshAutoDj()
            },
            Row(
                id = "autodj_profile",
                title = getString(R.string.autodj_profile),
                detail = getString(R.string.prefs_value_help, AutoDjLabels.profile(requireContext(), settings.autoDjProfile), getString(R.string.autodj_profile_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseAutoDjProfile,
            ),
            Row(
                id = "autodj_beats",
                title = getString(R.string.autodj_beats),
                detail = getString(R.string.prefs_value_help, AutoDjLabels.beats(requireContext(), settings.autoDjBeats), getString(R.string.autodj_beats_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseAutoDjBeats,
            ),
            switchRow(
                "autodj_sounds",
                getString(R.string.autodj_sounds),
                getString(R.string.autodj_sounds_help),
                settings.autoDjTransitionSounds,
            ) { checked ->
                settings.autoDjTransitionSounds = checked
                refreshAutoDj()
            },
        )
    }

    private fun chooseAutoDjProfile() {
        val settings = app.settings
        val profiles = AutoDj.PROFILES
        Dialogs.choose(
            requireContext(),
            getString(R.string.autodj_profile),
            profiles.map { AutoDjLabels.profile(requireContext(), it) },
            profiles.indexOf(settings.autoDjProfile),
        ) { which ->
            settings.autoDjProfile = profiles[which]
            refreshAutoDj()
            refresh()
        }
    }

    private fun chooseAutoDjBeats() {
        val settings = app.settings
        val counts = AutoDj.BEAT_COUNTS
        Dialogs.choose(
            requireContext(),
            getString(R.string.autodj_beats),
            counts.map { AutoDjLabels.beats(requireContext(), it) },
            counts.indexOf(settings.autoDjBeats),
        ) { which ->
            settings.autoDjBeats = counts[which]
            refreshAutoDj()
            refresh()
        }
    }

    /** O player refaz a próxima transição com os ajustes novos. */
    private fun refreshAutoDj() = sendCommand(PlaybackCommands.AUTODJ_REFRESH)

    // --- KeyTube ---------------------------------------------------------------

    /** Como a guia KeyTube das Preferências do Windows, com os mesmos grupos. */
    private fun keyTubeRows(): List<Row> {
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
            add(heading("keytube_locale_heading", getString(R.string.prefs_keytube_locale)))
            add(
                Row(
                    id = "youtube_audio_language",
                    title = getString(R.string.yt_audio_language),
                    detail = getString(R.string.prefs_value_help, audioLanguageLabel(settings.youTubeAudioLanguage), getString(R.string.yt_audio_language_help)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = ::chooseAudioLanguage,
                ),
            )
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
            add(heading("sb_heading", getString(R.string.sb_title)))
            add(
                switchRow("sb_enabled", getString(R.string.prefs_sb_enabled), getString(R.string.prefs_sb_enabled_help), enabled) { checked ->
                    settings.sponsorBlockEnabled = checked
                    sendCommand(PlaybackCommands.SB_REFRESH)
                    // O modo, a contribuição e as categorias só valem com o SponsorBlock ligado.
                    refresh()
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

    // --- Geral -----------------------------------------------------------------

    /** Como a aba Geral do Windows: o que acontece ao abrir o app, o idioma, as atualizações e a versão. */
    private fun generalRows(): List<Row> {
        val settings = app.settings
        return buildList {
            add(heading("startup_heading", getString(R.string.prefs_startup_heading)))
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

    // --- Linhas ----------------------------------------------------------------

    private fun heading(id: String, title: String) = Row(id = id, title = title, heading = true)

    /** Uma chave: o toque alterna, e a linha troca sozinha para o TalkBack ler o estado novo. */
    private fun switchRow(id: String, title: String, detail: String, checked: Boolean, onChange: (Boolean) -> Unit): Row = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            val now = !checked
            onChange(now)
            replaceRow(switchRow(id, title, detail, now, onChange))
        },
    )

    companion object {
        private const val ARG_CATEGORY = "category"
        private const val NOTIFICATION_PERMISSION_REQUEST = 4202
        const val GENERAL = "general"
        const val PLAYBACK = "playback"
        const val AUTODJ = "autodj"
        const val KEYTUBE = "keytube"
        private val STEPS = listOf(5, 10, 15, 30, 60)

        /** Settings.ACTION_APP_LOCALE_SETTINGS, do Android 13. */
        private const val ACTION_APP_LOCALE_SETTINGS = "android.settings.APP_LOCALE_SETTINGS"

        /** Uma categoria aberta direto, como a Reprodução a partir do player. */
        fun newInstance(category: String? = null) = PreferencesFragment().apply {
            if (category != null) arguments = bundleOf(ARG_CATEGORY to category)
        }
    }
}
