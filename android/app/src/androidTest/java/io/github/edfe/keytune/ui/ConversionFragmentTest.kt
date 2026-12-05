package io.github.edfe.keytune.ui

import android.net.Uri
import androidx.recyclerview.widget.RecyclerView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.playback.MediaItems
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class ConversionFragmentTest {
    @Test
    fun localAudioExposesConversionOptionsButWebAudioDoesNot() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val context = InstrumentationRegistry.getInstrumentation().targetContext
            val file = File.createTempFile("conversion-", ".wav", context.cacheDir)
            try {
                val input = MediaItems.local(Uri.fromFile(file), file.name)
                val web = MediaItems.fromLocation("https://example.invalid/stream.mp3", "Stream")
                scenario.onActivity { activity ->
                    val screen = requireNotNull(activity.visibleFragment())
                    val actionName = activity.getString(R.string.conversion_title)
                    assertFalse(TrackActions.base(screen, web).any { it.label == actionName })
                    TrackActions.base(screen, input).single { it.label == actionName }.run()
                }
                var visibleRows = emptyList<Row>()
                for (i in 0 until 50) {
                    InstrumentationRegistry.getInstrumentation().waitForIdleSync()
                    scenario.onActivity { activity ->
                        val view = (activity.visibleFragment() as? ConversionFragment)?.view ?: return@onActivity
                        val list = view.findViewById<RecyclerView>(R.id.list)
                        visibleRows = (list.adapter as RowAdapter).rows
                    }
                    if (visibleRows.isNotEmpty()) break
                    Thread.sleep(20)
                }
                assertEquals(file.name, visibleRows.first { it.id == "source" }.detail)
                assertTrue(visibleRows.map { it.id }.containsAll(listOf("mode", "format", "destination", "folder", "start")))
                assertEquals(
                    Shortcuts.Action.CONVERT,
                    Shortcuts.find(Shortcuts.Chord(Shortcuts.Key.K, ctrl = true, shift = true), onPlayer = false),
                )
            } finally {
                file.delete()
            }
        }
    }
}
