package io.github.edfe.keytune.ui

import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDj
import io.github.edfe.keytune.playback.PlaybackCommands

/** Preferências, AutoDJ, como o grupo AutoDJ das Preferências do Windows. */
class AutoDjPreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.prefs_autodj)

    /**
     * Como o grupo AutoDJ das Preferências do Windows; cada playlist pode mudar tudo isso. O
     * perfil, as batidas e os efeitos só aparecem com o AutoDJ ligado, como o Windows os
     * desativa com ele desligado.
     */
    override fun rows(): List<Row> {
        val settings = app.settings
        val enabled = switchRow("autodj_enabled", getString(R.string.autodj_enabled), getString(R.string.autodj_enabled_help), settings.autoDjEnabled, rebuild = true) { checked ->
            settings.autoDjEnabled = checked
            refreshAutoDj()
        }
        if (!settings.autoDjEnabled) return listOf(enabled)
        return listOf(
            enabled,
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
}
