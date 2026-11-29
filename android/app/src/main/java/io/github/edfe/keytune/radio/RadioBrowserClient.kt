package io.github.edfe.keytune.radio

import android.util.Log
import io.github.edfe.keytune.net.Http
import org.json.JSONArray
import org.json.JSONException
import java.io.IOException

/**
 * Cliente do Radio Browser (radio-browser.info), o diretório comunitário de rádios.
 * O projeto pede um User-Agent que identifique o app e que os servidores sejam
 * descobertos na hora, sorteados para dividir a carga; é o que o KeyTune do Windows faz.
 */
class RadioBrowserClient {
    private var servers: MutableList<String> = mutableListOf()
    private val lock = Any()

    class RadioBrowserException(cause: Throwable?) : IOException(cause)

    private fun discover(): MutableList<String> {
        val names = mutableListOf<String>()
        try {
            val payload = JSONArray(String(Http.get(DISCOVERY_URL, "application/json"), Charsets.UTF_8))
            for (index in 0 until payload.length()) {
                val name = payload.optJSONObject(index)?.optString("name")?.trim().orEmpty()
                if (name.isNotEmpty() && name !in names) names += name
            }
        } catch (exc: IOException) {
            Log.d(TAG, "Server discovery failed", exc)
        } catch (exc: JSONException) {
            Log.d(TAG, "Server discovery failed", exc)
        }
        names.shuffle()
        FALLBACK_SERVERS.filterNot { it in names }.forEach { names += it }
        return names
    }

    private fun candidates(): List<String> = synchronized(lock) {
        if (servers.isEmpty()) servers = discover()
        servers.toList()
    }

    private fun demote(server: String) = synchronized(lock) {
        if (servers.size > 1 && servers.remove(server)) servers += server
    }

    private fun get(path: String, params: Map<String, String> = emptyMap()): String {
        val query = params.filterValues { it.isNotEmpty() }.entries.joinToString("&") { "${it.key}=${Http.encode(it.value)}" }
        var lastError: Exception? = null
        for (server in candidates()) {
            val url = "https://$server/json/$path" + if (query.isEmpty()) "" else "?$query"
            try {
                return String(Http.get(url, "application/json"), Charsets.UTF_8)
            } catch (exc: IOException) {
                Log.d(TAG, "Request to $server failed", exc)
                lastError = exc
                demote(server)
            }
        }
        throw RadioBrowserException(lastError)
    }

    private fun stations(path: String, params: Map<String, String>): List<RadioStation> =
        try {
            val payload = JSONArray(get(path, params))
            (0 until payload.length()).mapNotNull { RadioStation.fromApi(payload.optJSONObject(it)) }
                .distinctBy { it.key }
        } catch (exc: JSONException) {
            throw RadioBrowserException(exc)
        }

    /** Busca por nome; vazio traz as mais ouvidas do país [countryCode]. Roda fora da thread principal. */
    @Throws(IOException::class)
    fun search(name: String, countryCode: String = "", limit: Int = 100): List<RadioStation> =
        stations(
            "stations/search",
            mapOf(
                "name" to name.trim(),
                "countrycode" to countryCode.trim().uppercase(),
                "order" to "clickcount",
                "reverse" to "true",
                "limit" to limit.coerceIn(1, 500).toString(),
                "hidebroken" to "true",
            ),
        )

    /** Avisa o diretório de que a estação foi ouvida; é o que ordena as mais ouvidas. */
    fun countClick(station: RadioStation) {
        if (station.uuid.isEmpty()) return
        try {
            get("url/${Http.encode(station.uuid)}")
        } catch (exc: IOException) {
            Log.d(TAG, "Click count failed", exc)
        }
    }

    private companion object {
        const val TAG = "KeyTuneRadio"
        const val DISCOVERY_URL = "https://all.api.radio-browser.info/json/servers"
        val FALLBACK_SERVERS = listOf(
            "all.api.radio-browser.info",
            "de1.api.radio-browser.info",
            "fi1.api.radio-browser.info",
            "de2.api.radio-browser.info",
        )
    }
}
