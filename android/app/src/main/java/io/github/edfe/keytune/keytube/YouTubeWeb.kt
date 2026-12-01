package io.github.edfe.keytune.keytube

import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder
import java.security.SecureRandom
import java.util.Locale
import java.util.UUID

/**
 * O YouTube comum pela conta, com a mesma sessão do YouTube Music ([account]): o que o
 * KeyTune para Windows lê e faz pelo YouTube.js. As pastas da conta (Recomendados,
 * Assistir mais tarde, vídeos curtidos, histórico, inscrições, Shorts e notificações),
 * o que se faz com um canal (inscrição, sino, "Sobre", posts e busca), os comentários,
 * o chat ao vivo e o registro do que foi assistido no histórico da conta.
 *
 * Tudo aqui faz rede: chame fora da thread principal.
 */
class YouTubeWeb(private val account: YouTubeMusicAccount) {

    // --- Pastas da conta -------------------------------------------------------

    fun homeFeed(): KeyTubePage = feed("FEwhat_to_watch")

    fun watchHistory(): KeyTubePage = feed("FEhistory")

    fun watchLater(): KeyTubePage = feed("VLWL")

    fun likedVideos(): KeyTubePage = feed("VLLL")

    fun subscriptionVideos(): KeyTubePage = feed("FEsubscriptions")

    fun subscribedChannels(): KeyTubePage = feed("FEchannels")

    /**
     * Os Shorts que o YouTube sugere à conta, como a aba Shorts do site: sem um short de
     * partida, o YouTube escolhe o primeiro e manda a sequência. A sequência só traz os ids;
     * o título e o canal de cada um vêm do player.
     */
    fun shorts(): KeyTubePage {
        val first = post("reel/reel_item_watch", JSONObject()
            .put("disablePlayerResponse", true)
            .put("params", SEEDLESS_SHORTS_PARAMS)
            .put("inputType", "REEL_WATCH_INPUT_TYPE_SEEDLESS"))
        val ids = mutableListOf<String>()
        first.optJSONObject("replacementEndpoint")?.optJSONObject("reelWatchEndpoint")?.optString("videoId")
            ?.takeIf { it.length == 11 }?.let(ids::add)
        first.optString("sequenceContinuation").takeIf { it.isNotEmpty() }?.let { params ->
            WebParser.reelIds(post("reel/reel_watch_sequence", JSONObject().put("sequenceParams", params))).forEach {
                if (it !in ids) ids += it
            }
        }
        val items = ids.take(SHORTS_LIMIT).mapNotNull { id ->
            runCatching { WebParser.playerItem(player(id), short = true) }.getOrNull()
        }
        if (items.isEmpty() && ids.isNotEmpty()) throw KeyTubeException(KeyTubeException.Reason.FAILED)
        return KeyTubePage(items)
    }

    /** A caixa de notificações (a do sino do site), com as páginas seguintes. */
    fun notifications(): NotificationsPage = notificationsPage(post("browse", JSONObject().put("browseId", "FEnotifications_inbox")))

    private fun notificationsPage(response: JSONObject): NotificationsPage {
        val next = WebParser.continuation(response)
        return NotificationsPage(WebParser.notifications(response), next)
    }

    fun moreNotifications(token: String): NotificationsPage =
        notificationsPage(post("browse", JSONObject().put("continuation", token)))

    fun markNotificationRead(notification: YouTubeNotification) {
        val token = notification.readToken ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        post("notification/record_interactions", JSONObject().put("serializedRecordNotificationInteractionsRequest", token))
    }

    fun hideNotification(notification: YouTubeNotification) {
        val token = notification.hideToken ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        post("notification/record_interactions", JSONObject().put("serializedRecordNotificationInteractionsRequest", token))
    }

    // --- Playlists da conta ----------------------------------------------------

    /** Põe um vídeo no Assistir mais tarde. */
    fun addToWatchLater(videoId: String) {
        val action = JSONObject().put("action", "ACTION_ADD_VIDEO").put("addedVideoId", videoId)
        editPlaylist("WL", action)
    }

    /**
     * Tira [item] de uma playlist da conta ([playlistId] sem o "VL"). Com o id da entrada
     * ([KeyTubeItem.setVideoId]) sai só aquela; sem ele, sai pelo id do vídeo.
     */
    fun removeFromPlaylist(playlistId: String, item: KeyTubeItem) {
        val videoId = item.videoId ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        val action = item.setVideoId?.let { JSONObject().put("action", "ACTION_REMOVE_VIDEO").put("setVideoId", it) }
            ?: JSONObject().put("action", "ACTION_REMOVE_VIDEO_BY_VIDEO_ID").put("removedVideoId", videoId)
        editPlaylist(playlistId.removePrefix("VL"), action)
    }

