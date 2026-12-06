package io.github.edfe.keytune.plugins.install

import io.github.edfe.keytune.plugins.PluginCatalog
import io.github.edfe.keytune.plugins.PluginCompatibility
import io.github.edfe.keytune.plugins.PluginPlatform
import io.github.edfe.keytune.plugins.PluginRuntime
import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.StandardCopyOption

/**
 * A host supplies bytes for a candidate, then separately provides confirmation of the reviewed
 * SHA-256. Keep the original ZIP as data in an app-private directory (e.g. noBackupFilesDir);
 * storage is never used as an activation list or as Android's application code path.
 */
internal class PortablePluginStore(private val directory: File) {
    data class Candidate(val entry: PluginCatalog.Entry, val runtimeIssue: PluginCompatibility.Issue?)
    data class Consent(val sha256: String, val replaceSha256: String? = null)
    data class Installed(val manifest: PortablePluginPackage.Manifest, val sha256: String)
    data class InstalledView(val source: ByteArray, val canReadPlayback: Boolean)

    companion object {
        const val PLAYBACK_READ = "playback.read"
        private val viewPermissions = setOf("ui.view")
        private val playbackViewPermissions = viewPermissions + PLAYBACK_READ

        fun supportsView(manifest: PortablePluginPackage.Manifest): Boolean =
            manifest.origins.isEmpty() &&
                (manifest.permissions == viewPermissions || manifest.permissions == playbackViewPermissions)

        private const val ARCHIVE_SUFFIX = ".ktplugin"
        private const val MAX_INSTALLED = 64
        private val lock = Any()
    }

    fun discover(
        catalog: ByteArray,
        apiVersion: String,
        keyTuneVersion: String,
        availableRuntimes: Set<PluginRuntime> = emptySet(),
    ): List<Candidate> = PluginCatalog.parse(catalog).filter {
        it.compatibility.runtime == PluginRuntime.JAVASCRIPT && PluginPlatform.ANDROID in it.compatibility.platforms
    }.map {
        Candidate(it, it.compatibility.issue(PluginPlatform.ANDROID, apiVersion, keyTuneVersion, availableRuntimes))
    }

    /** No URL is opened here. The supplied stream is caller-owned (e.g. from ACTION_OPEN_DOCUMENT). */
    fun inspect(input: InputStream, candidate: Candidate? = null): PortablePluginPackage.Inspection =
        PortablePluginPackage.inspect(input, candidate?.entry)

    /** Execute only an explicitly chosen, still-installed digest, never a downloaded candidate. */
    fun sourceForView(id: String, approvedSha256: String, appVersion: String): InstalledView = synchronized(lock) {
        val inspection = requireNotNull(readInspection(target(id))) { "Plugin is not installed" }
        val manifest = inspection.manifest
        require(inspection.sha256 == approvedSha256) { "Installed plugin changed since it was selected" }
        require(manifest.compatibility.issue(
            PluginPlatform.ANDROID, "3.0", appVersion, setOf(PluginRuntime.JAVASCRIPT),
        ) == null) { "Incompatible Android plugin" }
        require(supportsView(manifest)) { "Unsupported Android plugin permissions" }
        InstalledView(PortablePluginPackage.readEntrypoint(inspection), PLAYBACK_READ in manifest.permissions)
    }

    fun installed(id: String): Installed? = synchronized(lock) {
        readInstalled(target(id))
    }

    fun listInstalled(): List<Installed> = synchronized(lock) {
        if (!directory.exists()) return emptyList()
        requirePrivateDirectory()
        val files = requireNotNull(directory.listFiles()) { "Could not list plugin storage" }
        files.asSequence().filter { it.name.endsWith(ARCHIVE_SUFFIX) }.take(MAX_INSTALLED)
            .mapNotNull { file -> runCatching { readInstalled(file) }.getOrNull() }
            .sortedBy { it.manifest.id }.toList()
    }

    fun install(inspection: PortablePluginPackage.Inspection, consent: Consent): Installed = synchronized(lock) {
        val snapshot = inspection.snapshot()
        val verified = PortablePluginPackage.inspectBytes(snapshot)
        require(consent.sha256 == verified.sha256 && inspection.sha256 == verified.sha256) {
            "This is not the approved plugin archive"
        }
        val target = target(verified.manifest.id)
        check(directory.isDirectory || directory.mkdirs()) { "Could not create plugin storage" }
        requirePrivateDirectory()
        val previous = readInstalled(target)
        require(previous?.sha256 == consent.replaceSha256) { "Installed plugin changed or replacement wasn't approved" }
        if (previous == null) {
            val files = requireNotNull(directory.list()) { "Could not list plugin storage" }
            require(files.count { it.endsWith(ARCHIVE_SUFFIX) } < MAX_INSTALLED) { "Too many installed plugins" }
        }
        val staged = Files.createTempFile(directory.toPath(), ".pending-", ".zip")
        try {
            staged.toFile().outputStream().use {
                it.write(snapshot)
                it.fd.sync()
            }
            Files.move(staged, target.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(staged)
        }
        Installed(verified.manifest, verified.sha256)
    }

    fun uninstall(id: String, approvedSha256: String): Boolean = synchronized(lock) {
        val path = target(id)
        val installed = readInstalled(path) ?: return false
        require(installed.sha256 == approvedSha256) { "Installed plugin changed since review" }
        Files.delete(path.toPath())
        true
    }

    private fun target(id: String): File {
        require(PortablePluginPackage.idPattern.matches(id)) { "Invalid plugin ID" }
        return File(directory, id + ARCHIVE_SUFFIX)
    }

    private fun requirePrivateDirectory() {
        require(Files.isDirectory(directory.toPath(), LinkOption.NOFOLLOW_LINKS)) { "Plugin storage must be a real app-private directory" }
    }

    private fun readInstalled(file: File): Installed? =
        readInspection(file)?.let { Installed(it.manifest, it.sha256) }

    private fun readInspection(file: File): PortablePluginPackage.Inspection? {
        if (!directory.exists()) return null
        requirePrivateDirectory()
        val path = file.toPath()
        if (!Files.exists(path, LinkOption.NOFOLLOW_LINKS)) return null
        require(Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS)) { "Invalid entry in plugin storage" }
        val result = file.inputStream().use(PortablePluginPackage::inspect)
        require(file.name == result.manifest.id + ARCHIVE_SUFFIX) { "Installed plugin ID mismatch" }
        return result
    }
}
