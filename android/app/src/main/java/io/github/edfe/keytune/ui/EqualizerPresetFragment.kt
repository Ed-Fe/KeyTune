package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.core.view.ViewCompat
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import io.github.edfe.keytune.playback.PlaybackCommands
import java.text.NumberFormat
import kotlin.math.roundToInt

/**
 * O editor de um preset personalizado, como a janela "Editar preset" do Windows: o nome, a
 * pré-amplificação e as 10 bandas, cada uma uma barra. O que muda fica salvo no preset na
 * hora e já soa, se ele é o que está tocando. Excluir fica no botão Ações.
 *
 * A tela do equalizador abre este editor pelo Editar preset; os presets embutidos não
 * mudam, então lá o Editar cria uma cópia antes.
 */
class EqualizerPresetFragment : ListScreen() {
    private val presetId: String get() = requireArguments().getString(ARG_PRESET).orEmpty()

    private val names by lazy { EqualizerPresetNames(requireContext(), ::announce) }

    /** O preset em edição, ou null se ele deixou de existir (foi excluído). */
    private fun preset(): Preset? = app.equalizerPresets.get(presetId)?.takeUnless { it.isBuiltin }

    override val screenTitle: String
        get() = preset()?.let { getString(R.string.equalizer_editor_title, names.name(it)) } ?: getString(R.string.equalizer_edit)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        show()
    }

    private fun show(focusId: String? = null) {
        if (!isViewReady) return
        val preset = preset()
        if (preset == null) {
            setHeading("")
            setActions(emptyList())
            showRows(emptyList(), getString(R.string.equalizer_preset_missing))
            return
        }
        setHeading("")
        setActions(listOf(ScreenAction(getString(R.string.equalizer_delete)) { delete(preset) }))
        val rows = mutableListOf(
            Row(
                id = "name",
                title = getString(R.string.equalizer_preset_name),
                detail = names.name(preset),
                clickLabel = getString(R.string.equalizer_rename),
                onClick = ::rename,
            ),
            Row(id = "bands_heading", title = getString(R.string.equalizer_bands_heading), heading = true),
            // A dica fica numa linha comum: no cabeçalho, o TalkBack a leria a cada salto entre grupos.
            Row(id = "bands_hint", title = getString(R.string.equalizer_bands_custom_hint)),
        )
        val values = listOf(preset.preampDb) + EqualizerCurves.normalizeGains(preset.bandGainsDb)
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

    /** [index] 0 é a pré-amplificação; os outros, as bandas. Fica salvo no preset na hora. */
    private fun changeValue(index: Int, db: Double) {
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
            announce(getString(R.string.equalizer_updated, name))
        }
    }

    private fun delete(preset: Preset) {
        names.confirmDelete(preset) {
            sendCommand(PlaybackCommands.EQ_APPLY)
            // O preset não existe mais: volta à tela do equalizador, que já mostra o padrão.
            if (isAdded) parentFragmentManager.popBackStack()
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

        /** Meio decibel por passo da barra, de −12 a +12 dB. */
        private const val STEP_DB = 0.5
        private val STEPS = ((EqualizerCurves.GAIN_MAX_DB - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).toInt()

        fun newInstance(presetId: String) = EqualizerPresetFragment().apply { arguments = bundleOf(ARG_PRESET to presetId) }
    }
}