    private fun editPlaylist(playlistId: String, action: JSONObject) {
        val response = post("browse/edit_playlist", JSONObject().put("playlistId", playlistId).put("actions", JSONArray().put(action)))
        if (response.optString("status") == "STATUS_FAILED") throw KeyTubeException(KeyTubeException.Reason.FAILED)
    }

    // --- Canais ----------------------------------------------------------------

    /** O id `UC...` de um canal, pelo link dele (também `/@nome` e `/c/nome`). */
    fun channelId(url: String): String? {
        YouTubeLinks.channelId(url)?.let { return it }
        val response = post("navigation/resolve_url", JSONObject().put("url", url), needsAccount = false)
        return response.optJSONObject("endpoint")?.optJSONObject("browseEndpoint")?.optString("browseId")?.takeIf { it.startsWith("UC") }
    }

    fun channelState(channelId: String): ChannelState = WebParser.channelState(browse(channelId))

    fun subscribe(channelId: String) {
        post("subscription/subscribe", JSONObject().put("channelIds", JSONArray().put(channelId)).put("params", "EgIIAhgA"))
    }

    fun unsubscribe(channelId: String) {
        post("subscription/unsubscribe", JSONObject().put("channelIds", JSONArray().put(channelId)).put("params", "CgIIAhgA"))
    }

    /** O que o sino do canal avisa (a conta precisa estar inscrita). */
    fun setBell(channelId: String, bell: ChannelState.Bell) {
        post("notification/modify_channel_preference", JSONObject().put("params", bellParams(channelId, bell)))
    }

