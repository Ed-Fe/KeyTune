package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.core.view.ViewCompat
import androidx.core.widget.doAfterTextChanged
import com.google.android.material.textfield.TextInputLayout
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import io.github.edfe.keytune.playback.PlaybackCommands
import java.text.NumberFormat
import kotlin.math.roundToInt

/**
 * O editor de um preset personalizado, como a janela "Editar preset" do Windows: o nome, a
 * pré-amplificação e as 10 bandas, cada uma uma barra. O que muda fica salvo no preset na
 * hora ao editar um preset existente. Novo e Duplicar usam o mesmo editor, mas só gravam
 * o nome e os ganhos quando a pessoa escolhe Salvar.
 *
 * Excluir continua nas Ações da tela do equalizador.
 */
class EqualizerPresetFragment : ListScreen() {
    private val presetId: String get() = requireArguments().getString(ARG_PRESET).orEmpty()
    private val isDraft: Boolean get() = requireArguments().containsKey(ARG_DRAFT_NAME)
    private var draftName = ""
    private var draftPreamp = 0.0
    private var draftBands = emptyList<Double>()
    private var nameField: TextInputLayout? = null
    private var draftSaved = false

    private val names by lazy { EqualizerPresetNames(requireContext()) { text, kind -> announce(text, kind) } }

    /** O preset em edição, ou null se ele deixou de existir (foi excluído). */
    private fun preset(): Preset? = app.equalizerPresets.get(presetId)?.takeUnless { it.isBuiltin }

