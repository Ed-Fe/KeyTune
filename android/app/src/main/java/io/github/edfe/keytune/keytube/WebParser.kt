package io.github.edfe.keytune.keytube

import io.github.edfe.keytune.core.LinkText
import org.json.JSONArray
import org.json.JSONObject

/**
 * Lê as respostas da API interna do YouTube comum (www.youtube.com), a mesma do site: as
 * pastas da conta (histórico, Assistir mais tarde, inscrições...), os canais e as listas
 * de vídeos. Como no [InnerTubeParser], a leitura procura os blocos conhecidos em qualquer
 * lugar da resposta: os cartões novos (`lockupViewModel`, `shortsLockupViewModel`) e os
 * antigos (`videoRenderer`, `playlistVideoRenderer`, `channelRenderer`...).
 */
object WebParser {
    /** As partes da resposta que não são a lista: a barra do alto, os painéis, o cabeçalho. */
    private val SKIPPED = setOf("topbar", "engagementPanels", "frameworkUpdates", "header", "microformat", "metadata", "overlay")

    private val VIDEO_RENDERERS = setOf(
        "videoRenderer",
        "compactVideoRenderer",
        "gridVideoRenderer",
        "playlistVideoRenderer",
        "playlistPanelVideoRenderer",
    )

    private val CHANNEL_RENDERERS = setOf("channelRenderer", "gridChannelRenderer")

