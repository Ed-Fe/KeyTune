package io.github.edfe.keytune.net

import io.github.edfe.keytune.BuildConfig
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/** Pedidos HTTP simples, com tempo limite, tamanho máximo e um User-Agent que identifica o app. */
object Http {
    val USER_AGENT = "KeyTune-Android/${BuildConfig.VERSION_NAME} (https://github.com/Ed-Fe/KeyTune)"
    private const val MAX_REDIRECTS = 5

    @Throws(IOException::class)
    fun get(url: String, accept: String = "*/*", maxBytes: Int = 5 * 1024 * 1024, timeoutMs: Int = 15_000): ByteArray {
        var current = URL(url)
        repeat(MAX_REDIRECTS + 1) {
            if (current.protocol != "http" && current.protocol != "https") throw IOException("unsupported protocol")
            val connection = current.openConnection() as HttpURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.connectTimeout = timeoutMs
                connection.readTimeout = timeoutMs
                connection.setRequestProperty("User-Agent", USER_AGENT)
                connection.setRequestProperty("Accept", accept)
                val code = connection.responseCode
                if (code in 300..399) {
                    val location = connection.getHeaderField("Location") ?: throw IOException("redirect without location")
                    current = URL(current, location)
                    return@repeat
                }
                if (code !in 200..299) throw IOException("HTTP $code")
                return connection.inputStream.use { input ->
                    val output = ByteArrayOutputStream()
                    val buffer = ByteArray(16 * 1024)
                    var total = 0
                    while (true) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        total += read
                        if (total > maxBytes) throw IOException("response too large")
                        output.write(buffer, 0, read)
                    }
                    output.toByteArray()
                }
            } finally {
                connection.disconnect()
            }
        }
        throw IOException("too many redirects")
    }

    /**
     * Um POST de formulário, sem seguir redirecionamentos e sem nova tentativa: quem chama
     * decide o que fazer se a resposta não chegar (o envio pode ter sido gravado mesmo assim).
     */
    @Throws(IOException::class)
    fun postForm(url: String, fields: Map<String, String>, accept: String = "application/json", timeoutMs: Int = 15_000): ByteArray {
        val target = URL(url)
        if (target.protocol != "https") throw IOException("unsupported protocol")
        val body = fields.entries.joinToString("&") { "${encode(it.key)}=${encode(it.value)}" }.toByteArray(Charsets.UTF_8)
        val connection = target.openConnection() as HttpURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = timeoutMs
            connection.readTimeout = timeoutMs
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("User-Agent", USER_AGENT)
            connection.setRequestProperty("Accept", accept)
            connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
            connection.setFixedLengthStreamingMode(body.size)
            connection.outputStream.use { it.write(body) }
            val code = connection.responseCode
            if (code !in 200..299) throw IOException("HTTP $code")
            return connection.inputStream.use { it.readBytes() }
        } finally {
            connection.disconnect()
        }
    }

    /**
     * Baixa [url] para [target], seguindo redirecionamentos (os arquivos das releases do GitHub
     * ficam em outro servidor). [onProgress] recebe os bytes baixados e o total, 0 quando o
     * servidor não informa; [isCancelled] interrompe o download, que então lança [IOException].
     */
    @Throws(IOException::class)
    fun download(
        url: String,
        target: java.io.File,
        timeoutMs: Int = 20_000,
        onProgress: (Long, Long) -> Unit = { _, _ -> },
        isCancelled: () -> Boolean = { false },
        /** O tamanho máximo aceito; um arquivo maior é recusado no meio do download. */
        maxBytes: Long = Long.MAX_VALUE,
    ) {
        var current = URL(url)
        repeat(MAX_REDIRECTS + 1) {
            if (current.protocol != "https") throw IOException("unsupported protocol")
            val connection = current.openConnection() as HttpURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.connectTimeout = timeoutMs
                connection.readTimeout = timeoutMs
                connection.setRequestProperty("User-Agent", USER_AGENT)
                connection.setRequestProperty("Accept", "application/octet-stream")
                val code = connection.responseCode
                if (code in 300..399) {
                    val location = connection.getHeaderField("Location") ?: throw IOException("redirect without location")
                    current = URL(current, location)
                    return@repeat
                }
                if (code !in 200..299) throw IOException("HTTP $code")
                val total = connection.contentLengthLong.coerceAtLeast(0)
                if (total > maxBytes) throw IOException("too large")
                connection.inputStream.use { input ->
                    target.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var downloaded = 0L
                        while (true) {
                            if (isCancelled()) throw IOException("cancelled")
                            val read = input.read(buffer)
                            if (read < 0) break
                            output.write(buffer, 0, read)
                            downloaded += read
                            if (downloaded > maxBytes) throw IOException("too large")
                            onProgress(downloaded, total)
                        }
                    }
                }
                return
            } finally {
                connection.disconnect()
            }
        }
        throw IOException("too many redirects")
    }

    fun encode(value: String): String = java.net.URLEncoder.encode(value, "UTF-8")
}
