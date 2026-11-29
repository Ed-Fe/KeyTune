package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.view.View
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.databinding.FragmentEqualizerBinding
import io.github.edfe.keytune.playback.PlaybackCommands
import java.text.NumberFormat
import kotlin.math.roundToInt

/**
 * O equalizador, com os presets do KeyTune para Windows e uma barra por banda do
 * aparelho. Cada barra anda meio decibel por vez, também pelos gestos do TalkBack, e
 * diz a frequência e o ganho. Mexer numa banda vira um ajuste personalizado.
 */
class EqualizerFragment : Fragment(R.layout.fragment_equalizer), Titled {
    private var _binding: FragmentEqualizerBinding? = null
    private val binding get() = _binding!!
    private val main: MainActivity get() = requireActivity() as MainActivity
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private var syncing = false

    private var centersHz: List<Double> = emptyList()
    private var minMillibels = 0
    private var maxMillibels = 0
    private val bars = mutableListOf<SeekBar>()

    override val screenTitle: String get() = getString(R.string.equalizer_title)

    private val stateListener: (Bundle) -> Unit = { showState(it) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentEqualizerBinding.bind(view)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        ViewCompat.setAccessibilityHeading(binding.bandsHeading, true)

        binding.enable.setOnCheckedChangeListener { _, checked ->
            if (syncing) return@setOnCheckedChangeListener
            app.settings.equalizerEnabled = checked
            apply()
            announce(if (checked) getString(R.string.equalizer_on, presetLabel(requireContext(), app.settings.equalizerPreset)) else getString(R.string.equalizer_disabled))
        }
        binding.preset.setOnClickListener { choosePreset() }
        binding.reset.setOnClickListener { usePreset(EqualizerCurves.FLAT) }

        showWaiting()
        main.hub.addStateListener(stateListener)
    }

    override fun onDestroyView() {
        main.hub.removeStateListener(stateListener)
        bars.clear()
        _binding = null
        super.onDestroyView()
    }

    private fun showWaiting() {
        binding.message.text = getString(R.string.equalizer_waiting)
        binding.message.isVisible = true
        setControlsEnabled(false)
        showPreset()
    }