    /** Os vídeos, Shorts, playlists e canais da resposta, na ordem, sem repetir. */
    fun items(root: JSONObject): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        walk(root) { key, value ->
            when {
                key == "lockupViewModel" -> {
                    lockup(value)?.let(found::add)
                    true
                }
                key == "shortsLockupViewModel" -> {
                    shortsLockup(value)?.let(found::add)
                    true
                }
                key == "reelItemRenderer" -> {
                    reelItem(value)?.let(found::add)
                    true
                }
                key in VIDEO_RENDERERS -> {
                    videoRenderer(value)?.let(found::add)
                    true
                }
                key in CHANNEL_RENDERERS -> {
                    channelRenderer(value)?.let(found::add)
                    true
                }
                key == "gridPlaylistRenderer" || key == "playlistRenderer" -> {
                    playlistRenderer(value)?.let(found::add)
                    true
                }
                else -> false
            }
        }
        return found.distinctBy { it.videoId ?: it.openRef ?: it.title }
    }

    /** O ponto onde a lista continua (o fim da página, com "Carregar mais"), se houver. */
    fun continuation(root: JSONObject): String? {
        var token: String? = null
        walk(root) { key, value ->
            if (token != null) return@walk true
            when (key) {
                "continuationItemRenderer", "continuationItemViewModel" -> {
                    token = findContinuationToken(value)
                    true
                }
                else -> false
            }
        }
        return token
    }

    /**
     * O token de um `continuationCommand` (ou `nextContinuationData`, nas listas antigas)
     * dentro de [node].
     */
    fun findContinuationToken(node: JSONObject): String? {
        var token: String? = null
        walkAll(node) { key, value ->
            if (token == null && (key == "continuationCommand" || key == "nextContinuationData" || key == "reloadContinuationData")) {
                value.optString("token").ifEmpty { value.optString("continuation") }.takeIf { it.isNotEmpty() }?.let { token = it }
            }
        }
        return token
    }

    /** Se a conta respondeu como conectada; `null` quando a resposta não diz. */
    fun isLoggedIn(root: JSONObject): Boolean? {
        val params = root.optJSONObject("responseContext")?.optJSONArray("serviceTrackingParams") ?: return null
        for (i in 0 until params.length()) {
            val entries = params.optJSONObject(i)?.optJSONArray("params") ?: continue
            for (j in 0 until entries.length()) {
                val entry = entries.optJSONObject(j) ?: continue
                if (entry.optString("key") == "logged_in") return entry.optString("value") == "1"
            }
        }
        return null
    }

    // --- Canais, posts, notificações e o player ---------------------------------

    /** O texto de um bloco em qualquer formato: `content`, `simpleText` ou `runs`. */
    fun text(node: JSONObject?): String {
        node ?: return ""
        node.optString("content").takeIf { it.isNotEmpty() }?.let { return it.trim() }
        return InnerTubeParser.text(node)
    }

    /** O primeiro valor de [key] (um texto) em qualquer lugar de [node]. */
    fun findString(node: Any?, key: String): String? {
        var found: String? = null
        fun visit(current: Any?) {
            if (found != null) return
            when (current) {
                is JSONObject -> {
                    val value = current.opt(key)
                    if (value is String && value.isNotEmpty()) {
                        found = value
                        return
                    }
                    val keys = current.keys()
                    while (keys.hasNext() && found == null) visit(current.opt(keys.next()))
                }
                is JSONArray -> for (i in 0 until current.length()) visit(current.opt(i))
            }
        }
        visit(node)
        return found
    }

    /** Os posts da aba "Posts" de um canal, na ordem. */
    fun posts(root: JSONObject): List<YouTubePost> {
        val found = mutableListOf<YouTubePost>()
        walk(root) { key, value ->
            if (key == "backstagePostRenderer" || key == "postRenderer") {
                post(value)?.let(found::add)
                true
            } else {
                false
            }
        }
        return found.distinctBy { it.id }
    }

    private fun post(node: JSONObject): YouTubePost? {
        val id = node.optString("postId")
        val text = text(node.optJSONObject("contentText"))
        if (id.isEmpty()) return null
        val attachment = node.optJSONObject("backstageAttachment")
        val video = attachment?.let { items(it).firstOrNull { item -> item.videoId != null } }
        var detail: String? = null
        walkAll(node) { key, value ->
            if (detail == null && key == "browseEndpoint" && value.optString("browseId") == "FEpost_detail") {
                detail = value.optString("params").ifEmpty { null }
            }
        }
        return YouTubePost(
            id = id,
            author = text(node.optJSONObject("authorText")),
            text = text,
            published = text(node.optJSONObject("publishedTimeText")),
            likes = text(node.optJSONObject("voteCount")),
            videoId = video?.videoId,
            videoTitle = video?.title.orEmpty(),
            detailParams = detail,
        )
    }

    /** A página "Sobre" de um canal, que vem pela continuação do cabeçalho dele. */
    fun about(root: JSONObject): ChannelAbout? {
        var view: JSONObject? = null
        walkAll(root) { key, value -> if (view == null && key == "aboutChannelViewModel") view = value }
        val about = view ?: return null
        val links = mutableListOf<String>()
        about.optJSONArray("links")?.let { list ->
            for (i in 0 until list.length()) {
                val link = list.optJSONObject(i)?.optJSONObject("channelExternalLinkViewModel") ?: continue
                val title = text(link.optJSONObject("title"))
                val address = text(link.optJSONObject("link"))
                // O endereço vem sem "https://": como link, a caixa de leitura o abre no navegador.
                listOf(title, LinkText.siteLink(address)).filter { it.isNotEmpty() }.joinToString(": ").takeIf { it.isNotEmpty() }?.let(links::add)
            }
        }
        fun field(name: String): String = when (val value = about.opt(name)) {
            is String -> value.trim()
            is JSONObject -> text(value)
            else -> ""
        }
        return ChannelAbout(
            description = field("description"),
            subscribers = field("subscriberCountText"),
            videos = field("videoCountText"),
            views = field("viewCountText"),
            joined = field("joinedDateText"),
            country = field("country"),
            url = field("canonicalChannelUrl"),
            links = links,
        )
    }

    /** A continuação do cabeçalho do canal que traz a página "Sobre". */
    fun aboutToken(root: JSONObject): String? {
        val header = root.optJSONObject("header") ?: return null
        var token: String? = null
        walkAll(header) { key, value ->
            if (token == null && key == "showEngagementPanelEndpoint") token = findContinuationToken(value)
        }
        return token
    }

    /** O que a busca de dentro do canal pede (a aba com a lupa). */
    fun channelSearchParams(root: JSONObject): String? {
        var params: String? = null
        walkAll(root) { key, value ->
            if (params == null && key == "expandableTabRenderer") {
                params = value.optJSONObject("endpoint")?.optJSONObject("browseEndpoint")?.optString("params")?.ifEmpty { null }
            }
        }
        return params
    }

    /** Se a conta está inscrita no canal e o que o sino avisa, pelo que a página dele traz. */
    fun channelState(root: JSONObject): ChannelState {
        var subscribed = false
        var bell: ChannelState.Bell? = null
        val mutations = root.optJSONObject("frameworkUpdates")?.optJSONObject("entityBatchUpdate")?.optJSONArray("mutations")
        if (mutations != null) {
            for (i in 0 until mutations.length()) {
                val payload = mutations.optJSONObject(i)?.optJSONObject("payload") ?: continue
                payload.optJSONObject("subscriptionStateEntity")?.let { subscribed = it.optBoolean("subscribed") }
                payload.optJSONObject("subscriptionNotificationStateEntity")?.let {
                    bell = when (it.optString("state")) {
                        "SUBSCRIPTION_NOTIFICATION_STATE_ALL" -> ChannelState.Bell.ALL
                        "SUBSCRIPTION_NOTIFICATION_STATE_OCCASIONAL" -> ChannelState.Bell.PERSONALIZED
                        "SUBSCRIPTION_NOTIFICATION_STATE_OFF" -> ChannelState.Bell.NONE
                        else -> null
                    }
                }
            }
        }
        return ChannelState(subscribed, if (subscribed) bell else null)
    }

    /** As notificações da caixa da conta, na ordem. */
    fun notifications(root: JSONObject): List<YouTubeNotification> {
        val found = mutableListOf<YouTubeNotification>()
        walkAll(root) { key, value -> if (key == "notificationRenderer") notification(value)?.let(found::add) }
        return found.distinctBy { it.id }
    }

    private fun notification(node: JSONObject): YouTubeNotification? {
        val id = node.optString("notificationId").ifEmpty { return null }
        val endpoint = node.optJSONObject("navigationEndpoint")
        val videoId = endpoint?.optJSONObject("watchEndpoint")?.optString("videoId")?.takeIf { it.length == 11 }
        val url = endpoint?.optJSONObject("commandMetadata")?.optJSONObject("webCommandMetadata")?.optString("url").orEmpty()
        val commentId = Regex("[?&]lc=([\\w.-]+)").find(url)?.groupValues?.get(1)
        var hide: String? = null
        node.optJSONObject("contextualMenu")?.let { menu ->
            walkAll(menu) { key, value ->
                if (hide == null && key == "menuServiceItemRenderer" && value.optJSONObject("icon")?.optString("iconType") == "VISIBILITY_OFF") {
                    hide = findString(value, "serializedInteractionsRequest")
                }
            }
        }
        return YouTubeNotification(
            id = id,
            message = text(node.optJSONObject("shortMessage")),
            sent = text(node.optJSONObject("sentTimeText")),
            read = node.optBoolean("read"),
            videoId = videoId,
            commentId = commentId,
            readToken = findString(node.optJSONObject("recordClickEndpoint"), "serializedInteractionsRequest"),
            hideToken = hide,
        )
    }

    /** Os Shorts de uma sequência (`reel_watch_sequence`), sem os anúncios. */
    fun reelIds(root: JSONObject): List<String> {
        val ids = mutableListOf<String>()
        val entries = root.optJSONArray("entries") ?: return ids
        for (i in 0 until entries.length()) {
            val endpoint = entries.optJSONObject(i)?.optJSONObject("command")?.optJSONObject("reelWatchEndpoint") ?: continue
            if (endpoint.has("adClientParams")) continue
            endpoint.optString("videoId").takeIf { it.length == 11 && it !in ids }?.let(ids::add)
        }
        return ids
    }

    /** O título, o canal e a duração de um vídeo, pela resposta do player. */
    fun playerItem(root: JSONObject, short: Boolean = false): KeyTubeItem? {
        val details = root.optJSONObject("videoDetails") ?: return null
        val id = details.optString("videoId").ifEmpty { return null }
        val title = details.optString("title").trim().ifEmpty { return null }
        val author = details.optString("author").trim()
        return KeyTubeItem(
            kind = KeyTubeItem.Kind.VIDEO,
            title = title,
            subtitle = author,
            artist = author,
            videoId = id,
            durationSeconds = details.optString("lengthSeconds").toLongOrNull() ?: -1,
            isLive = details.optBoolean("isLive"),
            isShort = short,
        )
    }

    /** Os endereços que registram a reprodução no histórico da conta. */
    fun playbackTracking(root: JSONObject): PlaybackTracking? {
        val tracking = root.optJSONObject("playbackTracking") ?: return null
        val playback = tracking.optJSONObject("videostatsPlaybackUrl")?.optString("baseUrl").orEmpty()
        if (playback.isEmpty()) return null
        val watchtime = tracking.optJSONObject("videostatsWatchtimeUrl")?.optString("baseUrl")?.ifEmpty { null }
        return PlaybackTracking(playback, watchtime)
    }

    // --- Cartões novos ---------------------------------------------------------

    private fun lockup(lockup: JSONObject): KeyTubeItem? {
        val contentId = lockup.optString("contentId")
        val type = lockup.optString("contentType")
        val meta = lockup.optJSONObject("metadata")?.optJSONObject("lockupMetadataViewModel")
        val title = meta?.optJSONObject("title")?.optString("content").orEmpty().trim()
        if (contentId.isEmpty() || title.isEmpty()) return null
        val parts = metadataParts(meta)
        val badges = badgeTexts(lockup.optJSONObject("contentImage"))
        return when (type) {
            "LOCKUP_CONTENT_TYPE_VIDEO" -> {
                val duration = badges.map(InnerTubeParser::parseDuration).firstOrNull { it > 0 } ?: -1
                val live = badges.any { it.equals("AO VIVO", true) || it.equals("LIVE", true) || it.equals("EN VIVO", true) } ||
                    hasLiveBadge(lockup)
                KeyTubeItem(
                    kind = KeyTubeItem.Kind.VIDEO,
                    title = title,
                    subtitle = parts.joinToString(". "),
                    artist = channelName(meta).ifEmpty { ownerRow(meta) },
                    videoId = contentId,
                    durationSeconds = duration,
                    isLive = live,
                    setVideoId = setVideoIdIn(lockup),
                )
            }
            "LOCKUP_CONTENT_TYPE_PLAYLIST", "LOCKUP_CONTENT_TYPE_PODCAST", "LOCKUP_CONTENT_TYPE_ALBUM" -> KeyTubeItem(
                kind = KeyTubeItem.Kind.PLAYLIST,
                title = title,
                subtitle = (parts.filterNot { it.startsWith("Ver ") || it.startsWith("View ") } + badges).distinct().joinToString(". "),
                openRef = YouTubeLinks.playlistUrl(contentId),
            )
            "LOCKUP_CONTENT_TYPE_CHANNEL" -> KeyTubeItem(
                kind = KeyTubeItem.Kind.CHANNEL,
                title = title,
                subtitle = parts.joinToString(". "),
                openRef = YouTubeLinks.channelUrl(contentId),
            )
            else -> null
        }
    }

    private fun shortsLockup(shorts: JSONObject): KeyTubeItem? {
        val endpoint = shorts.optJSONObject("onTap")?.optJSONObject("innertubeCommand")?.optJSONObject("reelWatchEndpoint")
        val videoId = endpoint?.optString("videoId").orEmpty()
            .ifEmpty { shorts.optString("entityId").substringAfterLast("-").takeIf { it.length == 11 }.orEmpty() }
        if (videoId.isEmpty()) return null
        val overlay = shorts.optJSONObject("overlayMetadata")
        val title = overlay?.optJSONObject("primaryText")?.optString("content").orEmpty().trim()
            .ifEmpty { shorts.optString("accessibilityText").substringBeforeLast(",").trim() }
        if (title.isEmpty()) return null
        val views = overlay?.optJSONObject("secondaryText")?.optString("content").orEmpty().trim()
        return KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = title, subtitle = views, videoId = videoId, isShort = true)
    }

    // --- Cartões antigos -------------------------------------------------------

    private fun videoRenderer(renderer: JSONObject): KeyTubeItem? {
        val videoId = renderer.optString("videoId")
        val title = InnerTubeParser.text(renderer.optJSONObject("title"))
            .ifEmpty { InnerTubeParser.text(renderer.optJSONObject("headline")) }
        if (videoId.isEmpty() || title.isEmpty()) return null
        val channel = InnerTubeParser.text(renderer.optJSONObject("longBylineText"))
            .ifEmpty { InnerTubeParser.text(renderer.optJSONObject("shortBylineText")) }
            .ifEmpty { InnerTubeParser.text(renderer.optJSONObject("ownerText")) }
        val lengthText = InnerTubeParser.text(renderer.optJSONObject("lengthText"))
            .ifEmpty { renderer.optString("lengthSeconds").toLongOrNull()?.let { "" } ?: "" }
        val seconds = renderer.optString("lengthSeconds").toLongOrNull() ?: InnerTubeParser.parseDuration(lengthText)
        val extra = listOf(
            InnerTubeParser.text(renderer.optJSONObject("shortViewCountText")).ifEmpty { InnerTubeParser.text(renderer.optJSONObject("viewCountText")) },
            InnerTubeParser.text(renderer.optJSONObject("publishedTimeText")),
        ).filter { it.isNotEmpty() }
        val live = hasLiveBadge(renderer)
        return KeyTubeItem(
            kind = KeyTubeItem.Kind.VIDEO,
            title = title,
            subtitle = (listOf(channel) + extra).filter { it.isNotEmpty() }.joinToString(". "),
            artist = channel,
            videoId = videoId,
            durationSeconds = if (seconds > 0) seconds else -1,
            isLive = live,
            setVideoId = renderer.optString("setVideoId").ifEmpty { null } ?: setVideoIdIn(renderer),
        )
    }

    private fun reelItem(renderer: JSONObject): KeyTubeItem? {
        val videoId = renderer.optString("videoId")
        val title = InnerTubeParser.text(renderer.optJSONObject("headline"))
        if (videoId.isEmpty() || title.isEmpty()) return null
        return KeyTubeItem(
            kind = KeyTubeItem.Kind.VIDEO,
            title = title,
            subtitle = InnerTubeParser.text(renderer.optJSONObject("viewCountText")),
            videoId = videoId,
            isShort = true,
        )
    }

    private fun channelRenderer(renderer: JSONObject): KeyTubeItem? {
        val channelId = renderer.optString("channelId")
        val title = InnerTubeParser.text(renderer.optJSONObject("title"))
        if (channelId.isEmpty() || title.isEmpty()) return null
        val extra = listOf(
            InnerTubeParser.text(renderer.optJSONObject("subscriberCountText")),
            InnerTubeParser.text(renderer.optJSONObject("videoCountText")),
        ).filter { it.isNotEmpty() }
        return KeyTubeItem(
            kind = KeyTubeItem.Kind.CHANNEL,
            title = title,
            subtitle = extra.joinToString(". "),
            openRef = YouTubeLinks.channelUrl(channelId),
        )
    }

    private fun playlistRenderer(renderer: JSONObject): KeyTubeItem? {
        val playlistId = renderer.optString("playlistId")
        val title = InnerTubeParser.text(renderer.optJSONObject("title"))
        if (playlistId.isEmpty() || title.isEmpty()) return null
        val count = InnerTubeParser.text(renderer.optJSONObject("videoCountText"))
            .ifEmpty { renderer.optString("videoCount").takeIf { it.isNotEmpty() }.orEmpty() }
        return KeyTubeItem(
            kind = KeyTubeItem.Kind.PLAYLIST,
            title = title,
            subtitle = count,
            openRef = YouTubeLinks.playlistUrl(playlistId),
        )
    }

    // --- Pedaços ---------------------------------------------------------------

    /** Os textos das linhas de informação do cartão ("39 mil visualizações", "há 5 dias"). */
    private fun metadataParts(meta: JSONObject?): List<String> {
        val rows = meta?.optJSONObject("metadata")?.optJSONObject("contentMetadataViewModel")?.optJSONArray("metadataRows") ?: return emptyList()
        val parts = mutableListOf<String>()
        for (i in 0 until rows.length()) {
            val row = rows.optJSONObject(i)?.optJSONArray("metadataParts") ?: continue
            for (j in 0 until row.length()) {
                val text = row.optJSONObject(j)?.optJSONObject("text")?.optString("content").orEmpty().trim()
                if (text.isNotEmpty()) parts += text
            }
        }
        return parts
    }

    /**
     * Sem link para o canal, a primeira linha só é o canal quando há outra embaixo (as
     * visualizações). Na página de um canal a única linha são as visualizações.
     */
    private fun ownerRow(meta: JSONObject?): String {
        val rows = meta?.optJSONObject("metadata")?.optJSONObject("contentMetadataViewModel")?.optJSONArray("metadataRows") ?: return ""
        if (rows.length() < 2) return ""
        val first = rows.optJSONObject(0)?.optJSONArray("metadataParts") ?: return ""
        return (0 until first.length()).mapNotNull { first.optJSONObject(it)?.optJSONObject("text")?.optString("content")?.trim()?.takeIf(String::isNotEmpty) }
            .joinToString(", ")
    }

    /** O nome do canal: a parte da primeira linha que leva ao canal, quando há. */
    private fun channelName(meta: JSONObject?): String {
        val rows = meta?.optJSONObject("metadata")?.optJSONObject("contentMetadataViewModel")?.optJSONArray("metadataRows") ?: return ""
        for (i in 0 until rows.length()) {
            val row = rows.optJSONObject(i)?.optJSONArray("metadataParts") ?: continue
            for (j in 0 until row.length()) {
                val text = row.optJSONObject(j)?.optJSONObject("text") ?: continue
                val runs = text.optJSONArray("commandRuns") ?: continue
                for (k in 0 until runs.length()) {
                    val endpoint = runs.optJSONObject(k)?.optJSONObject("onTap")?.optJSONObject("innertubeCommand")?.optJSONObject("browseEndpoint")
                    if (endpoint?.optString("browseId")?.startsWith("UC") == true) return text.optString("content").trim()
                }
            }
        }
        return ""
    }

    private fun badgeTexts(image: JSONObject?): List<String> {
        image ?: return emptyList()
        val texts = mutableListOf<String>()
        walkAll(image) { key, value ->
            if (key == "thumbnailBadgeViewModel") value.optString("text").trim().takeIf { it.isNotEmpty() }?.let(texts::add)
        }
        return texts
    }

    private fun hasLiveBadge(node: JSONObject): Boolean {
        var live = false
        walkAll(node) { key, value ->
            if (key == "thumbnailBadgeViewModel" && value.optString("badgeStyle").contains("LIVE")) live = true
            if (key == "metadataBadgeRenderer" && value.optString("style").contains("LIVE")) live = true
            if (key == "thumbnailOverlayTimeStatusRenderer" && value.optString("style") == "LIVE") live = true
        }
        return live
    }

    /** O id da entrada na playlist, que a remoção pede (vem no menu "Remover de..."). */
    private fun setVideoIdIn(node: JSONObject): String? {
        var found: String? = null
        walkAll(node) { key, value ->
            if (found != null || key != "playlistEditEndpoint") return@walkAll
            val actions = value.optJSONArray("actions") ?: return@walkAll
            for (i in 0 until actions.length()) {
                val action = actions.optJSONObject(i) ?: continue
                val id = action.optString("setVideoId")
                if (action.optString("action") == "ACTION_REMOVE_VIDEO" && id.isNotEmpty()) {
                    found = id
                    return@walkAll
                }
            }
        }
        return found
    }

    /** Passa pelos objetos da lista; [visit] devolve `true` para não entrar num bloco já lido. */
    private fun walk(node: Any?, visit: (String, JSONObject) -> Boolean) {
        when (node) {
            is JSONObject -> {
                val keys = node.keys()
                while (keys.hasNext()) {
                    val key = keys.next()
                    if (key in SKIPPED) continue
                    val child = node.opt(key)
                    if (child is JSONObject && visit(key, child)) continue
                    walk(child, visit)
                }
            }
            is JSONArray -> for (i in 0 until node.length()) walk(node.opt(i), visit)
        }
    }

    /** Passa por todos os objetos de [node], sem pular nada. */
    fun walkAll(node: Any?, visit: (String, JSONObject) -> Unit) {
        when (node) {
            is JSONObject -> {
                val keys = node.keys()
                while (keys.hasNext()) {
                    val key = keys.next()
                    val child = node.opt(key)
                    if (child is JSONObject) visit(key, child)
                    walkAll(child, visit)
                }
            }
            is JSONArray -> for (i in 0 until node.length()) walkAll(node.opt(i), visit)
        }
    }
}
