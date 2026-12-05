package io.github.edfe.keytune.plugins

/** The catalog describes a package; only the host can report a runtime as available. */
internal enum class PluginPlatform(val wireName: String) { WINDOWS("windows"), ANDROID("android") }
internal enum class PluginRuntime(val wireName: String) { PYTHON("python"), JAVASCRIPT("javascript") }

internal data class PluginCompatibility(
    val runtime: PluginRuntime,
    val platforms: Set<PluginPlatform>,
    val apiVersion: String?,
    val minimumAppVersion: String?,
) {
    init {
        require(platforms.isNotEmpty())
        require(runtime != PluginRuntime.PYTHON || platforms == setOf(PluginPlatform.WINDOWS))
        require((apiVersion == null) == (minimumAppVersion == null))
        require(runtime != PluginRuntime.JAVASCRIPT || apiVersion != null)
        if (apiVersion != null) requireNotNull(parseVersion(apiVersion, 2))
        if (minimumAppVersion != null) requireNotNull(parseVersion(minimumAppVersion, 3))
    }

    enum class Issue { PLATFORM, UNKNOWN_API, API, APP_VERSION, RUNTIME_UNAVAILABLE }

    fun issue(
        platform: PluginPlatform,
        hostApiVersion: String,
        appVersion: String,
        availableRuntimes: Set<PluginRuntime>,
    ): Issue? {
        if (platform !in platforms) return Issue.PLATFORM
        if (runtime !in availableRuntimes) return Issue.RUNTIME_UNAVAILABLE
        val requiredApi = apiVersion?.let { parseVersion(it, 2) } ?: return Issue.UNKNOWN_API
        val hostApi = requireNotNull(parseVersion(hostApiVersion, 2))
        if (requiredApi[0] != hostApi[0] || requiredApi[1] > hostApi[1]) return Issue.API
        val requiredApp = requireNotNull(minimumAppVersion?.let { parseVersion(it, 3) })
        val app = requireNotNull(parseVersion(appVersion, 3))
        if (requiredApp.zip(app).firstOrNull { (left, right) -> left != right }?.let { it.first > it.second } == true) {
            return Issue.APP_VERSION
        }
        return null
    }

    companion object {
        val Legacy = PluginCompatibility(PluginRuntime.PYTHON, setOf(PluginPlatform.WINDOWS), null, null)
    }
}

private const val versionSuffix = "(?:[-+][0-9A-Za-z.-]+)?"
private val appVersionPattern = Regex("[0-9]+\\.[0-9]+\\.[0-9]+$versionSuffix")
private val apiVersionPattern = Regex("[0-9]+\\.[0-9]+")

private fun parseVersion(raw: String, size: Int): List<Int>? {
    if (raw.length > 64 || !(if (size == 2) apiVersionPattern else appVersionPattern).matches(raw)) return null
    return raw.substringBefore('-').substringBefore('+').split('.').map { it.toIntOrNull() ?: return null }
}
