package io.github.edfe.keytune.keytube

import android.content.Context
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale

/**
 * A conta do YouTube Music, pela API interna do site (a mesma que o KeyTune para Windows
 * usa pelo ytmusicapi). O KeyTune guarda só o cookie da sessão, nunca a senha: o usuário
 * entra na página do Google dentro do app, e o cookie fica cifrado em [CookieVault].
 *
 * Sem conta, o KeyTube busca e toca pela [KeyTubeExtractor], e esta mesma API traz o
 * início, o Em alta e Moods e gêneros; a conta traz as playlists, as curtidas e o histórico.
 */
class YouTubeMusicAccount(context: Context) {
    private val vault = CookieVault(context.noBackupFilesDir)

    @Volatile
    private var cookie: String? = null

    @Volatile
    private var loaded = false

    /** O nome da conta, depois de [loadAccountName]; some ao sair da conta. */
    @Volatile
    var accountName: String? = null
        private set

    val isSignedIn: Boolean get() = currentCookie() != null

    /** A sessão guardada, para refazer o pedido do áudio quando o YouTube pede a conta. */
    fun sessionCookie(): String? = currentCookie()

    private fun currentCookie(): String? {
        if (!loaded) {
            synchronized(this) {
                if (!loaded) {
                    cookie = vault.load()
                    loaded = true
                }
            }
        }
        return cookie
    }

    /** Guarda a sessão lida da página de login. Devolve `false` se ela não tem a parte que autentica. */
    fun saveSession(cookieHeader: String): Boolean {
        if (sapisid(cookieHeader) == null) return false
        if (!vault.save(cookieHeader)) return false
        synchronized(this) {
            cookie = cookieHeader
            loaded = true
        }
        return true
    }

    /** Sai da conta: apaga o cookie guardado e a chave que o cifrava. */
    fun signOut() {
        synchronized(this) {
            vault.clear()
            cookie = null
            accountName = null
            loaded = true
        }
    }

    /** Busca o nome da conta, como o Windows mostra em "Conta: nome". Roda fora da thread principal. */
    fun loadAccountName(): String? {
        val response = post(ACCOUNT_MENU_URL, JSONObject().put("context", context()))
        val name = InnerTubeParser.accountName(response).ifEmpty { null }
        if (name != null && isSignedIn) accountName = name
        return name
    }

    /**
     * A página inicial: as seções de recomendações ("Para você", "Ouvir de novo"...). Sem
     * conta, o YouTube Music manda as recomendações gerais, como no Windows.
     */
    fun home(): KeyTubePage = browse("FEmusic_home", shelves = true, needsAccount = false)

    fun libraryPlaylists(): KeyTubePage = browse("FEmusic_liked_playlists", shelves = false)

    fun likedSongs(): KeyTubePage = browse("VLLM", shelves = false)

    fun history(): KeyTubePage = browse("FEmusic_history", shelves = false)

    /** As playlists do Em alta de um país ([country] com duas letras; `ZZ` é o Global). */
    fun charts(country: String): KeyTubePage {
        val body = JSONObject().put("context", context()).put("browseId", "FEmusic_charts")
            .put("formData", JSONObject().put("selectedValues", org.json.JSONArray().put(country)))
        return KeyTubePage(InnerTubeParser.items(post(BROWSE_URL, body, needsAccount = false)).filter { it.kind == KeyTubeItem.Kind.PLAYLIST })
    }

    /** As seções de Moods e gêneros, cada uma com as suas categorias. */
    fun moodCategories(): KeyTubePage {
        val body = JSONObject().put("context", context()).put("browseId", "FEmusic_moods_and_genres")
        return KeyTubePage(InnerTubeParser.moodSections(post(BROWSE_URL, body, needsAccount = false)))
    }

    /** As playlists de uma categoria de Moods e gêneros. */
    fun moodPlaylists(params: String): KeyTubePage {
        val body = JSONObject().put("context", context())
            .put("browseId", "FEmusic_moods_and_genres_category").put("params", params)
        return KeyTubePage(InnerTubeParser.items(post(BROWSE_URL, body, needsAccount = false)).filter { it.kind == KeyTubeItem.Kind.PLAYLIST })
    }

    /** Abre um álbum, uma playlist ou um artista (este, em seções); com a conta, se houver. */
    fun open(browseId: String, kind: KeyTubeItem.Kind): KeyTubePage =
        browse(browseId, shelves = kind == KeyTubeItem.Kind.ARTIST, needsAccount = false)

    private fun browse(browseId: String, shelves: Boolean, needsAccount: Boolean = true): KeyTubePage {
        val body = JSONObject().put("context", context()).put("browseId", browseId)
        return pageOf(post(BROWSE_URL, body, needsAccount), shelves, needsAccount)
    }

    private fun continueWith(next: InnerTubeParser.Continuation, shelves: Boolean, needsAccount: Boolean): KeyTubePage {
        val body = JSONObject().put("context", context())
        val url = if (next.legacy) {
            val token = java.net.URLEncoder.encode(next.token, "UTF-8")
            "$BROWSE_URL&ctoken=$token&continuation=$token&type=next"
        } else {
            body.put("continuation", next.token)
            BROWSE_URL
        }
        return pageOf(post(url, body, needsAccount), shelves, needsAccount)
    }

    private fun pageOf(response: JSONObject, shelves: Boolean, needsAccount: Boolean): KeyTubePage {
        if (needsAccount && InnerTubeParser.isLoggedIn(response) == false) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
        val items = if (shelves) InnerTubeParser.shelves(response) else InnerTubeParser.items(response)
        val next = InnerTubeParser.continuation(response)
        return KeyTubePage(items, next?.let { token -> { continueWith(token, shelves, needsAccount) } })
    }

