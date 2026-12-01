package io.github.edfe.keytune.keytube

import io.github.edfe.keytune.net.Http
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/**
 * Os pedidos ao SponsorBlock (sponsor.ajay.app), como no KeyTune para Windows: os trechos
 * de um vídeo, contar um pulo, enviar um trecho novo e votar. Os dados são da comunidade
 * SponsorBlock, sob a licença CC BY-NC-SA 4.0.
 */
object SponsorBlockClient {
    private const val API_URL = "https://sponsor.ajay.app/api"
    private const val TIMEOUT_MS = 8_000
    private const val REASON_MAX_LENGTH = 200
    private const val CACHE_SIZE = 20

    /** Uma recusa que vale contar ao usuário; [code] 0 é falha de rede. */
    class SponsorBlockException(val code: Int, val reason: String = "", cause: Throwable? = null) : Exception("SponsorBlock $code", cause)

    private val cache = object : LinkedHashMap<String, List<SponsorBlockSegments.Segment>>(CACHE_SIZE, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<SponsorBlockSegments.Segment>>?): Boolean = size > CACHE_SIZE
    }

    /**
     * Os trechos de [videoId] nas [categories]. Lista vazia quando o vídeo não tem trechos;
     * `null` quando a rede ou o servidor falham, para quem chamou tentar de novo mais tarde.
     */
    fun segments(videoId: String, categories: Collection<String>): List<SponsorBlockSegments.Segment>? {
        val wanted = SponsorBlockSegments.normalize(categories)
        if (videoId.isBlank() || wanted.isEmpty()) return emptyList()
        val cacheKey = videoId + "|" + wanted.joinToString(",")
        synchronized(cache) { cache[cacheKey] }?.let { return it }
        val params = linkedMapOf(
            "categories" to JSONArray(wanted).toString(),
            "actionTypes" to JSONArray(SponsorBlockSegments.ACTION_TYPES).toString(),
        )
        val found = try {
            val text = request("skipSegments/${SponsorBlockSegments.hashPrefix(videoId)}", params, "GET")
            SponsorBlockSegments.parse(text, videoId, wanted)
        } catch (exc: SponsorBlockException) {
            // 404 é a resposta normal para "nenhum vídeo com esse prefixo tem trechos".
            if (exc.code == HttpURLConnection.HTTP_NOT_FOUND) emptyList() else return null
        }
        synchronized(cache) { cache[cacheKey] = found }
        return found
    }

    /** Conta um pulo para o trecho; é o que mostra aos autores que o trecho ajudou. Sem erro. */
    fun reportSkip(uuid: String) {
        if (uuid.isEmpty()) return
        try {
            request("viewedVideoSponsorTime", mapOf("UUID" to uuid), "POST")
        } catch (_: SponsorBlockException) {
        }
    }

    /** Envia um trecho novo (como pular); levanta [SponsorBlockException] quando não dá. */
    fun submit(videoId: String, userId: String, startMs: Long, endMs: Long, category: String, durationMs: Long) {
        require(category in SponsorBlockSegments.CATEGORIES)
        val segment = JSONObject()
            .put("segment", JSONArray().put(seconds(startMs)).put(seconds(endMs)))
            .put("category", category)
            .put("actionType", SponsorBlockSegments.ACTION_SKIP)
        val body = JSONObject()
            .put("videoID", videoId)
            .put("userID", userId)
            .put("userAgent", Http.USER_AGENT)
            .put("segments", JSONArray().put(segment))
        if (durationMs > 0) body.put("videoDuration", seconds(durationMs))
        request("skipSegments", emptyMap(), "POST", body)
    }

    /** Vota a favor ([up]) ou contra um trecho. */
    fun vote(uuid: String, userId: String, up: Boolean) {
        request("voteOnSponsorTime", mapOf("UUID" to uuid, "userID" to userId, "type" to if (up) "1" else "0"), "POST")
    }

    private fun seconds(ms: Long): Double = Math.round(ms.toDouble()) / 1000.0

    private fun request(path: String, params: Map<String, String>, method: String, body: JSONObject? = null): String {
        val url = StringBuilder("$API_URL/$path")
        params.entries.forEachIndexed { index, (key, value) ->
            url.append(if (index == 0) '?' else '&').append(key).append('=').append(URLEncoder.encode(value, "UTF-8"))
        }
        val connection = try {
            URL(url.toString()).openConnection() as HttpURLConnection
        } catch (exc: IOException) {
            throw SponsorBlockException(0, cause = exc)
        }
        try {
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.requestMethod = method
            connection.setRequestProperty("Accept", "application/json")
            connection.setRequestProperty("User-Agent", Http.USER_AGENT)
            if (body != null) {
                val data = body.toString().toByteArray(Charsets.UTF_8)
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/json")
                connection.setFixedLengthStreamingMode(data.size)
                connection.outputStream.use { it.write(data) }
            } else if (method == "POST") {
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(0)
                connection.outputStream.close()
            }
            val code = connection.responseCode
            if (code !in 200..299) throw SponsorBlockException(code, reasonOf(connection))
            return connection.inputStream.use { String(it.readBytes(), Charsets.UTF_8) }
        } catch (exc: SponsorBlockException) {
            throw exc
        } catch (exc: IOException) {
            throw SponsorBlockException(0, cause = exc)
        } finally {
            connection.disconnect()
        }
    }

    /** O motivo em texto que o servidor manda junto com a recusa, se houver. */
    private fun reasonOf(connection: HttpURLConnection): String {
        val text = try {
            connection.errorStream?.use { String(it.readBytes(), Charsets.UTF_8) }.orEmpty().trim()
        } catch (_: IOException) {
            ""
        }
        if (text.isEmpty() || text.first() in "{[<") return ""
        return text.take(REASON_MAX_LENGTH)
    }
}
