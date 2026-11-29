package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.view.View
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.os.bundleOf
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import io.github.edfe.keytune.databinding.FragmentEqualizerBinding
import io.github.edfe.keytune.playback.PlaybackCommands
import java.text.NumberFormat
import kotlin.math.roundToInt

/**
 * O equalizador, com os grupos e os nomes do Windows: o preset ativo (ligar, escolher,
 * criar, duplicar, renomear e excluir), os efeitos (compressor, ReplayGain e pular
 * silêncio) e as bandas, com a pré-amplificação e as 10 bandas do Windows.
 *
 * Os presets embutidos não mudam; as barras só mexem num preset personalizado, e o que
 * muda fica salvo nele na hora. Cada barra anda meio decibel por vez, também pelos
 * gestos do TalkBack, e diz o nome e o ganho.
 */
class EqualizerFragment : Fragment(R.layout.fragment_equalizer), Titled {
    private var _binding: FragmentEqualizerBinding? = null
    private val binding get() = _binding!!
    private val main: MainActivity get() = requireActivity() as MainActivity
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private var syncing = false
    private var available = false
    private var dynamics = false
    /** A barra da pré-amplificação primeiro, depois uma por banda. */
    private val bars = mutableListOf<SeekBar>()

    override val screenTitle: String get() = getString(R.string.equalizer_title)

