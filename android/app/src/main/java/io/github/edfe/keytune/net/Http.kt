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

    fun encode(value: String): String = java.net.URLEncoder.encode(value, "UTF-8")
}
