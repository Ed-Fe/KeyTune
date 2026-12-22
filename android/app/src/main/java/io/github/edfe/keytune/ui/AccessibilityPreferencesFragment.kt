package io.github.edfe.keytune.ui

import android.net.Uri
import android.os.Bundle
import android.speech.tts.Voice
import android.view.View
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.playback.CustomCueSounds
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.TrackAnnouncer

/**
 * Preferências, Acessibilidade, como a aba Acessibilidade do Windows: os avisos falados, os
 * sons de aviso e o Locutor, cada um na sua tela. Cada aviso e cada som é uma chave; ligar
 * um som toca ele, para se ouvir o que se ligou.
 */
class AccessibilityPreferencesFragment : ListScreen() {
    private val section: String get() = arguments?.getString(ARG_SECTION) ?: ACCESSIBILITY
    private var announcer: TrackAnnouncer? = null
    private var voices: List<Voice>? = null

    /** O som para o qual o seletor de arquivos foi aberto; sobrevive à volta do seletor. */
    private var choosingCue: String? = null
    private val pickSound = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        val cue = Cue.entries.firstOrNull { it.key == choosingCue }
        choosingCue = null
        if (uri != null && cue != null) useSoundFile(cue, uri)
    }

    override val screenTitle: String
        get() = getString(
            when (section) {
                SPEECH -> R.string.a11y_speech
                SOUNDS -> R.string.cues_group
                ANNOUNCER -> R.string.announcer_group
                else -> R.string.prefs_accessibility
            },
        )

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        choosingCue = savedInstanceState?.getString(STATE_CHOOSING)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        choosingCue?.let { outState.putString(STATE_CHOOSING, it) }
    }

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
        val rows = when (section) {
            SPEECH -> speechRows()
            SOUNDS -> soundRows()
            ANNOUNCER -> announcerRows()
            else -> accessibilityRows()
        }
        showRows(rows, "")
    }

    // --- Acessibilidade --------------------------------------------------------

    /** As três partes, cada uma na sua tela, como os grupos da aba Acessibilidade do Windows. */
    private fun accessibilityRows(): List<Row> = listOf(
        sectionRow(SPEECH, getString(R.string.a11y_speech), getString(R.string.a11y_speech_detail)),
        sectionRow(SOUNDS, getString(R.string.cues_group), getString(R.string.cues_group_detail)),
        sectionRow(ANNOUNCER, getString(R.string.announcer_group), getString(R.string.announcer_group_detail)),
    )

    private fun sectionRow(id: String, title: String, detail: String) = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.open),
        onClick = { main.push(newSection(id)) },
    )

    /** Os avisos falados: a chave geral e, com ela ligada, a chave de cada aviso. */
    private fun speechRows(): List<Row> {
        val settings = app.settings
        val rows = mutableListOf(
            switchRow(
                "announcements",
                getString(R.string.a11y_announcements_enabled),
                getString(R.string.a11y_announcements_enabled_help),
                settings.announcementsEnabled,
                rebuild = true,
            ) { checked -> settings.announcementsEnabled = checked },
        )
        if (!settings.announcementsEnabled) return rows
        rows += heading("kinds_heading", getString(R.string.a11y_announcements_list))
        for (kind in AnnounceKind.CATEGORIES) {
            rows += switchRow("kind_${kind.key}", kindLabel(kind), "", kind.key !in settings.disabledAnnouncements) { checked ->
                settings.disabledAnnouncements = if (checked) settings.disabledAnnouncements - kind.key else settings.disabledAnnouncements + kind.key
            }
        }
        return rows
    }

    /** Os sons de aviso: a chave geral e, com ela ligada, o volume e a chave de cada som. */
    private fun soundRows(): List<Row> {
        val settings = app.settings
        val rows = mutableListOf(
            switchRow("sounds", getString(R.string.cues_enabled), getString(R.string.cues_enabled_help), settings.soundsEnabled, rebuild = true) { checked ->
                settings.soundsEnabled = checked
            },
        )
        if (!settings.soundsEnabled) return rows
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

    /**
     * Um som: a chave liga e desliga; ao ligar, ele toca. "Ouvir o som" toca a qualquer hora, e
     * as outras ações trocam o som por um arquivo do aparelho ou voltam ao original, como no Windows.
     */
    private fun cueRow(cue: Cue): Row {
        val on = cue.key !in app.settings.disabledSounds
        val custom = app.settings.customSound(cue) != null
        val actions = mutableListOf(
            RowAction(getString(R.string.cues_play)) { Cues.preview(requireContext(), cue) },
            RowAction(getString(R.string.cues_choose_file)) { chooseSoundFile(cue) },
        )
        if (custom) actions += RowAction(getString(R.string.cues_reset_file)) { resetSoundFile(cue) }
        return Row(
            id = "cue_${cue.key}",
            title = if (custom) getString(R.string.cues_custom_label, cueLabel(cue)) else cueLabel(cue),
            clickLabel = getString(R.string.prefs_switch),
            checked = on,
            actions = actions,
            onClick = {
                val settings = app.settings
                settings.disabledSounds = if (on) settings.disabledSounds + cue.key else settings.disabledSounds - cue.key
                if (!on) Cues.preview(requireContext(), cue)
                replaceRow(cueRow(cue))
            },
        )
    }

    private fun chooseSoundFile(cue: Cue) {
        choosingCue = cue.key
        try {
            pickSound.launch(arrayOf("audio/*"))
        } catch (exc: android.content.ActivityNotFoundException) {
            choosingCue = null
            announce(getString(R.string.cues_file_not_found), AnnounceKind.ERRORS)
        }
    }

    private fun useSoundFile(cue: Cue, uri: Uri) {
        val context = requireContext().applicationContext
        background(
            work = { CustomCueSounds.importFile(context, cue, uri) },
            onError = { exc ->
                val reason = (exc as? CustomCueSounds.Problem)?.reason ?: CustomCueSounds.NOT_AUDIO
                announce(
                    when (reason) {
                        CustomCueSounds.NOT_FOUND -> getString(R.string.cues_file_not_found)
                        CustomCueSounds.TOO_LONG -> getString(R.string.cues_file_too_long, CustomCueSounds.MAX_SECONDS)
                        else -> getString(R.string.cues_file_not_audio)
                    },
                    AnnounceKind.ERRORS,
                )
            },
        ) {
            if (isViewReady) replaceRow(cueRow(cue))
            Cues.preview(context, cue)
            announce(getString(R.string.cues_file_chosen), AnnounceKind.CONFIRMATIONS)
        }
    }

    private fun resetSoundFile(cue: Cue) {
        if (!CustomCueSounds.reset(requireContext(), cue)) return
        replaceRow(cueRow(cue))
        Cues.preview(requireContext(), cue)
        announce(getString(R.string.cues_file_reset), AnnounceKind.CONFIRMATIONS)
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
            AnnounceKind.DOWNLOAD_STEPS -> R.string.a11y_kind_download_steps
            AnnounceKind.TIMER -> R.string.a11y_kind_timer
        },
    )

    private fun cueLabel(cue: Cue): String = getString(
        when (cue) {
            Cue.APP_OPENED -> R.string.cue_app_opened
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
            Cue.OPEN -> R.string.cue_open
            Cue.BACK -> R.string.cue_back
            Cue.LOADING -> R.string.cue_loading
            Cue.QUEUE_ADDED -> R.string.cue_queue_added
            Cue.QUEUE_REMOVED -> R.string.cue_queue_removed
            Cue.SEGMENT_SKIPPED -> R.string.cue_segment_skipped
            Cue.DOWNLOAD_DONE -> R.string.cue_download_done
            Cue.TIMER_WARNING -> R.string.cue_timer_warning
            Cue.QUESTION -> R.string.cue_question
            Cue.UPDATE_AVAILABLE -> R.string.cue_update_available
        },
    )

    // --- Locutor ---------------------------------------------------------------

    private fun announcerRows(): List<Row> {
        val settings = app.settings
        val enabled = switchRow(
            "announcer_enabled",
            getString(R.string.announcer_enabled),
            getString(R.string.announcer_enabled_help),
            settings.announcerEnabled,
            rebuild = true,
        ) { checked -> settings.announcerEnabled = checked }
        if (!settings.announcerEnabled) return listOf(enabled)
        return listOf(
            enabled,
            voiceRow(),
            rateRow(),
            speechVolumeRow(),
            Row(
                id = "announcer_preview",
                title = getString(R.string.announcer_preview),
                clickLabel = getString(R.string.announcer_preview),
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

    /**
     * Uma chave: o toque alterna, e a linha troca sozinha para o TalkBack ler o estado novo.
     * Com [rebuild], a tela é refeita, porque as linhas que dependem da chave aparecem ou somem.
     */
    private fun switchRow(
        id: String,
        title: String,
        detail: String,
        checked: Boolean,
        rebuild: Boolean = false,
        onChange: (Boolean) -> Unit,
    ): Row = Row(
        id = id,
        title = title,
        detail = detail,
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            val now = !checked
            onChange(now)
            if (rebuild) refresh() else replaceRow(switchRow(id, title, detail, now, rebuild, onChange))
        },
    )

    companion object {
        private const val ARG_SECTION = "section"
        private const val STATE_CHOOSING = "choosing_cue"
        private const val ACCESSIBILITY = "accessibility"
        private const val SPEECH = "speech"
        private const val SOUNDS = "sounds"
        private const val ANNOUNCER = "announcer"

        /** Os volumes vão de 10 em 10, de 10 a 100. */
        private const val VOLUME_STEP = 10
        private const val VOLUME_STEPS = 10

        /** Preferências, Acessibilidade: avisos falados, sons de aviso e locutor. */
        fun accessibility() = AccessibilityPreferencesFragment()

        /** Preferências, Acessibilidade, Locutor. */
        fun announcer() = newSection(ANNOUNCER)

        private fun newSection(section: String) = AccessibilityPreferencesFragment().apply { arguments = bundleOf(ARG_SECTION to section) }
    }
}
