package io.github.edfe.keytune.plugins.install

import io.github.edfe.keytune.plugins.PluginCatalog
import io.github.edfe.keytune.plugins.PluginCompatibility
import io.github.edfe.keytune.plugins.PluginPlatform
import io.github.edfe.keytune.plugins.PluginRuntime
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.URI
import java.security.MessageDigest
import java.util.Locale
import java.util.zip.ZipInputStream
import org.json.JSONObject

/** Inspect inert data only. No operation extracts files, loads code, or grants capabilities. */
internal object PortablePluginPackage {
    const val MAX_ARCHIVE_BYTES = 4 * 1024 * 1024
    private const val MAX_EXPANDED_BYTES = 8 * 1024 * 1024
    private const val MAX_MEMBERS = 128
    private const val MAX_MANIFEST_BYTES = 64 * 1024
    internal const val MAX_ENTRYPOINT_BYTES = 256 * 1024
    private const val MANIFEST_NAME = "keytune-plugin.json"

    internal val idPattern = Regex("[a-z0-9][a-z0-9._-]{2,63}")
    private val versionPattern = Regex("[0-9]{1,9}\\.[0-9]{1,9}\\.[0-9]{1,9}(?:[-+][0-9A-Za-z.-]+)?")
    private val entrypointPattern = Regex("(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-][a-zA-Z0-9_.-]*\\.mjs")
    private val memberComponent = Regex("[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}")
    private val reserved = Regex("(?i)(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:[.].*)?")
    private val originPattern = Regex("https://[a-zA-Z0-9.-]+(?::[0-9]{1,5})?")
    private val labelPattern = Regex("[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
    private val permissions = setOf(
        "playback.read", "playback.control", "library.read", "library.write", "network",
        "filesystem.read", "filesystem.write", "clipboard", "notifications", "ui.menu", "ui.tab",
        "ui.view", "settings", "youtube_music.read", "youtube_music.write", "yt_dlp",
        "autodj.analyze", "media.source",
    )

    data class Manifest(
        val id: String,
        val name: String,
        val author: String,
        val version: String,
        val description: String,
        val compatibility: PluginCompatibility,
        val entrypoint: String,
        val permissions: Set<String>,
        val origins: Set<String>,
    )

    /**
     * Fields on this object are for the review screen. Install re-inspects private immutable bytes
     * and compares the digest the user actually approved; it never trusts edited screen fields.
     */
    class Inspection internal constructor(
        val manifest: Manifest,
        val sha256: String,
        val fromCatalog: Boolean,
        private val archive: ByteArray,
    ) {
        internal fun snapshot(): ByteArray = archive.copyOf()
    }

    fun inspect(input: InputStream, expected: PluginCatalog.Entry? = null): Inspection {
        val archive = readBounded(input)
        return inspectBytes(archive, expected)
    }

    internal fun inspectBytes(bytes: ByteArray, expected: PluginCatalog.Entry? = null): Inspection {
        require(bytes.isNotEmpty() && bytes.size <= MAX_ARCHIVE_BYTES) { "Invalid plugin archive size" }
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") {
            (it.toInt() and 0xff).toString(16).padStart(2, '0')
        }
        if (expected != null) require(digest == expected.sha256) { "Package checksum does not match the catalog" }
        val memberIndex = indexArchive(bytes)
        val actualMembers = mutableSetOf<String>()
        var manifestBytes: ByteArray? = null
        var expanded = 0
        ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
            val buffer = ByteArray(8192)
            while (true) {
                val entry = zip.nextEntry ?: break
                val member = memberIndex[entry.name] ?: throw IllegalArgumentException("ZIP member missing from central index")
                require(actualMembers.add(entry.name) && entry.method == member.method) { "Inconsistent ZIP member" }
                val manifestOutput = if (entry.name == MANIFEST_NAME) ByteArrayOutputStream() else null
                var size = 0
                while (true) {
                    val count = zip.read(buffer)
                    if (count < 0) break
                    size += count
                    expanded += count
                    require(size <= member.size && expanded <= MAX_EXPANDED_BYTES) { "Plugin expands beyond its limits" }
                    if (manifestOutput != null) {
                        require(size <= MAX_MANIFEST_BYTES) { "Manifest too large" }
                        manifestOutput.write(buffer, 0, count)
                    }
                }
                require(size == member.size && entry.crc == member.crc) { "Inconsistent ZIP payload" }
                if (manifestOutput != null) manifestBytes = manifestOutput.toByteArray()
                zip.closeEntry()
            }
        }
        require(actualMembers == memberIndex.keys) { "ZIP central directory and local members differ" }
        val manifest = parseManifest(requireNotNull(manifestBytes) { "Missing root plugin manifest" })
        val source = requireNotNull(memberIndex[manifest.entrypoint]) { "Missing JavaScript entrypoint" }
        require(source.size in 1..MAX_ENTRYPOINT_BYTES) { "JavaScript entrypoint size is invalid" }
        if (expected != null) {
            require(manifest.id == expected.id && manifest.version == expected.version &&
                manifest.name == expected.name && manifest.author == expected.author &&
                manifest.compatibility == expected.compatibility
            ) { "Manifest does not match the selected catalog entry" }
        }
        return Inspection(manifest, digest, expected != null, bytes.copyOf())
    }

    /** Read just the manifest-selected source from an already verified immutable archive. */
    internal fun readEntrypoint(inspection: Inspection): ByteArray =
        ZipInputStream(ByteArrayInputStream(inspection.snapshot())).use { zip ->
            while (true) {
                val entry = requireNotNull(zip.nextEntry) { "Missing verified plugin entrypoint" }
                if (entry.name == inspection.manifest.entrypoint) {
                    val source = ByteArrayOutputStream()
                    val buffer = ByteArray(8192)
                    while (true) {
                        val count = zip.read(buffer)
                        if (count < 0) break
                        require(count <= MAX_ENTRYPOINT_BYTES - source.size())
                        source.write(buffer, 0, count)
                    }
                    return@use source.toByteArray().also {
                        require(it.isNotEmpty() && it.none { byte -> byte == 0.toByte() })
                        it.decodeToString(throwOnInvalidSequence = true)
                    }
                }
                zip.closeEntry()
            }
            @Suppress("UNREACHABLE_CODE")
            error("Missing verified plugin entrypoint")
        }

    private fun parseManifest(bytes: ByteArray): Manifest {
        val raw = bytes.decodeToString(throwOnInvalidSequence = true)
        StrictManifestJson.validate(raw)
        val json = JSONObject(raw)
        val id = json.text("id", 64).also { require(idPattern.matches(it)) }
        val version = json.text("version", 64).also { require(versionPattern.matches(it)) }
        val profile = PluginCatalog.compatibility(json)
        require(profile.runtime == PluginRuntime.JAVASCRIPT && PluginPlatform.ANDROID in profile.platforms) {
            "This is not an Android JavaScript package"
        }
        require(!json.has("isolation") || json.opt("isolation") == "sandbox") { "JavaScript requires a sandbox" }
        val entrypoint = json.text("entrypoint", 240).also { require(entrypointPattern.matches(it)) }
        val declared = json.strings("permissions", permissions.size)
        require(declared.all { it in permissions }) { "Unknown plugin permission" }
        val origins = json.strings("network_origins", 32).map(::normalizeOrigin)
        require(origins.size == origins.toSet().size) { "Duplicate network origin" }
        require(origins.isEmpty() || "network" in declared) { "Origins require the network permission" }
        return Manifest(
            id, json.text("name", 160), json.text("author", 160), version,
            if (json.has("description")) json.text("description", 4096, blank = true) else "",
            profile, entrypoint, declared.toSet(), origins.toSet(),
        )
    }

    private fun normalizeOrigin(text: String): String {
        require(originPattern.matches(text)) { "Expected an exact HTTPS origin" }
        val uri = URI(text)
        val host = requireNotNull(uri.host) { "Invalid origin host" }.lowercase(Locale.ROOT)
        require(host.length <= 253 && host.split('.').all(labelPattern::matches) && uri.port in -1..65535 && uri.port != 0) {
            "Invalid origin host or port"
        }
        return "https://$host" + if (uri.port == -1 || uri.port == 443) "" else ":${uri.port}"
    }

    private fun JSONObject.text(key: String, max: Int, blank: Boolean = false): String {
        val value = opt(key) as? String ?: throw IllegalArgumentException("Invalid manifest field: $key")
        require(value.length <= max && (blank || value.isNotBlank()) && value == value.trim() &&
            value.none { it.isISOControl() || Character.getType(it) == Character.FORMAT.toInt() }
        ) { "Invalid manifest text field: $key" }
        return value
    }

    private fun JSONObject.strings(key: String, max: Int): List<String> {
        if (!has(key)) return emptyList()
        val values = getJSONArray(key)
        require(values.length() <= max)
        val members = List(values.length()) { values.opt(it) as? String ?: throw IllegalArgumentException("Invalid manifest array: $key") }
        require(members.toSet().size == members.size) { "Duplicate manifest array entry" }
        return members
    }

    private fun readBounded(input: InputStream): ByteArray {
        val bytes = ByteArrayOutputStream()
        val buffer = ByteArray(8192)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            require(count > 0 && count <= MAX_ARCHIVE_BYTES - bytes.size()) { "Invalid plugin archive size" }
            bytes.write(buffer, 0, count)
        }
        return bytes.toByteArray()
    }

    private data class Member(val size: Int, val crc: Long, val method: Int)

    /**
     * Index a conservative, single-volume ZIP with neither encryption nor ZIP64. Java's streaming
     * reader doesn't expose Unix member types; reject symlinks and special files here.
     */
    private fun indexArchive(bytes: ByteArray): Map<String, Member> {
        fun int16(i: Int): Int {
            require(i >= 0 && i <= bytes.size - 2) { "Truncated ZIP" }
            return (bytes[i].toInt() and 255) or ((bytes[i + 1].toInt() and 255) shl 8)
        }
        fun int32(i: Int): Long = int16(i).toLong() or (int16(i + 2).toLong() shl 16)
        require(bytes.size >= 22)
        val eocd = (bytes.size - 22 downTo maxOf(0, bytes.size - 65557)).firstOrNull {
            int32(it) == 0x06054b50L && it + 22 + int16(it + 20) == bytes.size
        } ?: throw IllegalArgumentException("No ZIP central directory")
        val memberCount = int16(eocd + 10)
        require(int16(eocd + 4) == 0 && int16(eocd + 6) == 0 && int16(eocd + 8) == memberCount &&
            memberCount in 1..MAX_MEMBERS) { "Unsupported ZIP volume or member count" }
        val offset = int32(eocd + 16)
        require(offset + int32(eocd + 12) == eocd.toLong()) { "Invalid ZIP central directory bounds" }
        var cursor = offset.toInt()
        var total = 0
        val result = mutableMapOf<String, Member>()
        val localRanges = mutableListOf<Pair<Int, Int>>()
        val casePaths = mutableMapOf<String, Pair<String, Boolean>>()
        repeat(memberCount) {
            require(cursor in 0..(eocd - 46) && int32(cursor) == 0x02014b50L) { "Invalid ZIP central member" }
            val flags = int16(cursor + 8)
            val method = int16(cursor + 10)
            require(flags and 0x080e == flags && (method == 0 || method == 8) && int16(cursor + 34) == 0) {
                "Unsupported ZIP member flags, method, or disk"
            }
            val nameSize = int16(cursor + 28)
            val nameStart = cursor + 46
            val next = nameStart + nameSize + int16(cursor + 30) + int16(cursor + 32)
            val localOffset = int32(cursor + 42)
            require(nameSize in 1..240 && next <= eocd && localOffset + 30 <= offset) { "Invalid ZIP name or offset" }
            val local = localOffset.toInt()
            require(int32(local) == 0x04034b50L && int16(local + 6) == flags && int16(local + 8) == method &&
                int16(local + 26) == nameSize && localOffset + 30 + nameSize + int16(local + 28) <= offset
            ) { "ZIP local header differs from central member" }
            require((0 until nameSize).all { bytes[local + 30 + it] == bytes[nameStart + it] }) {
                "ZIP local name differs from central member"
            }
            val name = bytes.copyOfRange(nameStart, nameStart + nameSize).decodeToString(throwOnInvalidSequence = true)
            val directory = name.endsWith("/")
            val path = if (directory) name.dropLast(1) else name
            val components = path.split('/')
            require(components.size <= 16 && components.all {
                memberComponent.matches(it) && !it.endsWith('.') && !reserved.matches(it)
            }) { "Unsafe plugin package path" }
            val unixType = (int32(cursor + 38) ushr 28).toInt()
            require(unixType == 0 || unixType == if (directory) 4 else 8) { "Not a regular ZIP member" }
            var prefix = ""
            for ((index, part) in components.withIndex()) {
                prefix = if (prefix.isEmpty()) part else "$prefix/$part"
                val key = prefix.lowercase(Locale.ROOT)
                val value = prefix to (directory || index < components.lastIndex)
                require(casePaths.putIfAbsent(key, value)?.let { it == value } != false) { "Conflicting ZIP paths" }
            }
            val size = int32(cursor + 24)
            val compressedSize = int32(cursor + 20)
            val crc = int32(cursor + 16)
            require(compressedSize <= offset && size <= MAX_EXPANDED_BYTES - total && (!directory || size == 0L)) {
                "Plugin exceeds expansion limits"
            }
            var end = localOffset + 30 + nameSize + int16(local + 28) + compressedSize
            require(end <= offset) { "ZIP member data goes past the local area" }
            if (flags and 8 != 0) {
                require(end + 12 <= offset) { "Truncated ZIP data descriptor" }
                if (int32(end.toInt()) == 0x08074b50L) end += 4
                require(end + 12 <= offset && int32(end.toInt()) == crc &&
                    int32(end.toInt() + 4) == compressedSize && int32(end.toInt() + 8) == size) {
                    "ZIP descriptor differs from central member"
                }
                end += 12
            } else {
                require(int32(local + 14) == crc && int32(local + 18) == compressedSize && int32(local + 22) == size) {
                    "ZIP local sizes differ from central member"
                }
            }
            localRanges += local to end.toInt()
            total += size.toInt()
            require(result.put(name, Member(size.toInt(), crc, method)) == null) { "Duplicate ZIP path" }
            cursor = next
        }
        require(cursor == eocd) { "Extra data in ZIP central directory" }
        var nextLocal = 0
        localRanges.sortedBy { it.first }.forEach { (start, end) ->
            require(start == nextLocal && end > start) { "ZIP contains overlapping or unindexed local members" }
            nextLocal = end
        }
        require(nextLocal.toLong() == offset) { "ZIP contains unindexed local data" }
        return result
    }
}
