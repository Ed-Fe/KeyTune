package io.github.edfe.keytune.lyrics

import android.util.Log
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.core.Lrc
import io.github.edfe.keytune.core.LyricsMatch
import io.github.edfe.keytune.keytube.InnerTubeParser
import io.github.edfe.keytune.keytube.StreamHeaders
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Locale

/**
 * A busca de letras, como o `lyrics/service.py` do Windows: primeiro o LRCLIB (rápido, e
 * com a letra sincronizada quando ele tem), depois o YouTube Music (mais músicas, só a
 * letra simples). Roda fora da thread principal e nunca lança exceção: o [Result] diz o
 * que mostrar.
 */
object LyricsService {
    enum class Status { FOUND, NOT_FOUND, INSTRUMENTAL, NETWORK_ERROR }

    enum class Source { LRCLIB, YOUTUBE_MUSIC }

    /**
     * O que a busca achou. [lines] são as linhas da letra; com [synced], cada uma tem o seu
     * tempo e a tela acompanha a música.
     */
    data class Result(
        val status: Status,
        val lines: List<Lrc.Line> = emptyList(),
        val synced: Boolean = false,
        val source: Source? = null,
        val foundTitle: String = "",
        val foundArtist: String = "",
    )

    private const val TAG = "KeyTuneLyrics"
    private const val LRCLIB_GET = "https://lrclib.net/api/get"
    private const val LRCLIB_SEARCH = "https://lrclib.net/api/search"
    private const val TIMEOUT_MS = 8_000
    private const val MAX_BYTES = 2 * 1024 * 1024

    private class NetworkException(message: String) : IOException(message)

    /**
     * Busca a letra de [artist] e [title]. [durationMs] ajuda o LRCLIB a achar a versão certa.
     * [onSlowEngine] avisa antes de ir ao YouTube Music, que demora mais.
     */
    fun fetch(artist: String, title: String, durationMs: Long?, onSlowEngine: () -> Unit = {}): Result {
        val cleanArtist = artist.trim()
        val cleanTitle = title.trim()
        if (cleanArtist.isEmpty() && cleanTitle.isEmpty()) return Result(Status.NOT_FOUND)

        var lrclibOffline = false
        val record = try {
            lrclib(cleanArtist, cleanTitle, LyricsMatch.validDurationSeconds(durationMs))
        } catch (exc: NetworkException) {
            Log.d(TAG, "LRCLIB unreachable", exc)
            lrclibOffline = true
            null
        }

        if (record != null) {
            if (record.instrumental && !record.hasLyrics) return Result(Status.INSTRUMENTAL, source = Source.LRCLIB)
            val synced = Lrc.parse(record.syncedLyrics)
            if (synced.isNotEmpty()) {
                return Result(Status.FOUND, synced, true, Source.LRCLIB, record.trackName, record.artistName)
            }
            if (record.plainLyrics.isNotBlank()) {
                return Result(Status.FOUND, plainLines(record.plainLyrics), false, Source.LRCLIB, record.trackName, record.artistName)
            }
        }

        onSlowEngine()
        val youTube = try {
            youTubeMusic("$cleanArtist $cleanTitle".trim())
        } catch (exc: Exception) {
            // Como no Windows, uma falha do YouTube Music é só "não achou".
            Log.d(TAG, "YouTube Music lyrics failed", exc)
            null
        }
        if (youTube != null) return youTube
        // O YouTube Music engole os próprios erros; o LRCLIB fora do ar é o sinal de que o
        // celular está sem internet, e não de que a música não tem letra.
        return Result(if (lrclibOffline) Status.NETWORK_ERROR else Status.NOT_FOUND)
    }

    private fun plainLines(text: String): List<Lrc.Line> =
        text.replace("\r\n", "\n").replace('\r', '\n').trimEnd().split('\n').map { Lrc.Line(-1, it.trim()) }

    // --- LRCLIB ----------------------------------------------------------------

