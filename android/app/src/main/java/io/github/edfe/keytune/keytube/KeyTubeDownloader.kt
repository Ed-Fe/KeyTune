package io.github.edfe.keytune.keytube

import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Os pedidos da NewPipeExtractor, feitos com o HttpURLConnection do próprio Android (sem
 * outra biblioteca de rede). A busca e o áudio são públicos, então nada leva o cookie da
 * conta, a não ser quando o YouTube pede para confirmar que não é um robô: aí o pedido do
 * áudio é refeito com a sessão de quem entrou na conta (veja [session]).
 */
class KeyTubeDownloader : Downloader() {
    override fun execute(request: Request): Response {
        val connection = URL(request.url()).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = request.httpMethod()
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.instanceFollowRedirects = true
            connection.setRequestProperty("User-Agent", StreamHeaders.BROWSER_USER_AGENT)
            for ((name, values) in request.headers()) {
                // O Android descompacta o gzip sozinho só quando o pedido não diz o Accept-Encoding.
                if (name.equals("Accept-Encoding", ignoreCase = true) || values.isEmpty()) continue
                connection.setRequestProperty(name, values.first())
                values.drop(1).forEach { connection.addRequestProperty(name, it) }
            }
            session.get()?.let { cookie -> signIn(connection, cookie, request) }
            val data = withSearchParams(request)
            if (data != null) {
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(data.size)
                connection.outputStream.use { it.write(data) }
            }
            val code = connection.responseCode
            if (code == 429) throw ReCaptchaException("reCaptcha challenge requested", request.url())
            val stream = if (code >= 400) connection.errorStream else connection.inputStream
            val body = stream?.use { String(it.readBytes(), Charsets.UTF_8) }
            val headers = connection.headerFields.entries
                .filter { it.key != null }
                .associate { it.key!! to it.value }
            return Response(code, connection.responseMessage, headers, body, connection.url.toString())
        } finally {
            connection.disconnect()
        }
    }

    /**
     * O corpo do pedido; na busca só de lives ([searchParams]), com o filtro de vídeos ao
     * vivo no lugar do de vídeos, que é o único que a biblioteca sabe pedir.
     */
    private fun withSearchParams(request: Request): ByteArray? {
        val data = request.dataToSend() ?: return null
        val params = searchParams.get() ?: return data
        if (!request.url().contains(SEARCH_PATH)) return data
        val body = String(data, Charsets.UTF_8)
        return replaceSearchParams(body, params).toByteArray(Charsets.UTF_8)
    }

    /** Assina o pedido com a sessão, só para o próprio YouTube, nunca para outro endereço. */
    private fun signIn(connection: HttpURLConnection, cookie: String, request: Request) {
        if (connection.url.protocol != "https" || !isYouTube(connection.url.host)) return
        connection.setRequestProperty("Cookie", cookie)
        val sapisid = YouTubeMusicAccount.sapisid(cookie) ?: return
        val origin = request.headers().entries
            .firstOrNull { it.key.equals("Origin", ignoreCase = true) }
            ?.value?.firstOrNull() ?: WEB_ORIGIN
        connection.setRequestProperty(
            "Authorization",
            YouTubeMusicAccount.authorization(sapisid, System.currentTimeMillis() / 1000, origin),
        )
        connection.setRequestProperty("X-Origin", origin)
        connection.setRequestProperty("X-Goog-AuthUser", "0")
    }

    companion object {
        private const val TIMEOUT_MS = 20_000
        private const val WEB_ORIGIN = "https://www.youtube.com"

        /**
         * A sessão da conta para os pedidos desta thread, ou `null` (o normal). Quem refaz um
         * pedido com a conta põe a sessão aqui e tira logo depois.
         */
        internal val session = ThreadLocal<String?>()

        private const val SEARCH_PATH = "/youtubei/v1/search"

        /** O filtro do YouTube para "vídeos, ao vivo" (o mesmo que o site usa no filtro Ao vivo). */
        internal const val LIVE_SEARCH_PARAMS = "EgQQAUAB8AEB"

        /**
         * O filtro que troca o da busca desta thread, ou `null` (o normal). A busca só de
         * lives põe o filtro aqui e tira logo depois.
         */
        internal val searchParams = ThreadLocal<String?>()

        private val PARAMS = Regex("\"params\"\\s*:\\s*\"[^\"]*\"")

        /** Troca o filtro (`params`) de um pedido de busca; sem filtro no pedido, acrescenta. */
        internal fun replaceSearchParams(body: String, params: String): String {
            val value = "\"params\":\"$params\""
            if (PARAMS.containsMatchIn(body)) return PARAMS.replace(body, Regex.escapeReplacement(value))
            val brace = body.lastIndexOf('}')
            if (brace <= 0 || body.contains("\"continuation\"")) return body
            return body.substring(0, brace) + "," + value + body.substring(brace)
        }

        internal fun isYouTube(host: String?): Boolean =
            host != null && (host == "youtube.com" || host.endsWith(".youtube.com"))
    }
}
