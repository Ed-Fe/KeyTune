package io.github.edfe.keytune.plugins.install

import io.github.edfe.keytune.plugins.PluginCompatibility
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class PortablePluginStoreTest {
    @get:Rule val temporary = TemporaryFolder()

    private fun manifest(): JSONObject = JSONObject()
        .put("id", "org.keytune.fixture")
        .put("name", "Fixture")
        .put("author", "KeyTune")
        .put("version", "1.0.0")
        .put("entrypoint", "plugin.mjs")
        .put("permissions", JSONArray(listOf("media.source", "network")))
        .put("network_origins", JSONArray(listOf("https://ARCHIVE.example:443")))
        .put("runtime", "javascript")
        .put("platforms", JSONArray(listOf("android", "windows")))
        .put("api_version", "3.0")
        .put("minimum_keytune_version", "2.6.1")

    private fun zip(
        manifest: String = manifest().toString(),
        sourceName: String = "plugin.mjs",
        source: ByteArray = "inert fixture bytes".toByteArray(),
        additional: Map<String, ByteArray> = emptyMap(),
    ): ByteArray = ByteArrayOutputStream().also { buffer ->
        ZipOutputStream(buffer).use { out ->
            fun part(name: String, bytes: ByteArray) {
                out.putNextEntry(ZipEntry(name))
                out.write(bytes)
                out.closeEntry()
            }
            part("keytune-plugin.json", manifest.toByteArray())
            part(sourceName, source)
            additional.forEach(::part)
        }
    }.toByteArray()

    @Test fun inertImportApprovalUpdateAndRemovalAreBoundToExactDigests() {
        val root = File(temporary.root, "installed")
        val store = PortablePluginStore(root)
        val bytes = zip()
        val review = store.inspect(ByteArrayInputStream(bytes))
        assertFalse(root.exists())
        assertFalse(review.fromCatalog)
        assertEquals(setOf("https://archive.example"), review.manifest.origins)
        assertEquals(setOf("media.source", "network"), review.manifest.permissions)
        assertThrows(IllegalArgumentException::class.java) {
            store.install(review, PortablePluginStore.Consent("a".repeat(64)))
        }
        bytes.fill(0)
        val installed = store.install(review, PortablePluginStore.Consent(review.sha256))
        assertEquals(installed, store.listInstalled().single())
        assertEquals(1, root.listFiles()?.size)
        assertTrue(File(root, "org.keytune.fixture.ktplugin").isFile)
        assertFalse(File(root, "plugin.mjs").exists())

        val next = store.inspect(zip(manifest = manifest().put("version", "1.0.1").toString()).inputStream())
        assertThrows(IllegalArgumentException::class.java) {
            store.install(next, PortablePluginStore.Consent(next.sha256))
        }
        assertEquals(installed, store.installed(installed.manifest.id))
        val updated = store.install(next, PortablePluginStore.Consent(next.sha256, installed.sha256))
        assertThrows(IllegalArgumentException::class.java) { store.uninstall(installed.manifest.id, installed.sha256) }
        assertTrue(store.uninstall(updated.manifest.id, updated.sha256))
        assertNull(store.installed(updated.manifest.id))
    }

    @Test fun catalogDigestAndIdentityAreCheckedBeforeReview() {
        val store = PortablePluginStore(File(temporary.root, "installed"))
        val packageBytes = zip()
        val digest = store.inspect(packageBytes.inputStream()).sha256
        val profile = manifest().put("download_url", "https://archive.example/fixture.ktplugin").put("sha256", digest)
        fun candidates(entry: JSONObject) = store.discover(
            JSONObject().put("schema_version", 1).put("plugins", JSONArray(listOf(entry))).toString().toByteArray(),
            "3.0", "2.6.1",
        )
        val candidate = candidates(profile).single()
        assertEquals(PluginCompatibility.Issue.RUNTIME_UNAVAILABLE, candidate.runtimeIssue)
        assertTrue(store.inspect(packageBytes.inputStream(), candidate).fromCatalog)
        val differentBody = zip(source = "other bytes".toByteArray())
        assertThrows(IllegalArgumentException::class.java) { store.inspect(differentBody.inputStream(), candidate) }
        val differentIdentity = candidates(profile.put("name", "Swapped")).single()
        assertThrows(IllegalArgumentException::class.java) { store.inspect(packageBytes.inputStream(), differentIdentity) }
    }

    @Test fun rejectsInvalidPathsEntrypointAndArchiveLimits() {
        val entries = listOf("../escape", "assets/../../escape", "assets\\escape", "/absolute", "C:/drive", "aux.txt",
            "assets./x", "PLUGIN.MJS")
        for (entry in entries) {
            assertThrows(IllegalArgumentException::class.java) {
                PortablePluginPackage.inspect(zip(additional = mapOf(entry to byteArrayOf(1))).inputStream())
            }
        }
        for (bytes in listOf(
            zip(sourceName = "wrong.mjs"),
            zip(source = ByteArray(256 * 1024 + 1)),
            zip(additional = mapOf("large.dat" to ByteArray(8 * 1024 * 1024 + 1))),
            zip(additional = (0..127).associate { "member$it" to byteArrayOf() }),
            ByteArray(PortablePluginPackage.MAX_ARCHIVE_BYTES + 1),
            zip().copyOfRange(0, zip().size - 22),
        )) {
            assertThrows(IllegalArgumentException::class.java) { PortablePluginPackage.inspect(bytes.inputStream()) }
        }
    }

    @Test fun rejectsSymlinkMemberAndInconsistentLocalName() {
        val bytes = zip()
        fun signatureAt(bytes: ByteArray, signature: List<Int>) = bytes.indices.first { offset ->
            signature.indices.all { bytes.getOrNull(offset + it)?.toInt()?.and(0xff) == signature[it] }
        }
        val central = signatureAt(bytes, listOf(0x50, 0x4b, 0x01, 0x02))
        val link = bytes.copyOf().apply { this[central + 41] = 0xa0.toByte() }
        assertThrows(IllegalArgumentException::class.java) { PortablePluginPackage.inspect(link.inputStream()) }
        val local = signatureAt(bytes, listOf(0x50, 0x4b, 0x03, 0x04))
        val mismatched = bytes.copyOf().apply { this[local + 30] = 'Q'.code.toByte() }
        assertThrows(IllegalArgumentException::class.java) { PortablePluginPackage.inspect(mismatched.inputStream()) }
    }

    @Test fun rejectsAmbiguousOrUnsupportedManifestFields() {
        for (m in listOf(
            "{\"\\u0069d\":\"duplicate\"," + manifest().toString().drop(1),
            manifest().put("id", "unsafe/id").toString(),
            manifest().put("entrypoint", "../plugin.mjs").toString(),
            manifest().put("isolation", "process").toString(),
            manifest().put("runtime", "python").toString(),
            manifest().put("permissions", JSONArray(listOf("not-known"))).toString(),
            manifest().put("network_origins", JSONArray(listOf("https://archive.example/path"))).toString(),
            manifest().put("network_origins", JSONArray(listOf("https://archive.example", "https://ARCHIVE.example:443"))).toString(),
            manifest().put("permissions", JSONArray(listOf("media.source"))).toString(),
            manifest().put("name", "\u202eHidden").toString(),
            manifest().put("description", "[".repeat(20)).toString().dropLast(1) + ",\"deep\":" + "[".repeat(20) + "0" + "]".repeat(20) + "}",
        )) {
            assertThrows(IllegalArgumentException::class.java) { PortablePluginPackage.inspect(zip(manifest = m).inputStream()) }
        }
    }
}