    /** Do pedido mais preciso ao mais amplo, no máximo três seguidos, como no Windows. */
    private fun lrclib(artist: String, title: String, durationSeconds: Double?): LyricsMatch.Record? {
        if (artist.isNotEmpty() && title.isNotEmpty() && durationSeconds != null) {
            val (code, body) = getJson(
                LRCLIB_GET,
                mapOf(
                    "track_name" to title,
                    "artist_name" to artist,
                    "duration" to LyricsMatch.roundedSeconds(durationSeconds).toString(),
                ),
            )
            val record = if (code == 200) (body as? JSONObject)?.let(::record) else null
            if (record != null && (record.instrumental || record.hasLyrics)) return record
        }
        if (title.isNotEmpty()) {
            val params = buildMap {
                put("track_name", title)
                if (artist.isNotEmpty()) put("artist_name", artist)
            }
            search(params, durationSeconds)?.let { return it }
        }
        val query = listOf(artist, LyricsMatch.cleanTitle(title)).filter { it.isNotEmpty() }.joinToString(" ")
        return if (query.isNotEmpty()) search(mapOf("q" to query), durationSeconds) else null
    }

    private fun search(params: Map<String, String>, durationSeconds: Double?): LyricsMatch.Record? {
        val (code, body) = getJson(LRCLIB_SEARCH, params)
        val array = body as? JSONArray
        if (code != 200 || array == null) return null
        val records = (0 until array.length()).map { array.optJSONObject(it)?.let(::record) }
        return LyricsMatch.chooseBest(records, durationSeconds)
    }

    private fun record(json: JSONObject): LyricsMatch.Record = LyricsMatch.Record(
        trackName = json.optString("trackName").ifEmpty { json.optString("name") }.trim(),
        artistName = json.optString("artistName").trim(),
        plainLyrics = json.optStringOrEmpty("plainLyrics"),
        syncedLyrics = json.optStringOrEmpty("syncedLyrics"),
        instrumental = json.optBoolean("instrumental", false),
        durationSeconds = json.optDouble("duration", 0.0).takeIf { !it.isNaN() } ?: 0.0,
    )

    /** `optString` devolve "null" para um valor nulo do JSON; aqui ele vira vazio. */
    private fun JSONObject.optStringOrEmpty(name: String): String = if (isNull(name)) "" else optString(name)

    /**
     * `(código, resposta)`. Um 404 é uma resposta ("não achou"); sem conexão, tempo
     * esgotado, 429 ou erro do servidor lançam [NetworkException].
     */
    private fun getJson(url: String, params: Map<String, String>): Pair<Int, Any?> {
        val query = params.entries.joinToString("&") { "${encode(it.key)}=${encode(it.value)}" }
        val connection = try {
            URL("$url?$query").openConnection() as HttpURLConnection
        } catch (exc: IOException) {
            throw NetworkException(exc.message ?: "open")
        }
        try {
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            // O LRCLIB pede que o programa se identifique com nome, versão e um link.
            connection.setRequestProperty("User-Agent", "KeyTune-Android/${BuildConfig.VERSION_NAME} (https://github.com/Ed-Fe/KeyTune)")
            connection.setRequestProperty("Accept", "application/json")
            val code = connection.responseCode
            if (code == 429 || code >= 500) throw NetworkException("HTTP $code")
            if (code != 200) return code to null
            val text = connection.inputStream.use { readLimited(it) }
            return code to try {
                val trimmed = text.trimStart()
                if (trimmed.startsWith("[")) JSONArray(trimmed) else JSONObject(trimmed)
            } catch (exc: JSONException) {
                null
            }
        } catch (exc: NetworkException) {
            throw exc
        } catch (exc: IOException) {
            throw NetworkException(exc.message ?: "io")
        } finally {
            connection.disconnect()
        }
    }