    private fun showState(state: Bundle) {
        if (_binding == null) return
        if (!state.containsKey(PlaybackCommands.EXTRA_EQ_AVAILABLE)) return
        if (!state.getBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE)) {
            binding.message.text = getString(R.string.equalizer_unavailable)
            binding.message.isVisible = true
            setControlsEnabled(false)
            return
        }
        val centers = state.getDoubleArray(PlaybackCommands.EXTRA_EQ_CENTERS)?.toList().orEmpty()
        val min = state.getInt(PlaybackCommands.EXTRA_EQ_MIN)
        val max = state.getInt(PlaybackCommands.EXTRA_EQ_MAX)
        binding.message.isVisible = false
        if (centers != centersHz || min != minMillibels || max != maxMillibels || bars.isEmpty()) {
            centersHz = centers
            minMillibels = min
            maxMillibels = max
            buildBars()
        }
        setControlsEnabled(true)
        showSettings()
    }

    private fun setControlsEnabled(enabled: Boolean) {
        binding.enable.isEnabled = enabled
        binding.preset.isEnabled = enabled
        binding.reset.isEnabled = enabled
        bars.forEach { it.isEnabled = enabled }
    }

    /** O que está guardado nos ajustes, nas chaves e nas barras. */
    private fun showSettings() {
        val settings = app.settings
        syncing = true
        binding.enable.isChecked = settings.equalizerEnabled
        syncing = false
        showPreset()
        val levels = currentLevels()
        levels.forEachIndexed { index, level -> bars.getOrNull(index)?.let { setBar(it, index, level) } }
    }

    private fun showPreset() {
        val key = app.settings.equalizerPreset
        binding.preset.text = getString(R.string.equalizer_preset_button, presetLabel(requireContext(), key))
        binding.presetDescription.text = presetDescription(requireContext(), key)
    }

    private fun currentLevels(): List<Int> =
        EqualizerCurves.bandsFor(app.settings.equalizerPreset, app.settings.equalizerCustomBands, centersHz, minMillibels, maxMillibels)

    private fun buildBars() {
        binding.bands.removeAllViews()
        bars.clear()
        val steps = ((maxMillibels - minMillibels) / STEP_MILLIBELS).coerceAtLeast(1)
        centersHz.forEachIndexed { index, center ->
            val frequency = frequencyText(center)
            val label = TextView(requireContext()).apply {
                text = frequency
                setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_BodyLarge)
                // A barra já diz a frequência; o texto fica só para quem enxerga.
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            val bar = SeekBar(requireContext()).apply {
                max = steps
                keyProgressIncrement = 1
                contentDescription = frequency
                minimumHeight = (48 * resources.displayMetrics.density).roundToInt()
            }
            bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                    if (fromUser) changeBand(index, progressToLevel(progress))
                }

                override fun onStartTrackingTouch(seekBar: SeekBar) = Unit

                override fun onStopTrackingTouch(seekBar: SeekBar) = Unit
            })
            ViewCompat.setAccessibilityDelegate(
                bar,
                object : AccessibilityDelegateCompat() {
                    // Sem isso o TalkBack andaria um vigésimo da barra por gesto (1,5 dB ou mais).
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
                            changeBand(index, progressToLevel(target))
                        }
                        return true
                    }
                },
            )
            binding.bands.addView(label, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            binding.bands.addView(bar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
            bars += bar
        }
    }

    private fun progressToLevel(progress: Int): Int = (minMillibels + progress * STEP_MILLIBELS).coerceIn(minMillibels, maxMillibels)

    private fun levelToProgress(level: Int): Int = ((level - minMillibels).toDouble() / STEP_MILLIBELS).roundToInt()

    private fun setBar(bar: SeekBar, index: Int, level: Int) {
        val progress = levelToProgress(level).coerceIn(0, bar.max)
        if (bar.progress != progress) bar.progress = progress
        ViewCompat.setStateDescription(bar, gainText(level))
    }

    /** Uma banda mexida vira o ajuste personalizado, a partir do que estava valendo. */
    private fun changeBand(index: Int, level: Int) {
        val levels = currentLevels().toMutableList()
        if (index !in levels.indices) return
        levels[index] = level
        val settings = app.settings
        settings.equalizerCustomBands = EqualizerCurves.encode(levels)
        settings.equalizerPreset = EqualizerCurves.CUSTOM
        val turnedOn = !settings.equalizerEnabled
        settings.equalizerEnabled = true
        ViewCompat.setStateDescription(bars[index], gainText(level))
        apply()
        showSettings()
        if (turnedOn) announce(getString(R.string.equalizer_on, presetLabel(requireContext(), EqualizerCurves.CUSTOM)))
    }

    private fun choosePreset() {
        val keys = EqualizerCurves.PRESETS.map { it.key }.toMutableList()
        if (EqualizerCurves.decode(app.settings.equalizerCustomBands, centersHz.size) != null) keys += EqualizerCurves.CUSTOM
        val labels = keys.map { presetLabel(requireContext(), it) }
        val checked = keys.indexOf(app.settings.equalizerPreset)
        Dialogs.choose(requireContext(), getString(R.string.equalizer_preset_title), labels, checked.coerceAtLeast(0)) { which ->
            usePreset(keys[which])
        }
    }

    /** Escolher um preset já liga o equalizador: é para ouvir o preset. */
    private fun usePreset(key: String) {
        val settings = app.settings
        val wasOn = settings.equalizerEnabled
        settings.equalizerPreset = key
        settings.equalizerEnabled = true
        apply()
        showSettings()
        val label = presetLabel(requireContext(), key)
        announce(if (wasOn) getString(R.string.equalizer_preset_applied, label) else getString(R.string.equalizer_on, label))
    }

    private fun apply() = sendCommand(PlaybackCommands.EQ_APPLY)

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

    private fun gainText(millibels: Int): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 1
        val db = millibels / 100.0
        val number = format.format(db)
        return getString(R.string.equalizer_db, if (db > 0) "+$number" else number)
    }

    private fun announce(text: String) = main.announce(text)

    companion object {
        /** Meio decibel por passo da barra. */
        private const val STEP_MILLIBELS = 50

        fun presetLabel(context: Context, key: String): String = context.getString(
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
                EqualizerCurves.CUSTOM -> R.string.equalizer_custom
                else -> R.string.eq_preset_flat
            },
        )

        fun presetDescription(context: Context, key: String): String = context.getString(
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
                EqualizerCurves.CUSTOM -> R.string.equalizer_custom_description
                else -> R.string.eq_desc_flat
            },
        )
    }
}
