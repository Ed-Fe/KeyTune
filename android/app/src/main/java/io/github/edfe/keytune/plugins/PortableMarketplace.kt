package io.github.edfe.keytune.plugins

import io.github.edfe.keytune.net.Http
import io.github.edfe.keytune.plugins.install.PortablePluginPackage
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URI
import java.text.Normalizer
import java.util.Locale
import javax.net.ssl.HttpsURLConnection

/** Public KeyTune catalog transport, not a network capability available to plugins. */
internal object PortableMarketplace {
    const val HOST_API = "3.0"
    private val catalog = URI("https://raw.githubusercontent.com/Ed-Fe/keytune-plugins/main/catalog-v3.json")
    private val releasePath = Regex("/ed-fe/keytune-plugins/releases/download/[a-z0-9._-]+/[a-z0-9._-]+\\.ktplugin", RegexOption.IGNORE_CASE)
    private val pinnedPath = Regex("/ed-fe/keytune-plugins/[a-f0-9]{40}/packages/[a-z0-9._-]+\\.ktplugin", RegexOption.IGNORE_CASE)
    private val assetHosts = setOf("release-assets.githubusercontent.com", "objects.githubusercontent.com")
    private val redirectCodes = setOf(301, 302, 303, 307, 308)
    private val marks = Regex("\\p{M}+")
    private val whitespace = Regex("\\s+")

    fun catalogBytes(): ByteArray = get(catalog, "application/json", PluginCatalog.MAX_BYTES, false)

    fun packageBytes(entry: PluginCatalog.Entry): ByteArray {
        require(isPackageUrl(entry.downloadUrl)) { "Package is not hosted in the KeyTune marketplace repository" }
        return get(entry.downloadUrl, "application/octet-stream", PortablePluginPackage.MAX_ARCHIVE_BYTES, true)
    }

    internal fun isPackageUrl(uri: URI): Boolean {
        if (!safeAddress(uri) || uri.rawQuery != null) return false
        return when (uri.host.lowercase(Locale.ROOT)) {
            "github.com" -> releasePath.matches(uri.rawPath)
            "raw.githubusercontent.com" -> pinnedPath.matches(uri.rawPath)
            else -> false
        }
    }

    internal fun isAssetRedirect(from: URI, to: URI): Boolean =
        safeAddress(to) &&
            (from.host.equals("github.com", ignoreCase = true) || from.host?.lowercase(Locale.ROOT) in assetHosts) &&
            to.host.lowercase(Locale.ROOT) in assetHosts

    private fun safeAddress(uri: URI): Boolean =
        uri.scheme.equals("https", ignoreCase = true) && uri.host != null &&
            uri.port in setOf(-1, 443) && uri.rawUserInfo == null && uri.rawFragment == null

    fun matches(entry: PluginCatalog.Entry, query: String): Boolean {
        val terms = normalized(query).split(whitespace).filter(String::isNotEmpty)
        val index = normalized(listOf(entry.name, entry.description, entry.author, entry.id).joinToString(" "))
        return terms.all { it in index }
    }

    private fun normalized(text: String): String =
        marks.replace(Normalizer.normalize(text.lowercase(Locale.ROOT), Normalizer.Form.NFD), "")

    private fun get(start: URI, accept: String, limit: Int, assetRedirects: Boolean): ByteArray {
        var current = start
        val started = System.nanoTime()
        fun guardTime() {
            if (System.nanoTime() - started > 20_000_000_000L) throw IOException("Marketplace request timed out")
        }
        repeat(4) {
            guardTime()
            val connection = current.toURL().openConnection(java.net.Proxy.NO_PROXY) as HttpsURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.useCaches = false
                connection.connectTimeout = 5_000
                connection.readTimeout = 5_000
                connection.setRequestProperty("User-Agent", Http.USER_AGENT)
                connection.setRequestProperty("Accept", accept)
                val status = connection.responseCode
                if (status in redirectCodes && assetRedirects) {
                    val next = current.resolve(requireNotNull(connection.getHeaderField("Location")))
                    require(isAssetRedirect(current, next)) { "Unapproved marketplace redirect" }
                    current = next
                    return@repeat
                }
                if (status != 200) throw IOException("HTTP $status")
                if (connection.contentLengthLong > limit) throw IOException("Marketplace response too large")
                return connection.inputStream.use { input ->
                    val bytes = ByteArrayOutputStream()
                    val buffer = ByteArray(8 * 1024)
                    while (true) {
                        guardTime()
                        val count = input.read(buffer)
                        if (count == -1) break
                        if (count <= 0 || count > limit - bytes.size()) throw IOException("Marketplace response too large")
                        bytes.write(buffer, 0, count)
                    }
                    bytes.toByteArray()
                }
            } finally {
                connection.disconnect()
            }
        }
        throw IOException("Too many marketplace redirects")
    }
}
