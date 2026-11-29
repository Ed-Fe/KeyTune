package io.github.edfe.keytune.keytube

import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Os pedidos da NewPipeExtractor, feitos com o HttpURLConnection do próprio Android (sem
 * outra biblioteca de rede). Não manda cookie de conta: a busca e o áudio são públicos.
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
            val data = request.dataToSend()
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

    private companion object {
        const val TIMEOUT_MS = 20_000
    }
}
