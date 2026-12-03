package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDj
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.EffectiveAutoDj
import io.github.edfe.keytune.core.PlaylistAutoDj
import io.github.edfe.keytune.playback.PlaybackCommands

/**
 * O AutoDJ e o crossfade de uma playlist só, como o diálogo "AutoDJ desta playlist" do
 * Windows. Cada campo começa em "Seguir as preferências", que diz o valor de agora; só o que
 * for mudado aqui fica guardado na playlist, na mesma linha #KEYTUNE-AUTODJ do Windows.
 */
class PlaylistAutoDjFragment : ListScreen() {
    private val playlistId: String get() = requireArguments().getString(ARG_ID).orEmpty()

    override val screenTitle: String
        get() = getString(R.string.autodj_playlist_title, app.playlists.get(playlistId)?.name.orEmpty())

    /** Uma opção de um campo: o valor guardado (null segue as Preferências) e o nome dela. */
    private data class Option<T>(val value: T?, val label: String)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val playlist = app.playlists.get(playlistId)
        if (playlist == null) {
            setHeading("")
            showRows(emptyList(), getString(R.string.playlist_missing_file))
            return
        }
        setHeading(screenTitle)
        val own = PlaylistAutoDj.fromDirectives(playlist.directives)
        val preferences = app.settings.autoDj
        val rows = listOf(
            field("enabled", R.string.autodj_playlist_enabled, R.string.autodj_playlist_enabled_help, enabledOptions(preferences), own.enabled) {
                own.copy(enabled = it)
            },
            field("profile", R.string.autodj_playlist_profile, R.string.autodj_profile_help, profileOptions(preferences), own.profile) {
                own.copy(profile = it)
            },
            field("beats", R.string.autodj_playlist_beats, R.string.autodj_beats_help, beatOptions(preferences), own.beats) {
                own.copy(beats = it)
            },
            field("sounds", R.string.autodj_playlist_sounds, R.string.autodj_sounds_help, soundOptions(preferences), own.transitionSounds) {
                own.copy(transitionSounds = it)
            },
            field("crossfade", R.string.autodj_playlist_crossfade, R.string.autodj_playlist_crossfade_help, crossfadeOptions(preferences), own.crossfadeSeconds) {
                own.copy(crossfadeSeconds = it)
            },
        )
        showRows(rows, "", focusIndex)
    }

    private fun <T> field(
        id: String,
        title: Int,
        help: Int,
        options: List<Option<T>>,
        current: T?,
        change: (T?) -> PlaylistAutoDj,
    ): Row {
        val selected = options.indexOfFirst { it.value == current }.coerceAtLeast(0)
        return Row(
            id = id,
            title = getString(title),
            detail = getString(R.string.prefs_value_help, options[selected].label, getString(help)),
            clickLabel = getString(R.string.prefs_change),
            onClick = {
                Dialogs.choose(requireContext(), getString(title), options.map { it.label }, selected) { which ->
                    save(change(options[which].value), id)
                }
            },
        )
    }

    private fun save(settings: PlaylistAutoDj, rowId: String) {
        val playlist = app.playlists.get(playlistId) ?: return
        if (!app.playlists.save(playlist.copy(directives = settings.applyTo(playlist.directives)))) {
            announce(getString(R.string.playlist_save_error))
            return
        }
        sendCommand(PlaybackCommands.AUTODJ_REFRESH)
        refresh(focusIndex = FIELDS.indexOf(rowId).takeIf { it >= 0 })
    }

    private fun follow(current: String) = getString(R.string.autodj_follow_preferences, current)

    private fun enabledOptions(preferences: EffectiveAutoDj) = listOf(
        Option<Boolean>(null, follow(getString(if (preferences.enabled) R.string.autodj_state_on else R.string.autodj_state_off))),
        Option(true, getString(R.string.autodj_on)),
        Option(false, getString(R.string.autodj_off)),
    )

    private fun profileOptions(preferences: EffectiveAutoDj): List<Option<String>> =
        listOf(Option<String>(null, follow(AutoDjLabels.profile(requireContext(), preferences.profile)))) +
            AutoDj.PROFILES.map { Option(it, AutoDjLabels.profile(requireContext(), it)) }

    private fun beatOptions(preferences: EffectiveAutoDj): List<Option<Int>> =
        listOf(Option<Int>(null, follow(AutoDjLabels.beats(requireContext(), preferences.beats)))) +
            AutoDj.BEAT_COUNTS.map { Option(it, AutoDjLabels.beats(requireContext(), it)) }

    private fun soundOptions(preferences: EffectiveAutoDj) = listOf(
        Option<Boolean>(null, follow(getString(if (preferences.transitionSounds) R.string.autodj_sounds_state_on else R.string.autodj_sounds_state_off))),
        Option(true, getString(R.string.autodj_sounds_on)),
        Option(false, getString(R.string.autodj_sounds_off)),
    )

    private fun crossfadeOptions(preferences: EffectiveAutoDj): List<Option<Int>> {
        val current = if (preferences.crossfadeSeconds == 0) getString(R.string.autodj_state_off) else crossfadeLabel(preferences.crossfadeSeconds)
        return listOf(Option<Int>(null, follow(current))) + (0..CrossfadeCurve.MAX_SECONDS).map { Option(it, crossfadeLabel(it)) }
    }

    private fun crossfadeLabel(seconds: Int): String =
        when (seconds) {
            0 -> getString(R.string.autodj_off)
            1 -> getString(R.string.autodj_one_second)
            else -> getString(R.string.seconds, seconds)
        }

    companion object {
        private const val ARG_ID = "playlist_id"
        private val FIELDS = listOf("enabled", "profile", "beats", "sounds", "crossfade")

        fun create(id: String) = PlaylistAutoDjFragment().apply { arguments = bundleOf(ARG_ID to id) }
    }
}
