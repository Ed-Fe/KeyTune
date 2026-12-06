package io.github.edfe.keytune.plugins

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class PluginCompatibilityTest {
    private val profile = PluginCompatibility(
        PluginRuntime.JAVASCRIPT, setOf(PluginPlatform.WINDOWS, PluginPlatform.ANDROID), "3.0", "2.6.1",
    )
    private val javascript = setOf(PluginRuntime.JAVASCRIPT)

    @Test fun samePackageCanMatchBothHostsButNeverEnablesTheRuntime() {
        for (platform in PluginPlatform.entries) {
            assertNull(profile.issue(platform, "3.0", "2.6.1-alpha.48", javascript))
            assertEquals(PluginCompatibility.Issue.RUNTIME_UNAVAILABLE, profile.issue(platform, "3.0", "2.6.1", emptySet()))
        }
    }

    @Test fun rejectsWrongPlatformApiAndAppVersion() {
        assertEquals(PluginCompatibility.Issue.PLATFORM, PluginCompatibility.Legacy.issue(
            PluginPlatform.ANDROID, "3.0", "2.6.1", javascript,
        ))
        assertEquals(PluginCompatibility.Issue.API, profile.issue(PluginPlatform.ANDROID, "2.9", "2.6.1", javascript))
        assertEquals(PluginCompatibility.Issue.API, profile.copy(apiVersion = "3.1").issue(
            PluginPlatform.ANDROID, "3.0", "2.6.1", javascript,
        ))
        assertEquals(PluginCompatibility.Issue.APP_VERSION, profile.issue(PluginPlatform.ANDROID, "3.0", "2.6.0", javascript))
    }

    @Test fun pythonCannotAdvertiseAndroidAndJavascriptNeedsAnExplicitProfile() {
        assertThrows(IllegalArgumentException::class.java) { profile.copy(runtime = PluginRuntime.PYTHON) }
        assertThrows(IllegalArgumentException::class.java) { profile.copy(apiVersion = null, minimumAppVersion = null) }
    }
}
