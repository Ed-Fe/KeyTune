package io.github.edfe.keytune.plugins.exec

import android.content.ComponentName
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Process
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PortablePluginWorkerIsolationTest {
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
    fun nativeBuiltInDemoComputesViewInIsolatedWorker() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val raw = PortablePluginWorkerClient.runBuiltInDemo(context)
        assertTrue(raw.toByteArray(Charsets.UTF_8).size <= PortablePluginWorkerProtocol.MAX_DEMO_JSON_BYTES)
        val view = JSONObject(raw)
        assertEquals("portable-demo", view.getString("id"))
        assertEquals("Demonstração de plugin", view.getString("title"))
        assertEquals("2 itens de exemplo", view.getJSONArray("controls").getJSONObject(1).getString("label"))
    }
}