    override val screenTitle: String
        get() = if (isDraft) requireArguments().getString(ARG_DRAFT_TITLE).orEmpty()
        else preset()?.let { getString(R.string.equalizer_editor_title, names.name(it)) } ?: getString(R.string.equalizer_edit)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!isDraft) return
        draftName = savedInstanceState?.getString(ARG_DRAFT_NAME) ?: requireArguments().getString(ARG_DRAFT_NAME).orEmpty()
        draftPreamp = savedInstanceState?.getDouble(ARG_DRAFT_PREAMP) ?: requireArguments().getDouble(ARG_DRAFT_PREAMP)
        draftBands = EqualizerCurves.normalizeGains(
            (savedInstanceState?.getDoubleArray(ARG_DRAFT_BANDS) ?: requireArguments().getDoubleArray(ARG_DRAFT_BANDS))
                ?.toList().orEmpty(),
        )
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        if (isDraft) addDraftControls()
        show()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (!isDraft) return
        outState.putString(ARG_DRAFT_NAME, draftName)
        outState.putDouble(ARG_DRAFT_PREAMP, draftPreamp)
        outState.putDoubleArray(ARG_DRAFT_BANDS, draftBands.toDoubleArray())
    }

    override fun onDestroyView() {
        nameField = null
        super.onDestroyView()
    }

    private fun addDraftControls() {
        val root = binding.root
        val field = layoutInflater.inflate(R.layout.equalizer_preset_name, root, false) as TextInputLayout
        nameField = field
        field.editText?.apply {
            setText(draftName)
            doAfterTextChanged {
                draftName = it?.toString().orEmpty()
                field.error = null
            }
        }
        root.addView(field, 0)
        val buttons = layoutInflater.inflate(R.layout.equalizer_preset_buttons, root, false)
        buttons.findViewById<View>(R.id.equalizerPresetSave).setOnClickListener { saveDraft() }
        buttons.findViewById<View>(R.id.equalizerPresetCancel).setOnClickListener { parentFragmentManager.popBackStack() }
        root.addView(buttons)
    }

    private fun saveDraft() {
        if (draftSaved || parentFragmentManager.isStateSaved) return
        val name = draftName.trim()
        val error = when {
            name.isEmpty() -> R.string.equalizer_name_required
            names.isTaken(name) -> R.string.equalizer_name_taken
            else -> null
        }
        if (error != null) {
            val message = getString(error)
            nameField?.error = message
            announce(message, AnnounceKind.ERRORS)
            return
        }
        draftSaved = true
        val created = app.equalizerPresets.create(name, draftPreamp, draftBands)
        val choice = EqualizerChoice(enabled = true, presetId = created.id)
        val playlistId = requireArguments().getString(ARG_DRAFT_PLAYLIST)
        if (playlistId == null) {
            app.settings.equalizerEnabled = choice.enabled
            app.settings.equalizerPresetId = choice.presetId
        } else if (app.playlists.get(playlistId) != null && app.settings.playlistEqualizer(playlistId) != null) {
            // A playlist que abriu o editor; nunca outra que começou a tocar no meio da edição.
            app.settings.setPlaylistEqualizer(playlistId, choice)
        }
        sendCommand(PlaybackCommands.EQ_APPLY)
        announce(getString(R.string.equalizer_created, name), AnnounceKind.CONFIRMATIONS)
        parentFragmentManager.popBackStack()
    }

    private fun show(focusId: String? = null) {
        if (!isViewReady) return
        val preset = preset()
        // Sem nome de lista nem Ações: as ações do preset ficam todas na tela do equalizador.
        setHeading("")
        setActions(emptyList())
        if (preset == null && !isDraft) {
            showRows(emptyList(), getString(R.string.equalizer_preset_missing))
            return
        }
        val rows = mutableListOf<Row>()
        if (!isDraft && preset != null) {
            rows += Row(
                id = "name",
                title = getString(R.string.equalizer_preset_name),
                detail = names.name(preset),
                clickLabel = getString(R.string.equalizer_rename),
                onClick = ::rename,
            )
        }
        rows += listOf(
            Row(id = "bands_heading", title = getString(R.string.equalizer_bands_heading), heading = true),
            // A dica fica numa linha comum: no cabeçalho, o TalkBack a leria a cada salto entre grupos.
            Row(id = "bands_hint", title = getString(R.string.equalizer_bands_custom_hint)),
        )
        val values = if (isDraft) listOf(draftPreamp) + draftBands
        else preset?.let { listOf(it.preampDb) + EqualizerCurves.normalizeGains(it.bandGainsDb) }.orEmpty()
        values.forEachIndexed { index, db -> rows += bandRow(index, db) }
        val focusIndex = focusId?.let { id -> rows.indexOfFirst { it.id == id }.takeIf { it >= 0 } }
        showRows(rows, "", focusIndex)
    }

    private fun bandName(index: Int): String =
        if (index == 0) getString(R.string.equalizer_preamp) else frequencyText(EqualizerCurves.BANDS_HZ[index - 1])

    private fun bandRow(index: Int, db: Double): Row = Row(
        id = "band_$index",
        title = bandName(index),
        slider = RowSlider(
            steps = STEPS,
            value = ((db - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).roundToInt().coerceIn(0, STEPS),
            state = gainText(db),
        ) { progress -> changeValue(index, EqualizerCurves.GAIN_MIN_DB + progress * STEP_DB) },
    )

    /** [index] 0 é a pré-amplificação; os outros, as bandas. Só edições de presets existentes gravam na hora. */
    private fun changeValue(index: Int, db: Double) {
        if (isDraft) {
            if (index == 0) draftPreamp = db
            else draftBands = draftBands.toMutableList().apply { this[index - 1] = db }
            replaceRow(bandRow(index, db))
            return
        }
        val preset = preset() ?: return
        val changed = if (index == 0) {
            preset.copy(preampDb = db)
        } else {
            val gains = EqualizerCurves.normalizeGains(preset.bandGainsDb).toMutableList()
            gains[index - 1] = db
            preset.copy(bandGainsDb = gains)
        }
        app.equalizerPresets.update(changed)
        sendCommand(PlaybackCommands.EQ_APPLY)
        replaceRow(bandRow(index, db))
    }

    private fun rename() {
        val preset = preset() ?: return
        names.ask(getString(R.string.equalizer_rename_title), preset.name.orEmpty(), except = preset.id) { name ->
            app.equalizerPresets.update(preset.copy(name = name))
            show(focusId = "name")
            main.refreshTitleNow()
            view?.let { ViewCompat.setAccessibilityPaneTitle(it, screenTitle) }
            announce(getString(R.string.equalizer_updated, name), AnnounceKind.CONFIRMATIONS)
        }
    }

    private fun frequencyText(hz: Double): String {
        val format = NumberFormat.getNumberInstance()
        return if (hz < 1000) {
            format.maximumFractionDigits = 0
            getString(R.string.equalizer_hz, format.format(hz))
        } else {
            format.maximumFractionDigits = 1
            getString(R.string.equalizer_khz, format.format(hz / 1000))
        }
    }

    private fun gainText(db: Double): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 1
        val number = format.format(db)
        return getString(R.string.equalizer_db, if (db > 0) "+$number" else number)
    }

    companion object {
        private const val ARG_PRESET = "preset_id"
        private const val ARG_DRAFT_NAME = "draft_name"
        private const val ARG_DRAFT_TITLE = "draft_title"
        private const val ARG_DRAFT_PREAMP = "draft_preamp"
        private const val ARG_DRAFT_BANDS = "draft_bands"
        private const val ARG_DRAFT_PLAYLIST = "draft_playlist"

        /** Meio decibel por passo da barra, de −12 a +12 dB. */
        private const val STEP_DB = 0.5
        private val STEPS = ((EqualizerCurves.GAIN_MAX_DB - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).toInt()

        fun newInstance(presetId: String) = EqualizerPresetFragment().apply { arguments = bundleOf(ARG_PRESET to presetId) }

        fun forDraft(title: String, suggestion: String, source: Preset?, playlistId: String?) =
            EqualizerPresetFragment().apply {
                arguments = bundleOf(
                    ARG_DRAFT_TITLE to title,
                    ARG_DRAFT_NAME to suggestion,
                    ARG_DRAFT_PREAMP to (source?.preampDb ?: 0.0),
                    ARG_DRAFT_BANDS to source?.bandGainsDb.orEmpty().toDoubleArray(),
                    ARG_DRAFT_PLAYLIST to playlistId,
                )
            }
    }
}