    fun channelAbout(channelId: String): ChannelAbout {
        val page = browse(channelId, needsAccount = false)
        val token = WebParser.aboutToken(page) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE)
        val about = post("browse", JSONObject().put("continuation", token), needsAccount = false)
        val found = WebParser.about(about) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE)
        return found.copy(url = found.url.ifEmpty { YouTubeLinks.channelUrl(channelId) })
    }

    fun channelPosts(channelId: String): PostsPage = postsPage(browse(channelId, POSTS_PARAMS, needsAccount = false))

    fun morePosts(token: String): PostsPage = postsPage(post("browse", JSONObject().put("continuation", token), needsAccount = false))

    private fun postsPage(response: JSONObject) = PostsPage(WebParser.posts(response), WebParser.continuation(response))

    /** O que a busca de dentro do canal acha nos vídeos dele. */
    fun channelSearch(channelId: String, query: String): KeyTubePage {
        val body = JSONObject().put("browseId", channelId).put("params", SEARCH_PARAMS).put("query", query)
        return page(post("browse", body, needsAccount = false), needsAccount = false)
    }

    // --- Detalhes ---------------------------------------------------------------

    /**
     * Os detalhes de um vídeo, como o "Ver detalhes" do Windows: a página do vídeo traz o
     * texto de tudo; o player, a duração. Sem conta.
     */
    fun videoDetails(videoId: String): VideoDetails {
        val watch = post("next", JSONObject().put("videoId", videoId), needsAccount = false)
        val player = runCatching { player(videoId) }.getOrNull()
        return VideoDetailsParser.details(watch, player) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE)
    }

    // --- Comentários -----------------------------------------------------------

    /** De onde vêm os comentários: de um vídeo (pelo `next`) ou de um post (pelo `browse`). */
    enum class CommentsSource(val endpoint: String) { VIDEO("next"), POST("browse") }

    /** Os comentários de um vídeo; [newest] traz os mais recentes primeiro. */
    fun videoComments(videoId: String, newest: Boolean = false): CommentsPage {
        val watch = post("next", JSONObject().put("videoId", videoId), needsAccount = false)
        val token = (if (newest) CommentsParser.newestToken(watch) else null)
            ?: CommentsParser.videoCommentsToken(watch)
            ?: return CommentsPage(emptyList())
        val page = comments(CommentsSource.VIDEO, token)
        return if (page.newestToken == null) page.copy(newestToken = CommentsParser.newestToken(watch)) else page
    }

    /** Os comentários de um post, pela página dele. */
    fun postComments(item: YouTubePost): CommentsPage {
        val params = item.detailParams ?: return CommentsPage(emptyList())
        val detail = post("browse", JSONObject().put("browseId", "FEpost_detail").put("params", params), needsAccount = false)
        val token = CommentsParser.postCommentsToken(detail) ?: return CommentsPage(emptyList())
        return comments(CommentsSource.POST, token)
    }

    /** Uma página seguinte, as respostas de um comentário ou a outra ordem. */
    fun comments(source: CommentsSource, token: String): CommentsPage =
        CommentsParser.page(post(source.endpoint, JSONObject().put("continuation", token), needsAccount = false))

    fun createComment(createParams: String, text: String) {
        succeeded(post("comment/create_comment", JSONObject().put("createCommentParams", createParams).put("commentText", text)))
    }

    fun reply(comment: YouTubeComment, text: String) {
        val params = comment.replyParams ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        succeeded(post("comment/create_comment_reply", JSONObject().put("createReplyParams", params).put("commentText", text)))
    }

    fun edit(comment: YouTubeComment, text: String) {
        val response = comment.editParams?.let {
            post("comment/update_comment", JSONObject().put("updateCommentParams", it).put("commentText", text))
        } ?: comment.editReplyParams?.let {
            post("comment/update_comment_reply", JSONObject().put("updateReplyParams", it).put("commentText", text))
        } ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        succeeded(response)
    }

    /** Curte o comentário ([like] verdadeiro) ou tira a curtida. */
    fun rate(comment: YouTubeComment, like: Boolean) {
        val action = (if (like) comment.likeAction else comment.unlikeAction) ?: throw KeyTubeException(KeyTubeException.Reason.FAILED)
        commentAction(action)
    }

    fun delete(comment: YouTubeComment) {
        commentAction(comment.deleteAction ?: throw KeyTubeException(KeyTubeException.Reason.FAILED))
    }

    private fun commentAction(action: String) {
        succeeded(post("comment/perform_comment_action", JSONObject().put("actions", JSONArray().put(action))))
    }

    /** O YouTube responde 200 mesmo quando recusa; o motivo vem no corpo. */
    private fun succeeded(response: JSONObject) {
        val failed = response.optString("status") == "STATUS_FAILED" ||
            response.optJSONArray("actions")?.let { actions ->
                (0 until actions.length()).any { actions.optJSONObject(it)?.has("showErrorAction") == true }
            } == true
        if (failed) throw KeyTubeException(KeyTubeException.Reason.FAILED)
    }

    // --- Chat ao vivo ----------------------------------------------------------

    /** A continuação que abre o chat de um vídeo ao vivo; `null` sem chat. */
    fun liveChatToken(videoId: String): String? =
        LiveChatParser.chatToken(post("next", JSONObject().put("videoId", videoId), needsAccount = false))

    /** As mensagens que chegaram desde a [continuation] anterior. */
    fun liveChat(continuation: String): LiveChatBatch? =
        LiveChatParser.batch(post("live_chat/get_live_chat", JSONObject().put("continuation", continuation), needsAccount = false))

    fun sendChatMessage(sendParams: String, text: String) {
        val body = JSONObject()
            .put("params", sendParams)
            .put("richMessage", JSONObject().put("textSegments", JSONArray().put(JSONObject().put("text", text))))
            .put("clientMessageId", UUID.randomUUID().toString())
        val response = post("live_chat/send_message", body)
        if (!response.has("actions")) throw KeyTubeException(KeyTubeException.Reason.FAILED)
    }

    // --- Histórico de reprodução -------------------------------------------------

    /**
     * Uma reprodução que o YouTube fica sabendo: [start] a põe no histórico da conta e
     * [watched] diz até onde ela foi, como a barra vermelha do site.
     */
    inner class WatchSession internal constructor(private val tracking: PlaybackTracking) {
        private val cpn = newCpn()
        private var lastPosition = 0.0

        fun start() {
            ping(tracking.playbackUrl, mapOf("cpn" to cpn, "fmt" to "251", "rtn" to "0", "rt" to "0"))
        }

        fun watched(positionSeconds: Double) {
            val url = tracking.watchtimeUrl ?: return
            val stretch = positionSeconds - lastPosition
            val from = if (stretch > 0 && stretch <= LONGEST_WATCHED_STRETCH_SECONDS) lastPosition else positionSeconds
            val format = { value: Double -> String.format(Locale.US, "%.3f", value) }
            ping(url, mapOf("cpn" to cpn, "st" to format(from), "et" to format(positionSeconds), "cmt" to format(positionSeconds), "final" to "1"))
            lastPosition = positionSeconds
        }
    }

    /** Abre o registro de [videoId] pela conta; `null` quando o YouTube não manda os endereços. */
    fun watchSession(videoId: String): WatchSession? {
        if (!account.isSignedIn) return null
        return WebParser.playbackTracking(player(videoId))?.let { WatchSession(it) }
    }

    private fun ping(base: String, params: Map<String, String>) {
        val all = linkedMapOf("ver" to "2", "c" to CLIENT_NAME.lowercase(Locale.ROOT), "cbrver" to CLIENT_VERSION, "cver" to CLIENT_VERSION) + params
        val url = StringBuilder(base.replace("https://s.", "https://www."))
        all.forEach { (key, value) ->
            url.append(if (url.contains('?')) '&' else '?')
            url.append(key).append('=').append(URLEncoder.encode(value, "UTF-8"))
        }
        InnerTubeHttp.ping(url.toString(), WEB_CLIENT, account.sessionCookie(), account.authUser)
    }

    // --- Pedidos ---------------------------------------------------------------

    private fun player(videoId: String): JSONObject =
        post("player", JSONObject().put("videoId", videoId).put("racyCheckOk", true).put("contentCheckOk", true), needsAccount = false)

    private fun feed(browseId: String): KeyTubePage = page(browse(browseId), needsAccount = true)

    private fun browse(browseId: String, params: String? = null, needsAccount: Boolean = true): JSONObject {
        val body = JSONObject().put("browseId", browseId)
        params?.let { body.put("params", it) }
        return post("browse", body, needsAccount)
    }

    private fun page(response: JSONObject, needsAccount: Boolean): KeyTubePage {
        if (needsAccount && WebParser.isLoggedIn(response) == false) throw KeyTubeException(KeyTubeException.Reason.SIGNED_OUT)
        val next = WebParser.continuation(response)
        return KeyTubePage(
            WebParser.items(response),
            next?.let { token -> { page(post("browse", JSONObject().put("continuation", token), needsAccount), needsAccount) } },
        )
    }

    /** Um pedido; sem a conta, só o que não precisa dela ([needsAccount] falso) vai sem cookie. */
    private fun post(endpoint: String, body: JSONObject, needsAccount: Boolean = true): JSONObject {
        body.put("context", context())
        return InnerTubeHttp.post("$API_URL/$endpoint?prettyPrint=false", body, WEB_CLIENT, account.sessionCookie(), account.authUser, needsAccount)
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

    companion object {
        const val ORIGIN = "https://www.youtube.com"
        private const val API_URL = "https://www.youtube.com/youtubei/v1"
        private const val CLIENT_NAME = "WEB"
        private const val CLIENT_ID = "1"
        private const val CLIENT_VERSION = "2.20260623.01.00"
        private val WEB_CLIENT = InnerTubeHttp.Client(ORIGIN, CLIENT_NAME, CLIENT_ID, CLIENT_VERSION)

        private const val SEEDLESS_SHORTS_PARAMS = "CA8%3D"
        private const val SHORTS_LIMIT = 15
        private const val POSTS_PARAMS = "EgVwb3N0c_IGBAoCSgA%3D"
        private const val SEARCH_PARAMS = "EgZzZWFyY2jyBgQKAloA"

        /** Um salto maior que este entre dois avisos é uma busca na linha do tempo, não tempo assistido. */
        private const val LONGEST_WATCHED_STRETCH_SECONDS = 120.0

        private const val CPN_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
        private val random = SecureRandom()

        /** O identificador desta reprodução, como o site sorteia. */
        fun newCpn(): String = buildString { repeat(16) { append(CPN_ALPHABET[random.nextInt(CPN_ALPHABET.length)]) } }

        /**
         * O pedido do sino, como o site monta: o canal, o aviso escolhido e dois números fixos,
         * em protobuf, em base64 com os sinais trocados para ir no endereço.
         */
        fun bellParams(channelId: String, bell: ChannelState.Bell): String {
            val id = channelId.toByteArray(Charsets.UTF_8)
            val bytes = java.io.ByteArrayOutputStream()
            bytes.write(0x0A)
            writeVarint(bytes, id.size)
            bytes.write(id)
            bytes.write(0x12)
            bytes.write(0x02)
            bytes.write(0x08)
            bytes.write(bell.index)
            bytes.write(0x18)
            bytes.write(0x00)
            bytes.write(0x20)
            bytes.write(0x04)
            val encoded = java.util.Base64.getEncoder().encodeToString(bytes.toByteArray())
            return URLEncoder.encode(encoded, "UTF-8")
        }

        private fun writeVarint(out: java.io.ByteArrayOutputStream, value: Int) {
            var remaining = value
            while (remaining >= 0x80) {
                out.write((remaining and 0x7F) or 0x80)
                remaining = remaining ushr 7
            }
            out.write(remaining)
        }
    }
}
