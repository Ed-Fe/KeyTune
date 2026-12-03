package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.UpdateChannels.Asset
import io.github.edfe.keytune.core.UpdateChannels.Release
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Os mesmos casos de `tests/test_update_channels.py`, para os dois apps decidirem igual. */
class UpdateChannelsTest {
    private val releases = listOf(
        Release("v2.7.0-alpha.5", prerelease = true),
        Release("v2.6.0"),
        Release("v2.7.0-alpha.4", prerelease = true),
        Release("v2.5.0"),
    )

    private fun assertOrdered(vararg versions: String) {
        for (i in versions.indices) {
            for (j in i + 1 until versions.size) {
                assertTrue("${versions[j]} > ${versions[i]}", UpdateChannels.isNewerVersion(versions[j], versions[i]))
                assertFalse("${versions[i]} < ${versions[j]}", UpdateChannels.isNewerVersion(versions[i], versions[j]))
            }
        }
    }

    @Test
    fun normalizesVersions() {
        assertEquals("2.7.0-alpha.3", UpdateChannels.normalizeVersion("v2.7.0-alpha.3"))
        assertEquals("2.6.0", UpdateChannels.normalizeVersion("v2.6.0"))
        assertEquals("2.6", UpdateChannels.normalizeVersion(" V2.6 "))
        assertEquals("2.6.0", UpdateChannels.normalizeVersion("KeyTune 2.6.0"))
        assertEquals("2.7.0-alpha.3", UpdateChannels.normalizeVersion("2.7.0-alpha.3+abc123"))
    }

    @Test
    fun comparesLikeSemVer() {
        assertOrdered("2.5.0", "2.6.0", "2.9.0", "2.10.0", "10.0.0")
        assertOrdered("2.6.0", "2.7.0-alpha.1", "2.7.0-alpha.2", "2.7.0")
        assertOrdered("2.7.0-alpha.9", "2.7.0-alpha.10", "2.7.0-alpha.100")
        assertOrdered("2.6.0", "2.6.1-alpha.1", "2.6.1")
        assertOrdered("1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0")
        assertEquals(0, UpdateChannels.compareVersions("2.6", "v2.6.0"))
        assertFalse(UpdateChannels.isNewerVersion("2.6.0", "2.6"))
        assertFalse(UpdateChannels.isNewerVersion("v2.7.0-alpha.4", "2.7.0-alpha.4"))
        assertTrue(UpdateChannels.isNewerVersion("0.0.1", "sem versão"))
        assertTrue(UpdateChannels.isPrereleaseVersion("v2.7.0-alpha.3"))
        assertFalse(UpdateChannels.isPrereleaseVersion("2.7.0"))
    }

    @Test
    fun stableNeverPicksAPrerelease() {
        assertEquals("v2.6.0", UpdateChannels.pickRelease(releases, UpdateChannels.STABLE)?.tagName)
        val unmarked = listOf(Release("v2.7.0-alpha.6"), Release("v2.6.0"))
        assertEquals("v2.6.0", UpdateChannels.pickRelease(unmarked, UpdateChannels.STABLE)?.tagName)
    }

    @Test
    fun alphaPicksTheNewestOfAll() {
        assertEquals("v2.7.0-alpha.5", UpdateChannels.pickRelease(releases, UpdateChannels.ALPHA)?.tagName)
        assertEquals("v2.7.0-alpha.5", UpdateChannels.pickRelease(releases.reversed(), UpdateChannels.ALPHA)?.tagName)
        assertEquals("v2.7.0", UpdateChannels.pickRelease(listOf(Release("v2.7.0")) + releases, UpdateChannels.ALPHA)?.tagName)
    }

    @Test
    fun skipsDraftsAndReleasesWithoutTheFiles() {
        val withDraft = listOf(Release("v2.8.0", draft = true)) + releases
        assertEquals("v2.6.0", UpdateChannels.pickRelease(withDraft, UpdateChannels.STABLE)?.tagName)
        assertEquals("v2.7.0-alpha.5", UpdateChannels.pickRelease(withDraft, UpdateChannels.ALPHA)?.tagName)
        val withApk = releases.map { it.copy(assets = listOf(Asset("KeyTune-Android.apk", "https://example.invalid/a"))) }
        val withoutApk = listOf(Release("v2.7.0-alpha.6", prerelease = true, assets = listOf(Asset("notes.md", "")))) + withApk
        val picked = UpdateChannels.pickRelease(withoutApk, UpdateChannels.ALPHA) { it.asset("keytune-android.apk") != null }
        assertEquals("v2.7.0-alpha.5", picked?.tagName)
    }

    @Test
    fun unknownChannelFallsBackToStable() {
        assertEquals(UpdateChannels.STABLE, UpdateChannels.normalizeChannel("nightly"))
        assertEquals(UpdateChannels.ALPHA, UpdateChannels.normalizeChannel(" Alpha "))
        assertEquals("v2.6.0", UpdateChannels.pickRelease(releases, "nightly")?.tagName)
        assertNull(UpdateChannels.pickRelease(emptyList(), UpdateChannels.ALPHA))
        assertNull(UpdateChannels.pickRelease(listOf(Release("v2.7.0-alpha.1", prerelease = true)), UpdateChannels.STABLE))
    }

    @Test
    fun androidNotesComeFirst() {
        assertEquals(listOf("release-notes.android.md"), UpdateChannels.notesAssetNames("pt"))
        assertEquals(listOf("release-notes.android.md"), UpdateChannels.notesAssetNames(""))
        assertEquals(listOf("release-notes.android.en.md", "release-notes.en.md"), UpdateChannels.notesAssetNames("en"))
        assertEquals(listOf("release-notes.android.es.md", "release-notes.es.md"), UpdateChannels.notesAssetNames("es-ES"))
    }

    @Test
    fun readsTheChecksum() {
        val hash = "75D9F2EEFBA2F443C1AE0C104376B1410BB3CB7E49CEAC00E1467F359FDDB436"
        assertEquals(hash.lowercase(), UpdateChannels.checksumFrom("$hash  KeyTune-Android.apk\n"))
        assertNull(UpdateChannels.checksumFrom("nada aqui"))
    }

    @Test
    fun defaultChannelFollowsTheRunningVersion() {
        assertEquals(UpdateChannels.ALPHA, UpdateChannels.defaultChannel("2.7.0-alpha.3"))
        assertEquals(UpdateChannels.STABLE, UpdateChannels.defaultChannel("2.7.0"))
        // O hífen dos metadados de build (depois do +) não marca uma versão de teste.
        assertEquals(UpdateChannels.STABLE, UpdateChannels.defaultChannel("2.7.0+build-5"))
        assertEquals(UpdateChannels.STABLE, UpdateChannels.defaultChannel(null))
    }

    @Test
    fun storedChannelWinsOverTheDefault() {
        assertEquals(UpdateChannels.ALPHA, UpdateChannels.storedChannel(null, "2.7.0-alpha.3"))
        assertEquals(UpdateChannels.STABLE, UpdateChannels.storedChannel("stable", "2.7.0-alpha.3"))
        assertEquals(UpdateChannels.ALPHA, UpdateChannels.storedChannel("Alpha", "2.7.0"))
        // Um valor estranho guardado volta ao estável, como no Windows.
        assertEquals(UpdateChannels.STABLE, UpdateChannels.storedChannel("beta", "2.7.0-alpha.3"))
    }
}
