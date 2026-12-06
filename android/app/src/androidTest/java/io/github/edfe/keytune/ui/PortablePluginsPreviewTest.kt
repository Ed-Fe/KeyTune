package io.github.edfe.keytune.ui

import android.os.SystemClock
import android.view.View
import androidx.recyclerview.widget.RecyclerView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.edfe.keytune.R
import io.github.edfe.keytune.plugins.install.PortablePluginStore
import io.github.edfe.keytune.plugins.ui.PortablePluginsFragment
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PortablePluginsPreviewTest {
    @Test
    fun settingsExposesPluginDemoImportAndAnInactiveLocalPackage() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val store = PortablePluginStore(File(context.noBackupFilesDir, PortablePluginsFragment.STORE_DIRECTORY))
        val review = store.inspect(archive().inputStream())
        val receipt = store.install(review, PortablePluginStore.Consent(review.sha256))
        try {
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                scenario.onActivity { activity ->
                    requireNotNull(activity.findViewById<View>(R.id.action_settings)).performClick()
                }
                instrumentation.waitForIdleSync()
                scenario.onActivity { activity ->
                    assertTrue(activity.visibleFragment() is PreferencesFragment)
                    val row = rows(activity).single { it.id == "plugins" }
                    assertEquals(activity.getString(R.string.portable_plugins_title), row.title)
                    assertNotNull(row.clickLabel)
                    requireNotNull(row.onClick).invoke()
                }
                instrumentation.waitForIdleSync()
                var installedRows: List<Row>? = null
                val until = SystemClock.uptimeMillis() + 5_000
                while (installedRows == null && SystemClock.uptimeMillis() < until) {
                    scenario.onActivity { activity ->
                        assertTrue(activity.visibleFragment() is PortablePluginsFragment)
                        val rows = rows(activity)
                        if (rows.any { it.id == "installed|org.keytune.previewtest" }) installedRows = rows
                    }
                    if (installedRows == null) SystemClock.sleep(25)
                }
                val rows = requireNotNull(installedRows) { "Local plugin did not appear" }
                scenario.onActivity { activity ->
                    val preview = rows.single { it.id == "plugin_preview" }
                    assertEquals(activity.getString(R.string.portable_plugins_preview_info), preview.detail)
                    assertNotNull(rows.single { it.id == "plugin_demo" }.onClick)
                    assertNotNull(rows.single { it.id == "plugin_import" }.onClick)
                    assertTrue(rows.single { it.id == "plugin_installed" }.heading)
                    val packageRow = rows.single { it.id == "installed|org.keytune.previewtest" }
                    assertEquals("Inert preview fixture", packageRow.title)
                    assertEquals(activity.getString(R.string.portable_plugins_installed_row, "Test author", "1.0.0"), packageRow.detail)
                    assertEquals(listOf(activity.getString(R.string.portable_plugins_remove)), packageRow.actions.map { it.label })
                    assertFalse(File(context.noBackupFilesDir, PortablePluginsFragment.STORE_DIRECTORY + "/plugin.mjs").exists())
                }
            }
        } finally {
            store.uninstall(receipt.manifest.id, receipt.sha256)
        }
    }

    private fun rows(activity: MainActivity): List<Row> =
        (requireNotNull(activity.visibleFragment()!!.requireView().findViewById<RecyclerView>(R.id.list)).adapter as RowAdapter).rows

    private fun archive(): ByteArray = ByteArrayOutputStream().also { bytes ->
        ZipOutputStream(bytes).use { stream ->
            stream.putNextEntry(ZipEntry("keytune-plugin.json"))
            stream.write("""
                {"id":"org.keytune.previewtest","name":"Inert preview fixture","author":"Test author","version":"1.0.0",
                 "platforms":["android","windows"],"runtime":"javascript","api_version":"3.0",
                 "minimum_keytune_version":"2.6.1","entrypoint":"plugin.mjs","permissions":["media.source"]}
            """.trimIndent().toByteArray())
            stream.closeEntry()
            stream.putNextEntry(ZipEntry("plugin.mjs"))
            stream.write("fixture file is never executed".toByteArray())
            stream.closeEntry()
        }
    }.toByteArray()
}
