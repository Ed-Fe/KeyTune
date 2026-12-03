package io.github.edfe.keytune.keytube

import io.github.edfe.keytune.core.AudioFormats
import io.github.edfe.keytune.core.AudioLanguage
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.util.Locale

/**
 * O caminho rápido para o áudio de um vídeo, como o YouTube.js faz no Windows: um único pedido
 * ao InnerTube (a API interna do YouTube), como o app do YouTube para óculos de realidade
 * virtual, que devolve os links do áudio já prontos, sem assinatura para decifrar. A
 * NewPipeExtractor faz três pedidos (um deles de quase meio megabyte, com os comentários e
 * os vídeos relacionados) e lê tudo; este faz um de poucos kilobytes.
 *
 * Qualquer coisa fora do esperado devolve `null`, e quem chamou segue pela NewPipeExtractor,
 * que dá os erros certos (vídeo privado, com restrição de idade, pedido de confirmar que não é
 * um robô...).
 *
 * Cada pedido leva o visitante da resposta anterior ([KeyTubeVisitor]), como o app do YouTube.
 * Se mesmo assim o YouTube pedir para confirmar que não é robô, o pedido é refeito uma vez com
 * o visitante novo que veio na resposta.
 */
internal object InnerTubePlayer {
    private const val ENDPOINT = "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false"
    private const val CLIENT_NAME = "ANDROID_VR"
    private const val CLIENT_ID = "28"
    private const val CLIENT_VERSION = "1.61.48"
    private const val TIMEOUT_MS = 8_000
    private const val MAX_RESPONSE_BYTES = 2 * 1024 * 1024

    /** O status do aviso "confirme que você não é um robô" (também o da restrição de idade). */
    private const val LOGIN_REQUIRED = "LOGIN_REQUIRED"

    private val visitor = KeyTubeVisitor()

    fun resolve(videoId: String): KeyTubeExtractor.ResolvedAudio? {
        val sent = visitor.current()
        var response = request(videoId, sent) ?: return null
        if (status(response) == LOGIN_REQUIRED) {
            val retry = visitor.replace(sent, visitorOf(response)) ?: return null
            response = request(videoId, retry) ?: return null
            if (status(response) == LOGIN_REQUIRED) visitor.replace(retry, null)
        }
        if (status(response) != "OK") return null
        visitor.remember(visitorOf(response))
        val streaming = response.optJSONObject("streamingData") ?: return null
        val now = System.currentTimeMillis()
        if (response.optJSONObject("videoDetails")?.optBoolean("isLive") == true) {
            val hls = streaming.optString("hlsManifestUrl").takeIf { it.startsWith("https://") } ?: return null
            return KeyTubeExtractor.ResolvedAudio(hls, StreamHeaders.forUrl(hls), StreamHeaders.expiresAtMs(hls, now), isLive = true)
        }
        val format = AudioFormats.pick(candidates(streaming.optJSONArray("adaptiveFormats")), AudioLanguage.preference) ?: return null
        val url = format.url ?: return null
        if (!url.startsWith("https://") || !StreamHeaders.isVideoServer(URL(url).host)) return null
        val headers = StreamHeaders.forUrl(url)
        if (!plays(url, headers, format.contentLength)) return null
        return KeyTubeExtractor.ResolvedAudio(url, headers, StreamHeaders.expiresAtMs(url, now))
    }

    private fun status(response: JSONObject): String? =
        response.optJSONObject("playabilityStatus")?.optString("status")

    private fun visitorOf(response: JSONObject): String? =
        response.optJSONObject("responseContext")?.optString("visitorData")?.takeIf { it.isNotEmpty() }