    private val stateListener: (Bundle) -> Unit = { showState(it) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentEqualizerBinding.bind(view)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        listOf(binding.presetHeading, binding.effectsHeading, binding.bandsHeading).forEach { ViewCompat.setAccessibilityHeading(it, true) }

        binding.enable.setOnCheckedChangeListener { _, checked ->
            if (syncing) return@setOnCheckedChangeListener
            app.settings.equalizerEnabled = checked
            apply()
            announce(if (checked) getString(R.string.equalizer_on, presetName(requireContext(), current())) else getString(R.string.equalizer_disabled))
        }
        binding.preset.setOnClickListener { choosePreset() }
        binding.newPreset.setOnClickListener { newPreset() }
        binding.duplicatePreset.setOnClickListener { duplicatePreset() }
        binding.renamePreset.setOnClickListener { renamePreset() }
        binding.deletePreset.setOnClickListener { deletePreset() }
        binding.compressor.setOnClickListener { chooseCompressor() }
        binding.replayGain.setOnClickListener { chooseReplayGain() }
        binding.skipSilence.setOnCheckedChangeListener { _, checked ->
            if (syncing) return@setOnCheckedChangeListener
            sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to checked), onMessage = ::announce)
        }

        buildBars()
        binding.message.text = getString(R.string.equalizer_waiting)
        binding.message.isVisible = true
        showState(main.hub.state)
        main.hub.addStateListener(stateListener)
    }

    override fun onDestroyView() {
        main.hub.removeStateListener(stateListener)
        bars.clear()
        _binding = null
        super.onDestroyView()
    }

    private fun showState(state: Bundle) {
        if (_binding == null) return
        if (state.containsKey(PlaybackCommands.EXTRA_EQ_AVAILABLE)) {
            available = state.getBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE)
            dynamics = state.getBoolean(PlaybackCommands.EXTRA_EQ_DYNAMICS)
            binding.message.text = getString(R.string.equalizer_unavailable)
            binding.message.isVisible = !available
        }
        showSettings(state)
    }

    private fun current(): Preset = app.equalizerPresets.resolve(app.settings.equalizerPresetId)

    /** O que está guardado nos ajustes, nas chaves, nos botões e nas barras. */
    private fun showSettings(state: Bundle = main.hub.state) {
        val settings = app.settings
        val preset = current()
        syncing = true
        binding.enable.isChecked = settings.equalizerEnabled
        binding.skipSilence.isChecked = state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, settings.skipSilence)
        syncing = false
        binding.preset.text = getString(R.string.equalizer_preset_button, presetName(requireContext(), preset))
        binding.presetDescription.text = presetDescription(requireContext(), preset)
        binding.renamePreset.isVisible = !preset.isBuiltin
        binding.deletePreset.isVisible = !preset.isBuiltin
        binding.compressor.text = getString(R.string.equalizer_compressor_button, compressorLabel(settings.audioCompressorMode))
        binding.replayGain.text = getString(R.string.equalizer_replaygain_button, replayGainLabel(settings.audioReplayGainMode))
        binding.compressor.isVisible = dynamics
        binding.replayGain.isVisible = dynamics
        binding.effectsNote.isVisible = available && !dynamics
        binding.bandsHint.text = getString(if (preset.isBuiltin) R.string.equalizer_bands_builtin_hint else R.string.equalizer_bands_custom_hint)
        val values = listOf(preset.preampDb) + EqualizerCurves.normalizeGains(preset.bandGainsDb)
        values.forEachIndexed { index, db ->
            val bar = bars.getOrNull(index) ?: return@forEachIndexed
            bar.isEnabled = !preset.isBuiltin
            setBar(bar, db)
        }
    }

    private fun buildBars() {
        binding.bands.removeAllViews()
        bars.clear()
        val names = listOf(getString(R.string.equalizer_preamp)) + EqualizerCurves.BANDS_HZ.map(::frequencyText)
        names.forEachIndexed { index, name ->
            val label = TextView(requireContext()).apply {
                text = name
                setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
                // A barra já diz o nome; o texto fica só para quem enxerga.
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            val bar = SeekBar(requireContext()).apply {
                max = STEPS
                keyProgressIncrement = 1
                contentDescription = name
                minimumHeight = (48 * resources.displayMetrics.density).roundToInt()
            }
            bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                    if (fromUser) changeValue(index, progressToDb(progress))
                }

                override fun onStartTrackingTouch(seekBar: SeekBar) = Unit

                override fun onStopTrackingTouch(seekBar: SeekBar) = Unit
            })
            ViewCompat.setAccessibilityDelegate(
                bar,
                object : AccessibilityDelegateCompat() {
                    // Sem isso o TalkBack andaria um vigésimo da barra por gesto (1,2 dB).
                    override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
                        if (!host.isEnabled) return super.performAccessibilityAction(host, action, args)
                        val target = when (action) {
                            AccessibilityNodeInfoCompat.ACTION_SCROLL_FORWARD -> bar.progress + 1
                            AccessibilityNodeInfoCompat.ACTION_SCROLL_BACKWARD -> bar.progress - 1
                            android.R.id.accessibilityActionSetProgress ->
                                args?.getFloat(AccessibilityNodeInfoCompat.ACTION_ARGUMENT_PROGRESS_VALUE)?.roundToInt() ?: return false
                            else -> return super.performAccessibilityAction(host, action, args)
                        }.coerceIn(0, bar.max)
                        if (target != bar.progress) {
                            bar.progress = target
                            changeValue(index, progressToDb(target))
                        }
                        return true
                    }
                },
            )
            val params = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            binding.bands.addView(label, params)
            binding.bands.addView(bar, LinearLayout.LayoutParams(params))
            bars += bar
        }
    }

    private fun progressToDb(progress: Int): Double = EqualizerCurves.GAIN_MIN_DB + progress * STEP_DB

    private fun setBar(bar: SeekBar, db: Double) {
        val progress = ((db - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).roundToInt().coerceIn(0, STEPS)
        if (bar.progress != progress) bar.progress = progress
        ViewCompat.setStateDescription(bar, gainText(db))
    }

    /** [index] 0 é a pré-amplificação; os outros, as bandas. Fica salvo no preset personalizado. */
    private fun changeValue(index: Int, db: Double) {
        val preset = current()
        if (preset.isBuiltin) return
        val gains = EqualizerCurves.normalizeGains(preset.bandGainsDb).toMutableList()
        val changed = if (index == 0) {
            preset.copy(preampDb = db)
        } else {
            gains[index - 1] = db
            preset.copy(bandGainsDb = gains)
        }
        app.equalizerPresets.update(changed)
        bars.getOrNull(index)?.let { ViewCompat.setStateDescription(it, gainText(db)) }
        apply()
    }

    private fun allPresets(): List<Preset> = EqualizerCurves.BUILTIN + app.equalizerPresets.all()

    private fun choosePreset() {
        val presets = allPresets()
        val labels = presets.map { preset ->
            val name = presetName(requireContext(), preset)
            if (preset.isBuiltin) getString(R.string.equalizer_builtin_suffix, name) else name
        }
        val checked = presets.indexOfFirst { it.id == current().id }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_preset_title), labels, checked.coerceAtLeast(0)) { which ->
            usePreset(presets[which])
        }
    }

    /** Escolher um preset já liga o equalizador: é para ouvir o preset. */
    private fun usePreset(preset: Preset, message: String? = null) {
        val settings = app.settings
        val wasOn = settings.equalizerEnabled
        settings.equalizerPresetId = preset.id
        settings.equalizerEnabled = true
        apply()
        val name = presetName(requireContext(), preset)
        announce(message ?: if (wasOn) getString(R.string.equalizer_preset_applied, name) else getString(R.string.equalizer_on, name))
    }

    private fun newPreset() {
        askName(getString(R.string.equalizer_new_title), suggestName(getString(R.string.equalizer_custom_name))) { name ->
            val created = app.equalizerPresets.create(name, 0.0, emptyList())
            usePreset(created, getString(R.string.equalizer_created, name))
        }
    }

    private fun duplicatePreset() {
        val preset = current()
        val base = presetName(requireContext(), preset)
        val suggestion = suggestName(if (preset.isBuiltin) getString(R.string.equalizer_custom_copy, base) else base)
        askName(getString(R.string.equalizer_duplicate_title, base), suggestion) { name ->
            val created = app.equalizerPresets.create(name, preset.preampDb, preset.bandGainsDb)
            usePreset(created, getString(R.string.equalizer_created, name))
        }
    }

    private fun renamePreset() {
        val preset = current()
        if (preset.isBuiltin) return
        askName(getString(R.string.equalizer_rename_title), preset.name.orEmpty(), except = preset.id) { name ->
            app.equalizerPresets.update(preset.copy(name = name))
            showSettings()
            announce(getString(R.string.equalizer_updated, name))
        }
    }

    private fun deletePreset() {
        val preset = current()
        if (preset.isBuiltin) return
        val name = presetName(requireContext(), preset)
        Dialogs.confirm(
            requireContext(),
            getString(R.string.equalizer_delete_title),
            getString(R.string.equalizer_delete_question, name),
            getString(R.string.equalizer_delete),
        ) {
            app.equalizerPresets.remove(preset.id)
            app.settings.equalizerPresetId = EqualizerCurves.DEFAULT_PRESET_ID
            apply()
            announce(getString(R.string.equalizer_deleted, name))
        }
    }

    /** Pede um nome que nenhum outro preset use, como no Windows. */
    private fun askName(title: String, initial: String, except: String? = null, onName: (String) -> Unit) {
        Dialogs.askText(requireContext(), title, getString(R.string.equalizer_preset_name), initial) { name ->
            val taken = allPresets().any { it.id != except && presetName(requireContext(), it).equals(name, ignoreCase = true) }
            if (taken) {
                announce(getString(R.string.equalizer_name_taken))
                askName(title, name, except, onName)
            } else {
                onName(name)
            }
        }
    }

    /** "Preset personalizado", ou "Preset personalizado 2" se já existir. */
    private fun suggestName(base: String): String {
        val names = allPresets().map { presetName(requireContext(), it).lowercase() }.toSet()
        if (base.lowercase() !in names) return base
        return (2..999).map { "$base $it" }.firstOrNull { it.lowercase() !in names } ?: base
    }

    private fun chooseCompressor() {
        val modes = AudioDynamics.COMPRESSOR_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, compressorLabel(it), compressorDescription(it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_compressor), labels, modes.indexOf(app.settings.audioCompressorMode)) { which ->
            val mode = modes[which]
            app.settings.audioCompressorMode = mode
            apply()
            announce(getString(R.string.equalizer_compressor_changed, compressorLabel(mode), compressorDescription(mode)))
        }
    }

    private fun chooseReplayGain() {
        val modes = AudioDynamics.REPLAYGAIN_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, replayGainLabel(it), replayGainDescription(it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_replaygain), labels, modes.indexOf(app.settings.audioReplayGainMode)) { which ->
            val mode = modes[which]
            app.settings.audioReplayGainMode = mode
            apply()
            announce(getString(R.string.equalizer_replaygain_changed, replayGainLabel(mode), replayGainDescription(mode)))
        }
    }

    private fun compressorLabel(mode: String) = getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night
            else -> R.string.audio_mode_off
        },
    )

    private fun compressorDescription(mode: String) = getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light_desc
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong_desc
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night_desc
            else -> R.string.compressor_off_desc
        },
    )

    private fun replayGainLabel(mode: String) = getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album
            else -> R.string.audio_mode_off
        },
    )

    private fun replayGainDescription(mode: String) = getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track_desc
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album_desc
            else -> R.string.replaygain_off_desc
        },
    )

    /** Manda o serviço reler os ajustes; a tela se refaz com o estado que ele publica. */
    private fun apply() {
        sendCommand(PlaybackCommands.EQ_APPLY)
        showSettings()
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

    private fun announce(text: String) = main.announce(text)

    companion object {
        /** Meio decibel por passo da barra, de −12 a +12 dB. */
        private const val STEP_DB = 0.5
        private val STEPS = ((EqualizerCurves.GAIN_MAX_DB - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).toInt()

        /** O nome que a lista mostra: o do Windows para um embutido, o que a pessoa deu para um personalizado. */
        fun presetName(context: Context, preset: Preset): String {
            val key = preset.key ?: return preset.name ?: context.getString(R.string.equalizer_custom_name)
            return context.getString(
                when (key) {
                    "classical" -> R.string.eq_preset_classical
                    "club" -> R.string.eq_preset_club
                    "dance" -> R.string.eq_preset_dance
                    "fullbass" -> R.string.eq_preset_fullbass
                    "fullbasstreble" -> R.string.eq_preset_fullbasstreble
                    "fulltreble" -> R.string.eq_preset_fulltreble
                    "headphones" -> R.string.eq_preset_headphones
                    "largehall" -> R.string.eq_preset_largehall
                    "live" -> R.string.eq_preset_live
                    "party" -> R.string.eq_preset_party
                    "pop" -> R.string.eq_preset_pop
                    "reggae" -> R.string.eq_preset_reggae
                    "rock" -> R.string.eq_preset_rock
                    "ska" -> R.string.eq_preset_ska
                    "soft" -> R.string.eq_preset_soft
                    "softrock" -> R.string.eq_preset_softrock
                    "techno" -> R.string.eq_preset_techno
                    "fmradio" -> R.string.eq_preset_fmradio
                    "fmradiowarm" -> R.string.eq_preset_fmradiowarm
                    "amradio" -> R.string.eq_preset_amradio
                    "telephone" -> R.string.eq_preset_telephone
                    "vinyl" -> R.string.eq_preset_vinyl
                    "neighborparty" -> R.string.eq_preset_neighborparty
                    "carsound" -> R.string.eq_preset_carsound
                    else -> R.string.eq_preset_flat
                },
            )
        }

        fun presetDescription(context: Context, preset: Preset): String {
            val key = preset.key ?: return context.getString(R.string.equalizer_custom_description)
            val description = context.getString(
                when (key) {
                    "classical" -> R.string.eq_desc_classical
                    "club" -> R.string.eq_desc_club
                    "dance" -> R.string.eq_desc_dance
                    "fullbass" -> R.string.eq_desc_fullbass
                    "fullbasstreble" -> R.string.eq_desc_fullbasstreble
                    "fulltreble" -> R.string.eq_desc_fulltreble
                    "headphones" -> R.string.eq_desc_headphones
                    "largehall" -> R.string.eq_desc_largehall
                    "live" -> R.string.eq_desc_live
                    "party" -> R.string.eq_desc_party
                    "pop" -> R.string.eq_desc_pop
                    "reggae" -> R.string.eq_desc_reggae
                    "rock" -> R.string.eq_desc_rock
                    "ska" -> R.string.eq_desc_ska
                    "soft" -> R.string.eq_desc_soft
                    "softrock" -> R.string.eq_desc_softrock
                    "techno" -> R.string.eq_desc_techno
                    "fmradio" -> R.string.eq_desc_fmradio
                    "fmradiowarm" -> R.string.eq_desc_fmradiowarm
                    "amradio" -> R.string.eq_desc_amradio
                    "telephone" -> R.string.eq_desc_telephone
                    "vinyl" -> R.string.eq_desc_vinyl
                    "neighborparty" -> R.string.eq_desc_neighborparty
                    "carsound" -> R.string.eq_desc_carsound
                    else -> R.string.eq_desc_flat
                },
            )
            return if (preset.androidLacks) "$description ${context.getString(R.string.equalizer_android_lacks)}" else description
        }
    }
}
