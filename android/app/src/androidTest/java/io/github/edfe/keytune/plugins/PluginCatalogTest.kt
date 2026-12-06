package io.github.edfe.keytune.plugins

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PluginCatalogTest {
    private fun entry() = JSONObject()
        .put("id", "org.keytune.fixture")
        .put("name", "Fixture")
        .put("author", "KeyTune")
        .put("version", "1.0.0")
        .put("download_url", "https://archive.example/plugin.ktplugin")
        .put("sha256", "a".repeat(64))

    private fun one(vararg entries: JSONObject) = JSONObject()
        .put("schema_version", 1)
        .put("plugins", JSONArray(entries.toList()))
        .toString().toByteArray()

    @Test fun parsesLegacyAndPortableCatalogEntries() {
        assertEquals(PluginCompatibility.Legacy, PluginCatalog.parse(one(entry())).single().compatibility)
        val portable = entry().put("runtime", "javascript")
            .put("platforms", JSONArray(listOf("android", "windows")))
            .put("api_version", "3.0").put("minimum_keytune_version", "2.6.1")
        assertEquals(setOf(PluginPlatform.WINDOWS, PluginPlatform.ANDROID),
            PluginCatalog.parse(one(portable)).single().compatibility.platforms)
    }

    @Test fun rejectsDuplicatesIncompleteProfilesAndInsecurePackages() {
        assertThrows(IllegalArgumentException::class.java) { PluginCatalog.parse(one(entry(), entry())) }
        assertThrows(IllegalArgumentException::class.java) { PluginCatalog.parse(one(entry().put("runtime", "javascript"))) }
        assertThrows(IllegalArgumentException::class.java) {
            PluginCatalog.parse(one(entry().put("download_url", "https://user@archive.example/plugin.ktplugin")))
        }
    }
}
