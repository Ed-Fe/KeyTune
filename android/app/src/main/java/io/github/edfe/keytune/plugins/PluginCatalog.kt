package io.github.edfe.keytune.plugins

import java.net.URI
import org.json.JSONObject

/** Pure, bounded schema-1 parser. It does not download, install or activate packages. */
internal object PluginCatalog {
    const val MAX_BYTES = 1024 * 1024
    private const val MAX_ENTRIES = 500
    private val idPattern = Regex("[a-z0-9][a-z0-9._-]{2,63}")
    private val shaPattern = Regex("[0-9a-f]{64}")
    private val profileKeys = setOf("runtime", "platforms", "api_version", "minimum_keytune_version")

    data class Entry(
        val id: String,
        val name: String,
        val author: String,
        val version: String,
        val description: String,
        val downloadUrl: URI,
        val sha256: String,
        val verified: Boolean,
        val compatibility: PluginCompatibility,
    )

    fun parse(bytes: ByteArray): List<Entry> {
        require(bytes.size <= MAX_BYTES) { "Catalog too large" }
        val document = JSONObject(bytes.decodeToString(throwOnInvalidSequence = true))
        require(document.opt("schema_version") == 1) { "Unsupported catalog format" }
        val entries = document.getJSONArray("plugins")
        require(entries.length() <= MAX_ENTRIES) { "Too many catalog entries" }
        val seen = mutableSetOf<String>()
        return List(entries.length()) { index ->
            val entry = entries.getJSONObject(index)
            val id = entry.requiredText("id", 64)
            require(idPattern.matches(id) && seen.add(id)) { "Invalid or duplicate plugin ID" }
            val digest = entry.requiredText("sha256", 64)
            require(shaPattern.matches(digest)) { "Invalid package checksum" }
            val url = URI(entry.requiredText("download_url", 2048))
            require(url.scheme == "https" && url.host != null && url.rawUserInfo == null &&
                url.rawFragment == null && url.port in -1..65535 && url.port != 0
            ) { "Invalid package address" }
            val verified = if (entry.has("verified")) entry.opt("verified") as? Boolean
                ?: throw IllegalArgumentException("Invalid verified flag")
            else false
            Entry(
                id, entry.requiredText("name", 160), entry.requiredText("author", 160),
                entry.requiredText("version", 64),
                if (entry.has("description")) entry.requiredText("description", 4096, allowBlank = true) else "",
                url, digest, verified, compatibility(entry),
            )
        }
    }

    fun compatibility(value: JSONObject): PluginCompatibility {
        val present = profileKeys.count(value::has)
        if (present == 0) return PluginCompatibility.Legacy
        require(present == profileKeys.size) { "Incomplete compatibility profile" }
        val runtime = value.requiredText("runtime", 20)
        val platforms = value.getJSONArray("platforms")
        require(platforms.length() in 1..PluginPlatform.entries.size) { "Invalid platforms" }
        val declared = List(platforms.length()) { index ->
            val name = platforms.opt(index) as? String ?: throw IllegalArgumentException("Invalid platform")
            PluginPlatform.entries.singleOrNull { it.wireName == name }
                ?: throw IllegalArgumentException("Unknown platform")
        }
        require(declared.distinct().size == declared.size) { "Duplicate platform" }
        return PluginCompatibility(
            PluginRuntime.entries.singleOrNull { it.wireName == runtime }
                ?: throw IllegalArgumentException("Unknown runtime"),
            declared.toSet(), value.requiredText("api_version", 64), value.requiredText("minimum_keytune_version", 64),
        )
    }

    private fun JSONObject.requiredText(key: String, maximum: Int, allowBlank: Boolean = false): String {
        val value = opt(key) as? String ?: throw IllegalArgumentException("Missing catalog field: $key")
        require(value.length <= maximum && (allowBlank || value.isNotBlank())) { "Invalid catalog field: $key" }
        return value
    }
}
