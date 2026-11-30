package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.UpdateChannels
import io.github.edfe.keytune.playback.PlaybackCommands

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
            else -> categoryRows()
        }
        showRows(rows, "")
    }

    private fun categoryRows(): List<Row> = listOf(
        categoryRow(GENERAL, getString(R.string.prefs_general), getString(R.string.prefs_general_detail)),
        categoryRow(PLAYBACK, getString(R.string.settings_playback), getString(R.string.prefs_playback_detail)),
        Row(
            id = "library",
            title = getString(R.string.prefs_library),
            detail = getString(R.string.prefs_library_detail),
            clickLabel = getString(R.string.open),
            onClick = { main.push(LibraryPreferencesFragment()) },
        ),
        Row(
            id = "audio",
            title = getString(R.string.prefs_audio),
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

    private fun playbackRows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("playback_heading", getString(R.string.settings_playback)),
            switchRow("skip_silence", getString(R.string.skip_silence), "", settings.skipSilence) { checked ->
                settings.skipSilence = checked
                sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to checked))
            },
            switchRow("resume", getString(R.string.settings_resume), getString(R.string.settings_resume_help), settings.resumeLongMedia) { checked ->
                settings.resumeLongMedia = checked
            },
            Row(
                id = "clear_resume",
                title = getString(R.string.settings_clear_resume),
                onClick = ::clearResume,
            ),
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
        )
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
        Dialogs.choose(requireContext(), getString(R.string.settings_crossfade_title), seconds.map { it.toString() }, settings.crossfadeSeconds) { which ->
            settings.crossfadeSeconds = seconds[which]
            refresh()
        }
    }

    private fun clearResume() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.settings_clear_resume),
            getString(R.string.settings_clear_resume_message),
            getString(R.string.settings_clear_resume_confirm),
        ) {
            app.resume.clear()
            announce(getString(R.string.settings_resume_cleared))
        }
    }

    // --- Geral -----------------------------------------------------------------

    private fun generalRows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("updates_heading", getString(R.string.update_group)),
            Row(
                id = "update_channel",
                title = getString(R.string.update_channel),
                detail = getString(R.string.prefs_value_help, channelLabel(settings.updateChannel), getString(R.string.update_channel_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseChannel,
            ),
            Row(
                id = "check_updates",
                title = getString(R.string.update_check),
                onClick = { main.updates.check(manual = true) },
            ),
            heading("about_heading", getString(R.string.settings_about)),
            Row(id = "version", title = getString(R.string.settings_version, BuildConfig.VERSION_NAME)),
        )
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
        const val GENERAL = "general"
        const val PLAYBACK = "playback"
        private val STEPS = listOf(5, 10, 15, 30, 60)

        /** Uma categoria aberta direto, como a Reprodução a partir do player. */
        fun newInstance(category: String? = null) = PreferencesFragment().apply {
            if (category != null) arguments = bundleOf(ARG_CATEGORY to category)
        }
    }
}