    private fun candidates(formats: JSONArray?): List<AudioFormats.Candidate> {
        if (formats == null) return emptyList()
        return (0 until formats.length()).mapNotNull { index ->
            val format = formats.optJSONObject(index) ?: return@mapNotNull null
            val track = format.optJSONObject("audioTrack")
            val url = format.optString("url").takeIf { it.isNotEmpty() }
            val (xtagLanguage, xtagOriginal) = AudioLanguage.fromXtags(url)
            AudioFormats.Candidate(
                itag = format.optInt("itag"),
                mimeType = format.optString("mimeType"),
                bitrate = format.optInt("bitrate"),
                url = url,
                isDefaultTrack = track?.let { if (it.has("audioIsDefault")) it.optBoolean("audioIsDefault") else null },
                isDrc = format.optBoolean("isDrc"),
                contentLength = format.optString("contentLength").toLongOrNull(),
                language = track?.optString("id")?.substringBefore('.')?.takeIf { it.isNotEmpty() } ?: xtagLanguage,
                isOriginal = xtagOriginal ?: track?.optString("displayName")?.takeIf { it.isNotEmpty() }
                    ?.let { it.contains("original", ignoreCase = true) },
            )
        }
    }

    private fun request(videoId: String, visitorData: String?): JSONObject? {
        val locale = Locale.getDefault()
        val client = JSONObject()
            .put("clientName", CLIENT_NAME)
            .put("clientVersion", CLIENT_VERSION)
            .put("deviceMake", "Oculus")
            .put("deviceModel", "Quest 3")
            .put("androidSdkVersion", 32)
            .put("osName", "Android")
            .put("osVersion", "12L")
            .put("hl", locale.language.ifEmpty { "en" })
            .put("gl", locale.country.takeIf { it.length == 2 } ?: "US")
        if (visitorData != null) client.put("visitorData", visitorData)
        val body = JSONObject()
            .put("context", JSONObject().put("client", client))
            .put("videoId", videoId)
            .put("contentCheckOk", true)
            .put("racyCheckOk", true)
            .toString()
            .toByteArray(Charsets.UTF_8)
        val connection = URL(ENDPOINT).openConnection() as HttpURLConnection
        return try {
            connection.requestMethod = "POST"
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.setRequestProperty("User-Agent", StreamHeaders.ANDROID_VR_USER_AGENT)
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setRequestProperty("X-YouTube-Client-Name", CLIENT_ID)
            connection.setRequestProperty("X-YouTube-Client-Version", CLIENT_VERSION)
            if (visitorData != null) connection.setRequestProperty("X-Goog-Visitor-Id", visitorData)
            connection.doOutput = true
            connection.setFixedLengthStreamingMode(body.size)
            connection.outputStream.use { it.write(body) }
            if (connection.responseCode != HttpURLConnection.HTTP_OK) return null
            val bytes = connection.inputStream.use { stream -> readLimited(stream) } ?: return null
            JSONObject(String(bytes, Charsets.UTF_8))
        } catch (_: IOException) {
            null
        } catch (_: org.json.JSONException) {
            null
        } finally {
            connection.disconnect()
        }
    }

    /**
     * Confere que o link toca até o fim, como o Windows: pede o último byte do arquivo (ou o
     * primeiro, sem o tamanho). O servidor às vezes entrega o começo e recusa o resto.
     */
    private fun plays(url: String, headers: Map<String, String>, length: Long?): Boolean {
        val range = if (length != null && length > 0) "bytes=${length - 1}-${length - 1}" else "bytes=0-0"
        val connection = URL(url).openConnection() as HttpURLConnection
        return try {
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
            connection.setRequestProperty("Range", range)
            val ok = connection.responseCode == HttpURLConnection.HTTP_PARTIAL
            if (ok) connection.inputStream.use { it.readBytes() }
            ok
        } catch (_: IOException) {
            false
        } finally {
            connection.disconnect()
        }
    }

    private fun readLimited(stream: java.io.InputStream): ByteArray? {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        while (true) {
            val read = stream.read(buffer)
            if (read < 0) return out.toByteArray()
            out.write(buffer, 0, read)
            if (out.size() > MAX_RESPONSE_BYTES) return null
        }
    }
}
