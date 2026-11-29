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

    /**
     * Uma página de rádios, como o KeyTune para Windows pede: das mais ouvidas para as
     * menos (ou por nome, com [byName]), filtrada por nome, país, estado, gênero ou idioma.
     * Roda fora da thread principal.
     */
    @Throws(IOException::class)
    fun searchStations(
        name: String = "",
        countryCode: String = "",
        state: String = "",
        tag: String = "",
        language: String = "",
        byName: Boolean = false,
        offset: Int = 0,
        limit: Int = PAGE_SIZE,
    ): RadioPage {
        val count = limit.coerceIn(1, 500)
        val raw = get(
            "stations/search",
            mapOf(
                "name" to name.trim(),
                "countrycode" to countryCode.trim().uppercase(),
                "state" to state.trim(),
                "tag" to tag.trim(),
                "tagExact" to if (tag.isNotBlank()) "true" else "",
                "language" to language.trim(),
                "languageExact" to if (language.isNotBlank()) "true" else "",
                "order" to if (byName) "name" else "clickcount",
                "reverse" to if (byName) "false" else "true",
                "offset" to offset.coerceAtLeast(0).toString(),
                "limit" to count.toString(),
                "hidebroken" to "true",
            ),
        )
        return try {
            val payload = JSONArray(raw)
            val stations = (0 until payload.length()).mapNotNull { RadioStation.fromApi(payload.optJSONObject(it)) }.distinctBy { it.key }
            RadioPage(stations, hasMore = payload.length() >= count)
        } catch (exc: JSONException) {
            throw RadioBrowserException(exc)
        }
    }

    /** Busca por nome; vazio traz as mais ouvidas do país [countryCode]. */
    @Throws(IOException::class)
    fun search(name: String, countryCode: String = "", limit: Int = PAGE_SIZE): List<RadioStation> =
        searchStations(name = name, countryCode = countryCode, limit = limit).stations

    /** Os países do diretório, em ordem alfabética, com o código e quantas rádios têm. */
    @Throws(IOException::class)
    fun countries(): List<RadioGroup> =
        groups("countries", order = "name", reverse = false, limit = GROUP_LIMIT) { item ->
            val code = item.optString("iso_3166_1").trim().uppercase()
            if (code.length == 2) code else null
        }

    /** Os estados ou regiões de um país; o diretório os pede pelo nome do país, como ele o escreve. */
    @Throws(IOException::class)
    fun states(countryName: String): List<RadioGroup> =
        groups("states/${Http.encode(countryName.trim()).replace("+", "%20")}/", order = "name", reverse = false, limit = GROUP_LIMIT) { "" }

    /** Os gêneros, dos que têm mais rádios para os que têm menos. */
    @Throws(IOException::class)
    fun tags(offset: Int, limit: Int = PAGE_SIZE): List<RadioGroup> =
        groups("tags", order = "stationcount", reverse = true, offset = offset, limit = limit) { "" }

    /** Todas as grafias de idioma do diretório; [RadioLanguages] junta as que são o mesmo idioma. */
    @Throws(IOException::class)
    fun languages(): List<RadioGroup> =
        groups("languages", order = "stationcount", reverse = true, limit = LANGUAGE_LIMIT) { item ->
            item.optString("iso_639").trim().lowercase()
        }

    private fun groups(
        path: String,
        order: String,
        reverse: Boolean,
        offset: Int = 0,
        limit: Int,
        code: (org.json.JSONObject) -> String?,
    ): List<RadioGroup> = try {
        val payload = JSONArray(
            get(
                path,
                mapOf(
                    "order" to order,
                    "reverse" to reverse.toString(),
                    "offset" to offset.coerceAtLeast(0).toString(),
                    "limit" to limit.toString(),
                    "hidebroken" to "true",
                ),
            ),
        )
        (0 until payload.length()).mapNotNull { index ->
            val item = payload.optJSONObject(index) ?: return@mapNotNull null
            val name = item.optString("name").trim()
            val itemCode = code(item) ?: return@mapNotNull null
            if (name.isEmpty()) null else RadioGroup(name, item.optInt("stationcount").coerceAtLeast(0), itemCode)
        }
    } catch (exc: JSONException) {
        throw RadioBrowserException(exc)
    }

    /** As rádios do diretório com este endereço de stream; serve para não cadastrar a mesma duas vezes. */
    @Throws(IOException::class)
    fun stationsByUrl(url: String): List<RadioStation> = try {
        val payload = JSONArray(get("stations/byurl", mapOf("url" to url.trim())))
        (0 until payload.length()).mapNotNull { index ->
            val item = payload.optJSONObject(index) ?: return@mapNotNull null
            RadioStation.fromApi(item) ?: RadioStation(name = item.optString("name").trim(), streamUrl = url)
        }
    } catch (exc: JSONException) {
        throw RadioBrowserException(exc)
    }

    /**
     * Publica uma rádio no diretório, num pedido só, no primeiro espelho: um tempo esgotado
     * pode ter gravado a rádio, e repetir noutro criaria uma duplicata, como no Windows.
     * Devolve se o diretório aceitou e a mensagem dele.
     */
    @Throws(IOException::class)
    fun addStation(submission: RadioSubmission): Pair<Boolean, String> {
        val server = candidates().firstOrNull() ?: throw RadioBrowserException(null)
        val response = Http.postForm("https://$server/json/add", submission.fields())
        return try {
            val payload = org.json.JSONObject(String(response, Charsets.UTF_8))
            (payload.optString("ok").trim().equals("true", ignoreCase = true)) to payload.optString("message").trim()
        } catch (exc: JSONException) {
            false to ""
        }
    }

    /** Vota na rádio no diretório; devolve se o voto foi aceito e a mensagem dele. */
    @Throws(IOException::class)
    fun vote(station: RadioStation): Pair<Boolean, String> {
        if (station.uuid.isEmpty()) return false to ""
        return try {
            val payload = org.json.JSONObject(get("vote/${Http.encode(station.uuid)}"))
            (payload.optString("ok").trim().equals("true", ignoreCase = true)) to payload.optString("message").trim()
        } catch (exc: JSONException) {
            throw RadioBrowserException(exc)
        }
    }

    /** Avisa o diretório de que a estação foi ouvida; é o que ordena as mais ouvidas. */
    fun countClick(station: RadioStation) {
        if (station.uuid.isEmpty()) return
        try {
            get("url/${Http.encode(station.uuid)}")
        } catch (exc: IOException) {
            Log.d(TAG, "Click count failed", exc)
        }
    }

    companion object {
        /** Quantas rádios cada página traz; descer até o fim carrega a próxima. */
        const val PAGE_SIZE = 100
        private const val GROUP_LIMIT = 500
        /** O diretório tem algumas centenas de grafias de idioma; a lista vem inteira. */
        private const val LANGUAGE_LIMIT = 5000
        private const val TAG = "KeyTuneRadio"
        private const val DISCOVERY_URL = "https://all.api.radio-browser.info/json/servers"
        private val FALLBACK_SERVERS = listOf(
            "all.api.radio-browser.info",
            "de1.api.radio-browser.info",
            "fi1.api.radio-browser.info",
            "de2.api.radio-browser.info",
        )
    }
}
