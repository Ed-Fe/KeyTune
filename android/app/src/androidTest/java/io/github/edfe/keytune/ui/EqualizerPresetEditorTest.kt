package io.github.edfe.keytune.ui

import android.view.View
import androidx.recyclerview.widget.RecyclerView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.google.android.material.textfield.TextInputLayout
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.EqualizerCurves
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.UUID

@RunWith(AndroidJUnit4::class)
class EqualizerPresetEditorTest {
    @Test
    fun draftValidatesAndCancelsWithoutSavingThenSavesCopyWithEditedBands() {
        val source = EqualizerCurves.BUILTIN.first { it.bandGainsDb.any { gain -> gain != 0.0 } }
        val nextName = "Preset ${UUID.randomUUID()}"
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            lateinit var app: KeyTuneApp
            scenario.onActivity {
                app = it.application as KeyTuneApp
                it.push(EqualizerPresetFragment.forDraft("Novo preset", "", null, null))
            }
            val original = app.equalizerPresets.all()
            val originalChoice = app.settings.globalEqualizer
            try {
                InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                scenario.onActivity {
                    val root = it.visibleFragment()!!.requireView()
                    val field = root.findViewById<TextInputLayout>(R.id.equalizerPresetNameLayout)
                    val bands = root.findViewById<RecyclerView>(R.id.list).adapter as RowAdapter
                    assertEquals(11, bands.rows.count { row -> row.slider != null })
                    root.findViewById<View>(R.id.equalizerPresetSave).performClick()
                    assertEquals(it.getString(R.string.equalizer_name_required), field.error?.toString())
                    assertEquals(original, app.equalizerPresets.all())
                    root.findViewById<View>(R.id.equalizerPresetCancel).performClick()
                }
                InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                scenario.onActivity {
                    assertEquals(original, app.equalizerPresets.all())
                    it.push(EqualizerPresetFragment.forDraft("Duplicar preset", nextName, source, null))
                }
                InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                scenario.onActivity {
                    val root = it.visibleFragment()!!.requireView()
                    val name = root.findViewById<TextInputLayout>(R.id.equalizerPresetNameLayout)
                    assertEquals(nextName, name.editText?.text?.toString())
                    val bands = root.findViewById<RecyclerView>(R.id.list).adapter as RowAdapter
                    val lastBand = bands.rows.last().slider!!
                    lastBand.onChange(lastBand.steps)
                    assertEquals(original, app.equalizerPresets.all())
                    root.findViewById<View>(R.id.equalizerPresetSave).performClick()
                    val copy = app.equalizerPresets.all().firstOrNull { preset -> preset.name == nextName }
                    assertNotNull(copy)
                    assertEquals(source.preampDb, copy!!.preampDb, 0.0)
                    assertEquals(source.bandGainsDb.dropLast(1), copy.bandGainsDb.dropLast(1))
                    assertEquals(EqualizerCurves.GAIN_MAX_DB, copy.bandGainsDb.last(), 0.0)
                    assertEquals(copy.id, app.settings.equalizerPresetId)
                    assertTrue(app.settings.equalizerEnabled)
                }
                InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                scenario.onActivity {
                    assertNull(it.visibleFragment()?.view?.findViewById<View>(R.id.equalizerPresetNameInput))
                }
            } finally {
                scenario.onActivity {
                    app.equalizerPresets.all().firstOrNull { preset -> preset.name == nextName }?.let { app.equalizerPresets.remove(it.id) }
                    app.settings.equalizerEnabled = originalChoice.enabled
                    app.settings.equalizerPresetId = originalChoice.presetId
                }
            }
        }
    }
}
