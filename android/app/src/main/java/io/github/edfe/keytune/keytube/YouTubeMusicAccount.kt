package io.github.edfe.keytune.keytube

import android.content.Context
import io.github.edfe.keytune.core.KeyTubeAccounts
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.security.MessageDigest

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
    private val cacheDir = context.cacheDir

    @Volatile
    private var state: KeyTubeAccounts? = null

    /** O nome da conta em uso; `null` enquanto não se sabe ou sem conta. */
    val accountName: String? get() = active()?.name?.ifEmpty { null }

    val isSignedIn: Boolean get() = active() != null

    /** As contas guardadas no aparelho, na ordem em que foram conectadas. */
    val accounts: List<KeyTubeAccounts.Account> get() = load().accounts

    /** O id da conta em uso. */
    val activeId: String? get() = active()?.id

    /** Qual das contas Google da sessão em uso responde (`X-Goog-AuthUser`). */
    val authUser: Int get() = active()?.authUser ?: 0

    /** A conta ativa, para guardar à parte o que é de cada uma; nulo sem conta. */
    val activeAccountId: String? get() = active()?.id

    /** A sessão guardada, para refazer o pedido do áudio quando o YouTube pede a conta. */
    fun sessionCookie(): String? = active()?.cookie

    private fun active(): KeyTubeAccounts.Account? = load().active

    private fun load(): KeyTubeAccounts {
        state?.let { return it }
        synchronized(this) {
            state?.let { return it }
            val loaded = decode(vault.load())
            state = loaded
            return loaded
        }
    }

    /**
     * Lê, muda e grava a lista de uma vez só, sob a mesma trava: duas mudanças ao mesmo tempo
     * (o nome que chega pela rede e a troca de conta, por exemplo) não apagam uma à outra.
     */
    private fun update(change: (KeyTubeAccounts) -> KeyTubeAccounts): Boolean = synchronized(this) {
        store(change(load()))
    }

    /** Grava a lista nova; devolve se o cofre aceitou. */
    private fun store(next: KeyTubeAccounts): Boolean = synchronized(this) {
        val saved = if (next.accounts.isEmpty()) {
            vault.clear()
            true
        } else {
            vault.save(encode(next))
        }
        if (saved) state = next
        saved
    }

    /**
     * Guarda a sessão lida da página de login como uma conta nova, que passa a ser a usada.
     * Devolve `false` se ela não está completa ([isCompleteSession]). O nome e as outras contas
     * Google da sessão chegam depois, por [discoverSession].
     */
    fun saveSession(cookieHeader: String): Boolean {
        if (!isCompleteSession(cookieHeader)) return false
        return update { it.addSession(cookieHeader) }
    }

    /**
     * Se a conta em uso ainda não foi conferida, pergunta ao YouTube quantas contas Google a
     * sessão dela tem, como o Windows faz logo depois de conectar. Devolve as contas
     * achadas (índice e nome) quando são mais de uma, para a tela perguntar qual usar;
     * com uma só, já dá o nome e devolve vazio. Roda fora da thread principal.
     */
    fun discoverSession(fallbackName: (Int) -> String): List<Pair<Int, String>> {
        val account = active() ?: return emptyList()
        if (account.discovered) return emptyList()
        val names = mutableListOf<String?>()
        for (index in 0 until KeyTubeAccounts.MAX_SESSION_ACCOUNTS) {
            val name = try {
                val response = post(ACCOUNT_MENU_URL, JSONObject().put("context", context()), session = account.cookie, authUser = index)
                if (InnerTubeParser.isLoggedIn(response) == false) null else InnerTubeParser.accountName(response)
            } catch (exc: KeyTubeException) {
                // A primeira falha de rede vale para a tela; as outras só encerram a lista.
                if (index == 0) throw exc
                null
            }
            names += name
            if (name == null) break
        }
        val found = KeyTubeAccounts.sessionAccounts(names, fallbackName)
        if (found.size <= 1) {
            update { it.adoptSession(account.id, found, found.firstOrNull()?.first ?: account.authUser) }
            return emptyList()
        }
        return found
    }

    /** Fica com [chosenAuthUser] entre as contas [found] da sessão em uso; as outras ficam guardadas para trocar. */
    fun adoptSession(found: List<Pair<Int, String>>, chosenAuthUser: Int) {
        val account = active() ?: return
        update { it.adoptSession(account.id, found, chosenAuthUser) }
    }

    /** Passa a usar outra conta guardada. */
    fun switchTo(id: String): Boolean = update { it.switchTo(id) }

    /**
     * Sai da conta em uso: apaga a sessão dela. Se havia outras, passa para a primeira que
     * sobrou e devolve o nome dela; sem outras, apaga o cofre e a chave que o cifrava.
     */
    fun signOut(): KeyTubeAccounts.Account? {
        val account = active() ?: return null
        update { it.remove(account.id) }
        io.github.edfe.keytune.net.YtDlpResolver.deleteCookieFiles(cacheDir)
        return active()
    }

    /** Busca o nome da conta, como o Windows mostra em "Conta: nome". Roda fora da thread principal. */
    fun loadAccountName(): String? {
        val account = active() ?: return null
        val response = post(ACCOUNT_MENU_URL, JSONObject().put("context", context()))
        val name = InnerTubeParser.accountName(response).ifEmpty { null }
        if (name != null && name != account.name) update { it.rename(account.id, name) }
        return name
    }

    private fun encode(accounts: KeyTubeAccounts): String {
        val list = JSONArray()
        accounts.accounts.forEach { account ->
            list.put(
                JSONObject()
                    .put("id", account.id)
                    .put("name", account.name)
                    .put("authUser", account.authUser)
                    .put("cookie", account.cookie)
                    .put("discovered", account.discovered),
            )
        }
        return JSONObject().put("version", 2).put("active", accounts.activeId).put("accounts", list).toString()
    }

    /** O que o cofre guarda: a lista de contas; nas versões antigas, só o cookie de uma conta. */
    private fun decode(stored: String?): KeyTubeAccounts {
        if (stored.isNullOrEmpty()) return KeyTubeAccounts()
        if (!stored.trimStart().startsWith("{")) {
            return KeyTubeAccounts(listOf(KeyTubeAccounts.Account("1", "", 0, stored)), "1")
        }
        return try {
            val root = JSONObject(stored)
            val list = root.optJSONArray("accounts") ?: JSONArray()
            val accounts = (0 until list.length()).mapNotNull { i ->
                val item = list.optJSONObject(i) ?: return@mapNotNull null
                val cookie = item.optString("cookie")
                if (cookie.isEmpty()) return@mapNotNull null
                KeyTubeAccounts.Account(
                    id = item.optString("id").ifEmpty { (i + 1).toString() },
                    name = item.optString("name"),
                    authUser = item.optInt("authUser", 0).coerceIn(0, KeyTubeAccounts.MAX_SESSION_ACCOUNTS - 1),
                    cookie = cookie,
                    discovered = item.optBoolean("discovered", false),
                )
            }
            KeyTubeAccounts(accounts, root.optString("active").ifEmpty { null })
        } catch (exc: JSONException) {
            KeyTubeAccounts()
        }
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

    // --- Ações na conta, como no Windows -------------------------------------------

    enum class Like(val path: String) { LIKE("like/like"), DISLIKE("like/dislike"), REMOVE("like/removelike") }

    /** Curtir, não gostei ou tirar a avaliação de uma música ou vídeo na conta. */
    fun rate(videoId: String, like: Like) {
        val body = JSONObject().put("context", context()).put("target", JSONObject().put("videoId", videoId))
        post("$API_URL/${like.path}?prettyPrint=false", body)
    }

    /**
     * A rádio de uma faixa (a fila "a seguir" do YouTube Music), sem a própria faixa e sem as
     * marcadas como não gostei, como o "Iniciar rádio desta faixa" do Windows.
     */
    fun radio(videoId: String): KeyTubePage {
        val body = JSONObject().put("context", context())
            .put("videoId", videoId)
            .put("playlistId", "RDAMVM$videoId")
            .put("isAudioOnly", true)
            .put("enablePersistentPlaylistPanel", true)
        val items = InnerTubeParser.queueItems(post("$API_URL/next?prettyPrint=false", body, needsAccount = false))
        return KeyTubePage(items.filter { it.videoId != videoId })
    }

    /**
     * Põe a faixa no histórico do YouTube Music da conta, como o `add_history_item` do
     * ytmusicapi que o Windows usa: o endereço de registro que o player manda, com um id de
     * reprodução novo. Sem esse endereço, não faz nada.
     */
    fun markPlayed(videoId: String) {
        val body = JSONObject().put("context", context())
            .put("videoId", videoId)
            .put("racyCheckOk", true)
            .put("contentCheckOk", true)
        val tracking = WebParser.playbackTracking(post("$API_URL/player?prettyPrint=false", body)) ?: return
        val params = linkedMapOf("ver" to "2", "c" to CLIENT_NAME, "cpn" to YouTubeWeb.newCpn())
        val url = StringBuilder(tracking.playbackUrl)
        params.forEach { (key, value) ->
            url.append(if (url.contains('?')) '&' else '?')
            url.append(key).append('=').append(java.net.URLEncoder.encode(value, "UTF-8"))
        }
        InnerTubeHttp.ping(url.toString(), MUSIC_CLIENT, sessionCookie(), authUser)
    }

    /** As playlists da conta onde dá para pôr músicas (sem as Curtidas, que se fazem curtindo). */
    fun editablePlaylists(): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        var page: KeyTubePage? = libraryPlaylists()
        var pages = 0
        while (page != null && pages < MAX_PLAYLIST_PAGES) {
            found += page.items.filter { it.kind == KeyTubeItem.Kind.PLAYLIST && it.openRef?.startsWith("VL") == true && it.openRef != "VLLM" }
            page = page.more?.invoke()
            pages++
        }
        return found.distinctBy { it.openRef }
    }

    fun addToPlaylist(playlistBrowseId: String, videoIds: List<String>) {
        val actions = org.json.JSONArray()
        videoIds.distinct().forEach { actions.put(JSONObject().put("action", "ACTION_ADD_VIDEO").put("addedVideoId", it).put("dedupeOption", "DEDUPE_OPTION_SKIP")) }
        val body = JSONObject().put("context", context())
            .put("playlistId", playlistBrowseId.removePrefix("VL"))
            .put("actions", actions)
        post("$API_URL/browse/edit_playlist?prettyPrint=false", body)
    }

    /**
     * Tira [item] de uma playlist da conta. Com o id da entrada ([KeyTubeItem.setVideoId])
     * sai só aquela; sem ele, sai pelo id do vídeo, como o Windows.
     */
    fun removeFromPlaylist(playlistBrowseId: String, item: KeyTubeItem) {
        val videoId = item.videoId ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        val action = item.setVideoId?.let { JSONObject().put("action", "ACTION_REMOVE_VIDEO").put("setVideoId", it).put("removedVideoId", videoId) }
            ?: JSONObject().put("action", "ACTION_REMOVE_VIDEO_BY_VIDEO_ID").put("removedVideoId", videoId)
        val body = JSONObject().put("context", context())
            .put("playlistId", playlistBrowseId.removePrefix("VL"))
            .put("actions", org.json.JSONArray().put(action))
        val response = post("$API_URL/browse/edit_playlist?prettyPrint=false", body)
        if (response.optString("status") == "STATUS_FAILED") throw KeyTubeException(KeyTubeException.Reason.FAILED)
    }

    /** Cria uma playlist na conta, já com [videoIds]; devolve o id dela. */
    fun createPlaylist(title: String, privacy: String, videoIds: List<String>): String {
        val ids = org.json.JSONArray()
        videoIds.distinct().forEach { ids.put(it) }
        val body = JSONObject().put("context", context())
            .put("title", title)
            .put("description", "")
            .put("privacyStatus", privacy)
            .put("videoIds", ids)
        val response = post("$API_URL/playlist/create?prettyPrint=false", body)
        return response.optString("playlistId").ifEmpty { throw KeyTubeException(KeyTubeException.Reason.FAILED) }
    }

    fun deletePlaylist(playlistBrowseId: String) {
        val body = JSONObject().put("context", context()).put("playlistId", playlistBrowseId.removePrefix("VL"))
        post("$API_URL/playlist/delete?prettyPrint=false", body)
    }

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
        val client = JSONObject()
            .put("clientName", CLIENT_NAME)
            .put("clientVersion", CLIENT_VERSION)
            .put("hl", ContentLocale.hl())
        ContentLocale.gl()?.let { client.put("gl", it) }
        return JSONObject().put("client", client).put("user", JSONObject())
    }

    /**
     * Um pedido à API interna. Com a conta, vai assinado com a sessão; sem ela, só o que não
     * precisa de conta ([needsAccount] falso: início, Em alta, Moods e gêneros, álbuns e
     * playlists públicos) vai sem cookie.
     */
    private fun post(
        url: String,
        body: JSONObject,
        needsAccount: Boolean = true,
        session: String? = sessionCookie(),
        authUser: Int = this.authUser,
    ): JSONObject = InnerTubeHttp.post(url, body, MUSIC_CLIENT, session, authUser, needsAccount)

    companion object {
        const val ORIGIN = "https://music.youtube.com"

        /** A página de login do Google que volta para o YouTube Music. */
        const val SIGN_IN_URL = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"

        private const val ACCOUNT_MENU_URL = "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false"
        private const val BROWSE_URL = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false"
        private const val API_URL = "https://music.youtube.com/youtubei/v1"
        private const val MAX_PLAYLIST_PAGES = 10
        const val PRIVATE = "PRIVATE"
        const val UNLISTED = "UNLISTED"
        const val PUBLIC = "PUBLIC"
        private const val CLIENT_NAME = "WEB_REMIX"
        private const val CLIENT_ID = "67"
        private const val CLIENT_VERSION = "1.20251119.01.00"
        private val MUSIC_CLIENT = InnerTubeHttp.Client(ORIGIN, CLIENT_NAME, CLIENT_ID, CLIENT_VERSION)

        /** O valor do cookie que assina os pedidos (`SAPISID`, ou o `__Secure-3PAPISID`). */
        fun sapisid(cookieHeader: String): String? {
            val cookies = cookieValues(cookieHeader)
            return cookies["SAPISID"]?.takeIf { it.isNotEmpty() }
                ?: cookies["__Secure-3PAPISID"]?.takeIf { it.isNotEmpty() }
        }

        /**
         * Se o login terminou: além do que assina os pedidos, o `LOGIN_INFO`, sem o qual o
         * YouTube responde como a um visitante.
         */
        fun isCompleteSession(cookieHeader: String): Boolean =
            sapisid(cookieHeader) != null && !cookieValues(cookieHeader)["LOGIN_INFO"].isNullOrEmpty()

        private fun cookieValues(cookieHeader: String): Map<String, String> = cookieHeader.split(';').associate { part ->
            part.substringBefore('=').trim() to part.substringAfter('=', "").trim()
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
