package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.core.view.ViewCompat
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.databinding.FragmentSettingsBinding
import io.github.edfe.keytune.playback.PlaybackCommands

/** Os ajustes do app, com chaves e botões comuns. */
class SettingsFragment : Fragment(R.layout.fragment_settings), Titled {
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private val main: MainActivity get() = requireActivity() as MainActivity

    override val screenTitle: String get() = getString(R.string.settings_title)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        val binding = FragmentSettingsBinding.bind(view)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        ViewCompat.setAccessibilityHeading(binding.playbackHeading, true)
        ViewCompat.setAccessibilityHeading(binding.transitionHeading, true)
        ViewCompat.setAccessibilityHeading(binding.aboutHeading, true)
        val settings = app.settings

        binding.skipSilence.isChecked = settings.skipSilence
        binding.skipSilence.setOnCheckedChangeListener { _, checked ->
            settings.skipSilence = checked
            sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to checked))
        }

        binding.resume.isChecked = settings.resumeLongMedia
        binding.resume.setOnCheckedChangeListener { _, checked -> settings.resumeLongMedia = checked }

        fun showStep() {
            binding.seekStep.text = getString(R.string.settings_seek_step, settings.seekStepSeconds)
        }
        showStep()
        binding.seekStep.setOnClickListener {
            val labels = STEPS.map { getString(R.string.seconds, it) }
            Dialogs.choose(requireContext(), getString(R.string.settings_seek_step_title), labels, STEPS.indexOf(settings.seekStepSeconds)) { which ->
                settings.seekStepSeconds = STEPS[which]
                showStep()
            }
        }

        fun showCrossfade() {
            binding.crossfade.text = getString(R.string.settings_crossfade, settings.crossfadeSeconds)
        }
        showCrossfade()
        binding.crossfade.setOnClickListener {
            val seconds = (0..CrossfadeCurve.MAX_SECONDS).toList()
            Dialogs.choose(requireContext(), getString(R.string.settings_crossfade_title), seconds.map { it.toString() }, settings.crossfadeSeconds) { which ->
                settings.crossfadeSeconds = seconds[which]
                showCrossfade()
            }
        }

        binding.crossfadeManual.isChecked = settings.crossfadeOnManualChange
        binding.crossfadeManual.setOnCheckedChangeListener { _, checked -> settings.crossfadeOnManualChange = checked }

        binding.clearResume.setOnClickListener {
            Dialogs.confirm(
                requireContext(),
                getString(R.string.settings_clear_resume),
                getString(R.string.settings_clear_resume_message),
                getString(R.string.settings_clear_resume_confirm),
            ) {
                app.resume.clear()
                main.announce(getString(R.string.settings_resume_cleared))
            }
        }

        binding.version.text = getString(R.string.settings_version, BuildConfig.VERSION_NAME)
    }

    private companion object {
        val STEPS = listOf(5, 10, 15, 30, 60)
    }
}
