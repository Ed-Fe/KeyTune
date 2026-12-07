package io.github.edfe.keytune.plugins.exec

import android.content.ComponentName
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Process
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.edfe.keytune.plugins.install.PortablePluginStore
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PortablePluginWorkerIsolationTest {
    @get:Rule val storage = TemporaryFolder()

    @Test
    fun fixtureRunsInPrivateWorkerWithoutHostPermissionOrFileAccess() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        @Suppress("DEPRECATION")
        val service = context.packageManager.getServiceInfo(
            ComponentName(context, PortablePluginWorkerService::class.java),
            0,
        )
        assertFalse(service.exported)
        assertTrue(service.flags and ServiceInfo.FLAG_ISOLATED_PROCESS != 0)
        assertTrue(PortablePluginWorkerProtocol.hasHostPermissions(context))
        val sentinel = File(context.filesDir, PortablePluginWorkerProtocol.SENTINEL)
        assertTrue("Test sentinel already exists", sentinel.createNewFile())
        try {
            assertTrue(sentinel.canRead())
            val result = PortablePluginWorkerClient.runFixtureProbe(context)
            assertNotEquals(Process.myUid(), result.workerUid)
            assertTrue(result.networkPermissionDenied)
            assertTrue(result.appFileDenied)
        } finally {
            sentinel.delete()
        }
    }
    @Test
    fun installedArchiveRendersAndReceivesUserInputInIsolatedWorker() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val store = PortablePluginStore(storage.newFolder())
        val review = store.inspect(packageBytes().inputStream())
        assertTrue(runCatching {
            PortablePluginWorkerClient.runInstalledView(context, store, review.manifest.id, review.sha256)
        }.isFailure)
        val installed = store.install(review, PortablePluginStore.Consent(review.sha256))
        suspend fun render(input: String) = JSONObject(
            PortablePluginWorkerClient.runInstalledView(
                context, store, installed.manifest.id, installed.sha256, input,
            ),
        ).getJSONArray("controls").getJSONObject(0).getString("label")
        assertEquals("Initial", render("""{"event":null,"values":{}}"""))
        assertEquals("Mídia", render("""{"event":{"controlId":"submit","type":"activate","viewId":"native-fixture"},"values":{"name":"Mídia"}}"""))
        assertTrue(runCatching {
            PortablePluginWorkerClient.runInstalledView(context, store, installed.manifest.id, "0".repeat(64))
        }.isFailure)
        assertNotNull(store.installed(installed.manifest.id))
    }

    @Test
    fun playbackSnapshotRequiresTheInstalledManifestPermission() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val snapshot = PortablePlaybackSnapshot.create("Café", "file:///private/path", true)
        suspend fun render(permissions: String, supplied: PortablePlaybackSnapshot?): String {
            val store = PortablePluginStore(storage.newFolder())
            val inspection = store.inspect(packageBytes(permissions, playbackView = true).inputStream())
            val installed = store.install(inspection, PortablePluginStore.Consent(inspection.sha256))
            val input = """{"event":null,"values":{},"playback":{"title":"Untrusted input"}}"""
            return JSONObject(PortablePluginWorkerClient.runInstalledView(
                context, store, installed.manifest.id, installed.sha256, input, supplied,
            )).getJSONArray("controls").getJSONObject(0).getString("label")
        }

        assertEquals("Not shared", render(""""ui.view"""", snapshot))
        assertEquals("Not shared", render(""""ui.view","playback.read"""", null))
        assertEquals("Café||true|artist,playing,title", render(""""ui.view","playback.read"""", snapshot))
        assertTrue(runCatching { render(""""ui.view","playback.read","network"""", snapshot) }.isFailure)
    }

    private fun packageBytes(
        permissions: String = """"ui.view"""",
        playbackView: Boolean = false,
    ): ByteArray = ByteArrayOutputStream().apply {
        ZipOutputStream(this).use { zip ->
            fun entry(name: String, text: String) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
            entry("keytune-plugin.json", """
                {"id":"org.keytune.runtime-fixture","name":"Native archive fixture","author":"KeyTune",
                "version":"1.0.0","runtime":"javascript","platforms":["android"],"api_version":"3.0",
                "minimum_keytune_version":"2.0.0","entrypoint":"plugin.mjs","permissions":[$permissions]}
            """.trimIndent())
            entry("plugin.mjs", if (playbackView) """
                export function render({playback}) {
                  const label = playback === null ? "Not shared" :
                    [playback.title, playback.artist, playback.playing, Object.keys(playback).sort().join(",")].join("|");
                  return {version:1,id:"native-fixture",title:"Native archive",controls:[
                    {id:"summary",kind:"label",label}
                  ]};
                }
            """.trimIndent() else """
                export function render({event, values}) {
                  return {version:1,id:"native-fixture",title:"Native archive",controls:[
                    {id:"summary",kind:"label",label:event?.controlId === "submit" ? values.name : "Initial"}
                  ]};
                }
            """.trimIndent())
        }
    }.toByteArray()
}