    private fun context(): JSONObject {
        val locale = Locale.getDefault()
        val client = JSONObject()
            .put("clientName", CLIENT_NAME)
            .put("clientVersion", CLIENT_VERSION)
            .put("hl", locale.language.ifEmpty { "en" })
        locale.country.takeIf { it.length == 2 }?.let { client.put("gl", it) }
        return JSONObject().put("client", client).put("user", JSONObject())
    }

    /**
     * Um pedido à API interna. Com a conta, vai assinado com a sessão; sem ela, só o que não
     * precisa de conta ([needsAccount] falso: início, Em alta, Moods e gêneros, álbuns e
     * playlists públicos) vai sem cookie.
     */
    private fun post(url: String, body: JSONObject, needsAccount: Boolean = true): JSONObject {
        val session = currentCookie()
        val sapisid = session?.let(::sapisid)
        if (needsAccount && (session == null || sapisid == null)) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
        val data = body.toString().toByteArray(Charsets.UTF_8)
        val connection = try {
            URL(url).openConnection() as HttpURLConnection
        } catch (exc: IOException) {
            throw KeyTubeException(KeyTubeException.Reason.NETWORK, exc)
        }
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setRequestProperty("User-Agent", StreamHeaders.BROWSER_USER_AGENT)
            if (session != null && sapisid != null) {
                connection.setRequestProperty("Cookie", session)
                connection.setRequestProperty("Authorization", authorization(sapisid, System.currentTimeMillis() / 1000))
                connection.setRequestProperty("X-Goog-AuthUser", "0")
            }
            connection.setRequestProperty("Origin", ORIGIN)
            connection.setRequestProperty("X-Origin", ORIGIN)
            connection.setRequestProperty("Referer", "$ORIGIN/")
            connection.setRequestProperty("X-YouTube-Client-Name", CLIENT_ID)
            connection.setRequestProperty("X-YouTube-Client-Version", CLIENT_VERSION)
            connection.setFixedLengthStreamingMode(data.size)
            connection.outputStream.use { it.write(data) }
            val code = connection.responseCode
            if ((code == 401 || code == 403) && session != null) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
            if (code == 429) throw KeyTubeException(KeyTubeException.Reason.BOT_CHECK)
            if (code !in 200..299) throw KeyTubeException(KeyTubeException.Reason.FAILED, IOException("HTTP $code"))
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

    companion object {
        const val ORIGIN = "https://music.youtube.com"

        /** A página de login do Google que volta para o YouTube Music. */
        const val SIGN_IN_URL = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"

        private const val ACCOUNT_MENU_URL = "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false"
        private const val BROWSE_URL = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false"
        private const val CLIENT_NAME = "WEB_REMIX"
        private const val CLIENT_ID = "67"
        private const val CLIENT_VERSION = "1.20251119.01.00"
        private const val TIMEOUT_MS = 20_000

        /** O valor do cookie que assina os pedidos (`SAPISID`, ou o `__Secure-3PAPISID`). */
        fun sapisid(cookieHeader: String): String? {
            val cookies = cookieHeader.split(';').associate { part ->
                part.substringBefore('=').trim() to part.substringAfter('=', "").trim()
            }
            return cookies["SAPISID"]?.takeIf { it.isNotEmpty() }
                ?: cookies["__Secure-3PAPISID"]?.takeIf { it.isNotEmpty() }
        }

        /** Os endereços cujos cookies formam a sessão: o YouTube Music e o YouTube. */
        val SESSION_ORIGINS = listOf(ORIGIN, "https://www.youtube.com")

        /**
         * Junta os cookies de vários endereços num cabeçalho só, sem repetir nomes: vale o
         * primeiro que aparecer, e os vazios ficam de fora.
         */
        fun mergeCookies(headers: List<String?>): String {
            val merged = LinkedHashMap<String, String>()
            for (header in headers) {
                header.orEmpty().split(';').forEach { part ->
                    val name = part.substringBefore('=').trim()
                    if (name.isNotEmpty() && name !in merged) merged[name] = part.substringAfter('=', "").trim()
                }
            }
            return merged.entries.joinToString("; ") { (name, value) -> "$name=$value" }
        }

        /**
         * Se o navegador do login já chegou a uma página do YouTube (music, www, m ou outro),
         * depois das páginas do Google e dos passos `/signin` que ainda gravam cookies.
         */
        fun isYouTubePage(url: String?): Boolean {
            val uri = runCatching { java.net.URI(url ?: return false) }.getOrNull() ?: return false
            if (uri.scheme != "https") return false
            val host = uri.host?.lowercase() ?: return false
            if (host != "youtube.com" && !host.endsWith(".youtube.com")) return false
            if (host == "accounts.youtube.com") return false
            return !uri.path.orEmpty().startsWith("/signin")
        }

        /** O cabeçalho que o site manda: `SAPISIDHASH <hora>_<sha1 de "hora sapisid origem">`. */
        fun authorization(sapisid: String, epochSeconds: Long, origin: String = ORIGIN): String {
            val digest = MessageDigest.getInstance("SHA-1").digest("$epochSeconds $sapisid $origin".toByteArray(Charsets.UTF_8))
            val hex = digest.joinToString("") { "%02x".format(it) }
            return "SAPISIDHASH ${epochSeconds}_$hex"
        }
    }
}