    private fun readLimited(input: java.io.InputStream): String {
        val output = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        var total = 0
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            total += read
            if (total > MAX_BYTES) throw IOException("response too large")
            output.write(buffer, 0, read)
        }
        return output.toString("UTF-8")
    }

    private fun encode(value: String): String = URLEncoder.encode(value, "UTF-8")

    // --- YouTube Music ---------------------------------------------------------

    private const val YTM_SEARCH = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false"
    private const val YTM_NEXT = "https://music.youtube.com/youtubei/v1/next?prettyPrint=false"
    private const val YTM_BROWSE = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false"
    private const val YTM_CLIENT_NAME = "WEB_REMIX"
    private const val YTM_CLIENT_ID = "67"
    private const val YTM_CLIENT_VERSION = "1.20251119.01.00"
    /** O filtro "Músicas" da busca do YouTube Music (o mesmo do ytmusicapi). */
    private const val YTM_SONGS_PARAMS = "EgWKAQIIAWoMEA4QChADEAQQCRAF"

    /**
     * Como o ytmusicapi no Windows: a primeira música da busca, a aba Letra da página dela
     * e o texto dessa aba. Sem conta: a letra não precisa dela.
     */
    private fun youTubeMusic(query: String): Result? {
        if (query.isBlank()) return null
        val results = ytmPost(YTM_SEARCH, JSONObject().put("query", query).put("params", YTM_SONGS_PARAMS))
        val song = InnerTubeParser.items(results).firstOrNull { it.videoId != null } ?: return null
        val next = ytmPost(YTM_NEXT, JSONObject().put("videoId", song.videoId))
        val browseId = lyricsBrowseId(next) ?: return null
        val page = ytmPost(YTM_BROWSE, JSONObject().put("browseId", browseId))
        val text = lyricsText(page)?.takeIf { it.isNotBlank() } ?: return null
        return Result(Status.FOUND, plainLines(text), false, Source.YOUTUBE_MUSIC, song.title, song.artist)
    }

    /** O browseId da aba Letra (começa com `MPLY`), quando a música tem letra. */
    private fun lyricsBrowseId(root: JSONObject): String? {
        var found: String? = null
        walk(root) { key, value ->
            if (found == null && key == "browseEndpoint") {
                val id = value.optString("browseId")
                if (id.startsWith("MPLY")) found = id
            }
        }
        return found
    }

    /** O texto da letra: o `description` do `musicDescriptionShelfRenderer`. */
    private fun lyricsText(root: JSONObject): String? {
        var found: String? = null
        walk(root) { key, value ->
            if (found == null && key == "musicDescriptionShelfRenderer") {
                found = InnerTubeParser.text(value.optJSONObject("description")).ifEmpty { null }
            }
        }
        return found
    }

    private fun walk(node: Any?, visit: (String, JSONObject) -> Unit) {
        when (node) {
            is JSONObject -> {
                val keys = node.keys()
                while (keys.hasNext()) {
                    val key = keys.next()
                    val child = node.opt(key)
                    if (child is JSONObject) visit(key, child)
                    walk(child, visit)
                }
            }
            is JSONArray -> for (i in 0 until node.length()) walk(node.opt(i), visit)
        }
    }

    private fun ytmPost(url: String, body: JSONObject): JSONObject {
        val locale = Locale.getDefault()
        val client = JSONObject()
            .put("clientName", YTM_CLIENT_NAME)
            .put("clientVersion", YTM_CLIENT_VERSION)
            .put("hl", locale.language.ifEmpty { "en" })
        locale.country.takeIf { it.length == 2 }?.let { client.put("gl", it) }
        body.put("context", JSONObject().put("client", client).put("user", JSONObject()))
        val data = body.toString().toByteArray(Charsets.UTF_8)
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setRequestProperty("User-Agent", StreamHeaders.BROWSER_USER_AGENT)
            connection.setRequestProperty("Origin", YouTubeMusicAccount.ORIGIN)
            connection.setRequestProperty("X-Origin", YouTubeMusicAccount.ORIGIN)
            connection.setRequestProperty("Referer", "${YouTubeMusicAccount.ORIGIN}/")
            connection.setRequestProperty("X-YouTube-Client-Name", YTM_CLIENT_ID)
            connection.setRequestProperty("X-YouTube-Client-Version", YTM_CLIENT_VERSION)
            connection.setFixedLengthStreamingMode(data.size)
            connection.outputStream.use { it.write(data) }
            val code = connection.responseCode
            if (code !in 200..299) throw IOException("HTTP $code")
            return JSONObject(connection.inputStream.use { readLimited(it) })
        } finally {
            connection.disconnect()
        }
    }
}
