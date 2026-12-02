package io.github.edfe.keytune.ui

import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.repeatLabel

/**
 * Preferências, Reprodução, como a aba Reprodução do Windows: a transição entre faixas
 * (passo de busca, crossfade, reprodução automática), as listas novas, o vídeo e as legendas.
 */
class PlaybackPreferencesFragment : PreferencesCategoryFragment() {
    override val screenTitle: String get() = getString(R.string.settings_playback)

    /** Como a aba Reprodução do Windows. Pular silêncio fica nos efeitos do equalizador, e a retomada, na Biblioteca. */
    override fun rows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("transition_heading", getString(R.string.settings_transition)),
            Row(
                id = "seek_step",
                title = getString(R.string.settings_seek_step_title),
                detail = secondsLabel(settings.seekStepSeconds),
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
            // As "Playlists novas" do Windows: aqui, as listas que não são playlists salvas.
            heading("new_lists_heading", getString(R.string.prefs_new_lists_heading)),
            switchRow("shuffle_new_lists", getString(R.string.prefs_shuffle_new_lists), getString(R.string.prefs_shuffle_new_lists_help), settings.shuffleNewLists) { checked ->
                settings.shuffleNewLists = checked
            },
            Row(
                id = "repeat_new_lists",
                title = getString(R.string.prefs_repeat_new_lists),
                detail = getString(R.string.prefs_value_help, getString(repeatLabel(settings.repeatNewLists)), getString(R.string.prefs_repeat_new_lists_help)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseRepeatNewLists,
            ),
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

    private fun crossfadeDetail(): String {
        val seconds = app.settings.crossfadeSeconds
        val help = getString(R.string.settings_crossfade_help)
        return if (seconds == 0) getString(R.string.prefs_crossfade_off, help) else getString(R.string.prefs_seconds_help, seconds, help)
    }

    private fun secondsLabel(seconds: Int): String =
        if (seconds == 1) getString(R.string.one_second) else getString(R.string.seconds, seconds)

    /** De 1 a 120 segundos, como no Windows; um valor guardado fora da lista também aparece. */
    private fun chooseSeekStep() {
        val settings = app.settings
        val steps = (Settings.SEEK_STEP_CHOICES + settings.seekStepSeconds).distinct().sorted()
        Dialogs.choose(requireContext(), getString(R.string.settings_seek_step_title), steps.map(::secondsLabel), steps.indexOf(settings.seekStepSeconds)) { which ->
            settings.seekStepSeconds = steps[which]
            refresh()
        }
    }

    /** Os quatro modos de repetição, na ordem da tecla R, como a "Repetição padrão" do Windows. */
    private fun chooseRepeatNewLists() {
        val settings = app.settings
        val modes = RepeatModes.ORDER
        Dialogs.choose(requireContext(), getString(R.string.prefs_repeat_new_lists), modes.map { getString(repeatLabel(it)) }, modes.indexOf(settings.repeatNewLists)) { which ->
            settings.repeatNewLists = modes[which]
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
}
