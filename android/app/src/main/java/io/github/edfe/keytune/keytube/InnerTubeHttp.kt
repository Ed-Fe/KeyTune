package io.github.edfe.keytune.keytube

import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Os pedidos à API interna do YouTube, iguais para o YouTube Music e para o YouTube comum:
 * só mudam o endereço de origem e o cliente que o site diz ser. Com a sessão da conta, cada
 * pedido vai assinado como o site faz (`SAPISIDHASH`), para a conta escolhida da sessão.
 */
internal object InnerTubeHttp {
    /** Quem o pedido diz ser: o endereço do site e o cliente dele. */
    class Client(val origin: String, val name: String, val id: String, val version: String)

    private const val TIMEOUT_MS = 20_000

    fun post(
        url: String,
        body: JSONObject,
        client: Client,
        session: String?,
        authUser: Int,
        needsAccount: Boolean,
    ): JSONObject = withPublicFallback(session, needsAccount) { send(url, body, client, it, authUser, needsAccount) }

    /**
     * Faz [request] com a sessão. Se o YouTube não a aceita mais e o pedido não precisa da
     * conta, refaz sem ela, como o Windows: o conteúdo público não para porque a sessão venceu.
     */
    internal fun <T> withPublicFallback(session: String?, needsAccount: Boolean, request: (String?) -> T): T = try {
        request(session)
    } catch (exc: KeyTubeException) {
        if (needsAccount || session == null || exc.reason != KeyTubeException.Reason.SIGNED_OUT) throw exc
        request(null)
    }

    private fun send(
        url: String,
        body: JSONObject,
        client: Client,
        session: String?,
        authUser: Int,
        needsAccount: Boolean,
    ): JSONObject {
        val sapisid = session?.let(YouTubeMusicAccount::sapisid)
        if (needsAccount && (session == null || sapisid == null)) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
        val data = body.toString().toByteArray(Charsets.UTF_8)
        val connection = open(url)
        try {
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            sign(connection, client, session, sapisid, authUser)
            connection.setRequestProperty("X-YouTube-Client-Name", client.id)
            connection.setRequestProperty("X-YouTube-Client-Version", client.version)
            connection.setFixedLengthStreamingMode(data.size)
            connection.outputStream.use { it.write(data) }
            check(connection.responseCode, session != null)
            val text = connection.inputStream.use { String(it.readBytes(), Charsets.UTF_8) }
            return JSONObject(text)
        } catch (exc: KeyTubeException) {
            throw exc
        } catch (exc: JSONException) {
            throw KeyTubeException(KeyTubeException.Reason.FAILED, exc)
        } catch (exc: IOException) {
            throw KeyTubeException(KeyTubeException.Reason.NETWORK, exc)
        } finally {
            connection.disconnect()
        }
    }

    /** Um aviso simples (o registro de uma reprodução): só importa se o YouTube aceitou. */
    fun ping(url: String, client: Client, session: String?, authUser: Int) {
        val sapisid = session?.let(YouTubeMusicAccount::sapisid)
        val connection = open(url)
        try {
            connection.requestMethod = "GET"
            sign(connection, client, session, sapisid, authUser)
            check(connection.responseCode, session != null)
            connection.inputStream.use { it.readBytes() }
        } catch (exc: KeyTubeException) {
            throw exc
        } catch (exc: IOException) {
            throw KeyTubeException(KeyTubeException.Reason.NETWORK, exc)
        } finally {
            connection.disconnect()
        }
    }

    private fun open(url: String): HttpURLConnection {
        val connection = try {
            URL(url).openConnection() as HttpURLConnection
        } catch (exc: IOException) {
            throw KeyTubeException(KeyTubeException.Reason.NETWORK, exc)
        }
        connection.connectTimeout = TIMEOUT_MS
        connection.readTimeout = TIMEOUT_MS
        return connection
    }

    private fun sign(connection: HttpURLConnection, client: Client, session: String?, sapisid: String?, authUser: Int) {
        connection.setRequestProperty("User-Agent", StreamHeaders.BROWSER_USER_AGENT)
        if (session != null && sapisid != null) {
            connection.setRequestProperty("Cookie", session)
            connection.setRequestProperty(
                "Authorization",
                YouTubeMusicAccount.authorization(sapisid, System.currentTimeMillis() / 1000, client.origin),
            )
            connection.setRequestProperty("X-Goog-AuthUser", authUser.toString())
        }
        connection.setRequestProperty("Origin", client.origin)
        connection.setRequestProperty("X-Origin", client.origin)
        connection.setRequestProperty("Referer", "${client.origin}/")
    }

    private fun check(code: Int, signed: Boolean) {
        if ((code == 401 || code == 403) && signed) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
        if (code == 429) throw KeyTubeException(KeyTubeException.Reason.BOT_CHECK)
        if (code !in 200..299) throw KeyTubeException(KeyTubeException.Reason.FAILED, IOException("HTTP $code"))
    }
}
