package io.github.edfe.keytune.ui

import android.os.Bundle
import android.speech.tts.Voice
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.TrackAnnouncer

/**
 * Preferências, Acessibilidade (os avisos falados e os sons de aviso) e Preferências,
 * Reprodução, Locutor, como a aba Acessibilidade e o grupo Locutor do Windows. Cada aviso e
 * cada som é uma chave; ligar um som toca ele, para se ouvir o que se ligou.
 */
class AccessibilityPreferencesFragment : ListScreen() {
    private val section: String get() = arguments?.getString(ARG_SECTION) ?: ACCESSIBILITY
    private var announcer: TrackAnnouncer? = null
    private var voices: List<Voice>? = null

    override val screenTitle: String
        get() = getString(if (section == ANNOUNCER) R.string.announcer_group else R.string.prefs_accessibility)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    override fun onDestroyView() {
        announcer?.release()
        announcer = null
        super.onDestroyView()
    }

    private fun refresh() {
        if (!isViewReady) return
        showRows(if (section == ANNOUNCER) announcerRows() else accessibilityRows(), "")
    }

    // --- Acessibilidade --------------------------------------------------------

    private fun accessibilityRows(): List<Row> {
        val settings = app.settings
        val rows = mutableListOf(
            heading("reader_heading", getString(R.string.a11y_reader_group)),
            switchRow(
                "announcements",
                getString(R.string.a11y_announcements_enabled),
                getString(R.string.a11y_announcements_enabled_help),
                settings.announcementsEnabled,
            ) { checked -> settings.announcementsEnabled = checked },
            heading("kinds_heading", getString(R.string.a11y_announcements_list)),
        )
        for (kind in AnnounceKind.CATEGORIES) {
            rows += switchRow("kind_${kind.key}", kindLabel(kind), "", kind.key !in settings.disabledAnnouncements) { checked ->
                settings.disabledAnnouncements = if (checked) settings.disabledAnnouncements - kind.key else settings.disabledAnnouncements + kind.key
            }
        }
        rows += heading("sounds_heading", getString(R.string.cues_group))
        rows += switchRow("sounds", getString(R.string.cues_enabled), getString(R.string.cues_enabled_help), settings.soundsEnabled) { checked ->
            settings.soundsEnabled = checked
        }
        rows += soundVolumeRow()
        rows += heading("cue_list_heading", getString(R.string.cues_list))
        for (cue in Cue.entries) rows += cueRow(cue)
        return rows
    }

    private fun soundVolumeRow(): Row {
        val volume = app.settings.soundVolume
        return Row(
            id = "sound_volume",
            title = getString(R.string.cues_volume),
            detail = getString(R.string.cues_volume_help),
            slider = RowSlider(
                steps = VOLUME_STEPS - 1,
                value = (volume / VOLUME_STEP - 1).coerceIn(0, VOLUME_STEPS - 1),
                state = getString(R.string.a11y_volume_value, volume),
            ) { progress ->
                app.settings.soundVolume = (progress + 1) * VOLUME_STEP
                Cues.preview(requireContext(), Cue.QUEUE_ADDED)
                replaceRow(soundVolumeRow())
            },
        )
    }

    /** Um som: a chave liga e desliga; ao ligar, ele toca. "Ouvir o som" toca a qualquer hora. */
    private fun cueRow(cue: Cue): Row {
        val on = cue.key !in app.settings.disabledSounds
        return Row(
            id = "cue_${cue.key}",
            title = cueLabel(cue),
            clickLabel = getString(R.string.prefs_switch),
            checked = on,
            actions = listOf(RowAction(getString(R.string.cues_play)) { Cues.preview(requireContext(), cue) }),
            onClick = {
                val settings = app.settings
                settings.disabledSounds = if (on) settings.disabledSounds + cue.key else settings.disabledSounds - cue.key
                if (!on) Cues.preview(requireContext(), cue)
                replaceRow(cueRow(cue))
            },
        )
    }

    private fun kindLabel(kind: AnnounceKind): String = getString(
        when (kind) {
            AnnounceKind.GENERAL, AnnounceKind.PLAYBACK -> R.string.a11y_kind_playback
            AnnounceKind.TRACK -> R.string.a11y_kind_track
            AnnounceKind.SPEED -> R.string.a11y_kind_speed
            AnnounceKind.MODES -> R.string.a11y_kind_modes
            AnnounceKind.PROGRESS -> R.string.a11y_kind_progress
            AnnounceKind.CONFIRMATIONS -> R.string.a11y_kind_confirmations
            AnnounceKind.ERRORS -> R.string.a11y_kind_errors
            AnnounceKind.CHAPTER -> R.string.a11y_kind_chapters
            AnnounceKind.CHAT_MESSAGES -> R.string.a11y_kind_chat_messages
            AnnounceKind.CHAT_STATUS -> R.string.a11y_kind_chat_status
            AnnounceKind.YT_NOTIFICATIONS -> R.string.a11y_kind_notifications
            AnnounceKind.DOWNLOAD -> R.string.a11y_kind_downloads
            AnnounceKind.TIMER -> R.string.a11y_kind_timer
        },
    )

    private fun cueLabel(cue: Cue): String = getString(
        when (cue) {
            Cue.CHAT_MESSAGE -> R.string.cue_chat_message
            Cue.CHAT_MENTION -> R.string.cue_chat_mention
            Cue.CHAT_PAID -> R.string.cue_chat_paid
            Cue.CHAT_SENT -> R.string.cue_chat_sent
            Cue.CHAT_ENDED -> R.string.cue_chat_ended
            Cue.NOTIFICATION -> R.string.cue_notification
            Cue.LIKE -> R.string.cue_like
            Cue.UNLIKE -> R.string.cue_unlike
            Cue.SUCCESS -> R.string.cue_success
            Cue.FAILURE -> R.string.cue_failure
            Cue.LIST_EDGE -> R.string.cue_list_edge
            Cue.QUEUE_ADDED -> R.string.cue_queue_added
            Cue.QUEUE_REMOVED -> R.string.cue_queue_removed
            Cue.SEGMENT_SKIPPED -> R.string.cue_segment_skipped
            Cue.DOWNLOAD_DONE -> R.string.cue_download_done
            Cue.TIMER_WARNING -> R.string.cue_timer_warning
        },
    )

    // --- Locutor ---------------------------------------------------------------

    private fun announcerRows(): List<Row> {
        val settings = app.settings
        return listOf(
            heading("announcer_heading", getString(R.string.announcer_group)),
            switchRow(
                "announcer_enabled",
                getString(R.string.announcer_enabled),
                getString(R.string.announcer_enabled_help),
                settings.announcerEnabled,
            ) { checked -> settings.announcerEnabled = checked },
            voiceRow(),
            rateRow(),
            speechVolumeRow(),
            Row(
                id = "announcer_preview",
                title = getString(R.string.announcer_preview),
                onClick = { speaker().preview() },
            ),
        )
    }

    private fun speaker(): TrackAnnouncer = announcer ?: TrackAnnouncer(requireContext(), app.settings).also { announcer = it }

    private fun voiceRow(): Row = Row(
        id = "announcer_voice",
        title = getString(R.string.announcer_voice),
        detail = getString(R.string.prefs_value_help, voiceLabel(app.settings.announcerVoice), getString(R.string.announcer_voice_help)),
        clickLabel = getString(R.string.prefs_change),
        onClick = ::chooseVoice,
    )

    private fun voiceLabel(name: String): String {
        if (name.isEmpty()) return getString(R.string.announcer_voice_automatic)
        val voice = voices?.firstOrNull { it.name == name } ?: return name
        return voiceLabel(voice)
    }

    private fun voiceLabel(voice: Voice): String = getString(R.string.announcer_voice_item, voice.locale.displayName, voice.name)

    /** Abre a lista das vozes do sistema; a primeira é a automática, que segue o idioma do app. */
    private fun chooseVoice() {
        announce(getString(R.string.loading), AnnounceKind.PROGRESS)
        speaker().loadVoices { found ->
            if (!isViewReady) return@loadVoices
            voices = found
            val current = app.settings.announcerVoice
            val labels = listOf(getString(R.string.announcer_voice_automatic)) + found.map { voiceLabel(it) }
            val checked = if (current.isEmpty()) 0 else found.indexOfFirst { it.name == current }.let { if (it < 0) 0 else it + 1 }
            Dialogs.choose(requireContext(), getString(R.string.announcer_voice), labels, checked) { which ->
                app.settings.announcerVoice = if (which == 0) "" else found[which - 1].name
                replaceRow(voiceRow())
            }
        }
    }

    private fun rateRow(): Row {
        val rate = app.settings.announcerRate
        return Row(
            id = "announcer_rate",
            title = getString(R.string.announcer_rate),
            detail = getString(R.string.announcer_rate_help),
            slider = RowSlider(
                steps = AnnouncerPhrases.RATE_MAX - AnnouncerPhrases.RATE_MIN,
                value = rate - AnnouncerPhrases.RATE_MIN,
                state = rate.toString(),
            ) { progress ->
                app.settings.announcerRate = progress + AnnouncerPhrases.RATE_MIN
                replaceRow(rateRow())
            },
        )
    }

    private fun speechVolumeRow(): Row {
        val volume = app.settings.announcerVolume
        return Row(
            id = "announcer_volume",
            title = getString(R.string.announcer_volume),
            detail = getString(R.string.announcer_volume_help),
            slider = RowSlider(
                steps = VOLUME_STEPS - 1,
                value = (volume / VOLUME_STEP - 1).coerceIn(0, VOLUME_STEPS - 1),
                state = getString(R.string.a11y_volume_value, volume),
            ) { progress ->
                app.settings.announcerVolume = (progress + 1) * VOLUME_STEP
                replaceRow(speechVolumeRow())
            },
        )
    }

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
        private const val ARG_SECTION = "section"
        private const val ACCESSIBILITY = "accessibility"
        private const val ANNOUNCER = "announcer"

        /** Os volumes vão de 10 em 10, de 10 a 100. */
        private const val VOLUME_STEP = 10
        private const val VOLUME_STEPS = 10

        /** Preferências, Acessibilidade: os avisos falados e os sons de aviso. */
        fun accessibility() = AccessibilityPreferencesFragment()

        /** Preferências, Reprodução, Locutor. */
        fun announcer() = AccessibilityPreferencesFragment().apply { arguments = bundleOf(ARG_SECTION to ANNOUNCER) }
    }
}
