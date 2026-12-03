package io.github.edfe.keytune.keytube

import org.json.JSONArray
import org.json.JSONObject

/**
 * Lê as respostas da API interna do YouTube Music (a mesma do site). Ela muda de forma
 * de vez em quando, então a leitura procura os blocos conhecidos em qualquer lugar da
 * resposta em vez de seguir um caminho fixo: as linhas de música
 * (`musicResponsiveListItemRenderer`), os cartões (`musicTwoRowItemRenderer`) e as
 * seções da página inicial.
 */
object InnerTubeParser {
    /** O ponto onde a lista continua; [legacy] diz se ele vai no endereço ou no corpo do pedido. */
    data class Continuation(val token: String, val legacy: Boolean)

    private val ITEM_RENDERERS = setOf("musicResponsiveListItemRenderer", "musicTwoRowItemRenderer")
    private val SHELF_RENDERERS = setOf(
        "musicCarouselShelfRenderer",
        "musicShelfRenderer",
        "gridRenderer",
        "musicImmersiveCarouselShelfRenderer",
        "musicPlaylistShelfRenderer",
    )

    /** Todas as músicas, vídeos, álbuns, playlists e artistas da resposta, na ordem. */
    fun items(root: JSONObject): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        walk(root) { key, value ->
            when (key) {
                "musicResponsiveListItemRenderer" -> {
                    listItem(value)?.let(found::add)
                    true
                }
                "musicTwoRowItemRenderer" -> {
                    twoRowItem(value)?.let(found::add)
                    true
                }
                else -> false
            }
        }
        return found.distinctBy { it.videoId ?: it.openRef ?: it.title }
    }

    /**
     * As faixas de uma fila "a seguir" (a rádio de uma faixa): cada uma num
     * `playlistPanelVideoRenderer`, com o título, o artista e a duração.
     */
    fun queueItems(root: JSONObject): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        walk(root) { key, value ->
            if (key != "playlistPanelVideoRenderer") return@walk false
            val videoId = value.optString("videoId")
            val title = text(value.optJSONObject("title"))
            if (videoId.isNotEmpty() && title.isNotEmpty()) {
                val byline = value.optJSONObject("longBylineText") ?: value.optJSONObject("shortBylineText")
                val artist = byline?.optJSONArray("runs")?.optJSONObject(0)?.optString("text").orEmpty()
                val type = value.optJSONObject("navigationEndpoint")?.optJSONObject("watchEndpoint")
                    ?.optJSONObject("watchEndpointMusicSupportedConfigs")
                    ?.optJSONObject("watchEndpointMusicConfig")?.optString("musicVideoType")
                found += KeyTubeItem(
                    kind = kindOfVideo(type),
                    title = title,
                    subtitle = text(byline),
                    artist = artist,
                    videoId = videoId,
                    durationSeconds = parseDuration(text(value.optJSONObject("lengthText"))),
                )
            }
            true
        }
        return found.distinctBy { it.videoId }
    }

    /** As seções (prateleiras) da página inicial ou de um artista, cada uma com os seus itens. */
    fun shelves(root: JSONObject): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        walk(root) { key, value ->
            if (key !in SHELF_RENDERERS) return@walk false
            val children = items(value)
            val title = shelfTitle(value)
            if (children.isNotEmpty()) {
                found += KeyTubeItem(
                    kind = KeyTubeItem.Kind.SHELF,
                    title = title.ifEmpty { children.first().title },
                    subtitle = children.take(3).joinToString(", ") { it.title },
                    children = children,
                )
            }
            true
        }
        return found
    }

    /**
     * As seções de Moods e gêneros ("Para você", "Moods e momentos", "Gêneros"), cada uma
     * com as suas categorias (`musicNavigationButtonRenderer`), que abrem pelo `params`.
     */
    fun moodSections(root: JSONObject): List<KeyTubeItem> {
        val found = mutableListOf<KeyTubeItem>()
        walk(root) { key, value ->
            if (key != "gridRenderer" && key != "musicCarouselShelfRenderer") return@walk false
            val categories = mutableListOf<KeyTubeItem>()
            walk(value) { childKey, child ->
                if (childKey != "musicNavigationButtonRenderer") return@walk false
                val title = text(child.optJSONObject("buttonText"))
                val params = child.optJSONObject("clickCommand")?.optJSONObject("browseEndpoint")
                    ?.optString("params").orEmpty()
                if (title.isNotEmpty() && params.isNotEmpty()) {
                    categories += KeyTubeItem(kind = KeyTubeItem.Kind.CATEGORY, title = title, openRef = KeyTubeItem.MOOD_PREFIX + params)
                }
                true
            }
            if (categories.isNotEmpty()) {
                val title = shelfTitle(value)
                found += KeyTubeItem(
                    kind = KeyTubeItem.Kind.SHELF,
                    title = title.ifEmpty { categories.first().title },
                    subtitle = categories.take(3).joinToString(", ") { it.title },
                    children = categories,
                )
            }
            true
        }
        return found
    }

    fun continuation(root: JSONObject): Continuation? {
        var result: Continuation? = null
        walk(root) { key, value ->
            if (result != null) return@walk true
            when (key) {
                "nextContinuationData" -> value.optString("continuation").takeIf { it.isNotEmpty() }?.let {
                    result = Continuation(it, legacy = true)
                }
                "continuationCommand" -> value.optString("token").takeIf { it.isNotEmpty() }?.let {
                    result = Continuation(it, legacy = false)
                }
            }
            false
        }
        return result
    }

    /**
     * O nome da conta, do menu da conta (`account/account_menu`): o mesmo que o site
     * mostra no alto do menu. Vazio quando a resposta não traz o nome.
     */
    fun accountName(root: JSONObject): String {
        var name = ""
        walk(root) { key, node ->
            if (name.isEmpty() && key == "activeAccountHeaderRenderer") name = text(node.optJSONObject("accountName"))
            name.isNotEmpty()
        }
        return name
    }

    /** Se a resposta veio de uma sessão aberta (`logged_in` = 1), quando ela diz. */
    fun isLoggedIn(root: JSONObject): Boolean? {
        val tracking = root.optJSONObject("responseContext")?.optJSONArray("serviceTrackingParams") ?: return null
        for (i in 0 until tracking.length()) {
            val params = tracking.optJSONObject(i)?.optJSONArray("params") ?: continue
            for (j in 0 until params.length()) {
                val param = params.optJSONObject(j) ?: continue
                if (param.optString("key") == "logged_in") return param.optString("value") == "1"
            }
        }
        return null
    }

    // --- Blocos -------------------------------------------------------------

    private fun listItem(renderer: JSONObject): KeyTubeItem? {
        val columns = renderer.optJSONArray("flexColumns") ?: JSONArray()
        val columnTexts = (0 until columns.length()).map { index ->
            columns.optJSONObject(index)
                ?.optJSONObject("musicResponsiveListItemFlexColumnRenderer")
                ?.optJSONObject("text")
        }
        val title = text(columnTexts.getOrNull(0))
        if (title.isEmpty()) return null
        val subtitle = columnTexts.drop(1).map(::text).filter { it.isNotEmpty() }.joinToString(" • ")
        val artist = columnTexts.getOrNull(1)?.optJSONArray("runs")?.optJSONObject(0)?.optString("text").orEmpty()
        val titleRun = columnTexts.getOrNull(0)?.optJSONArray("runs")?.optJSONObject(0)
        val watch = renderer.optJSONObject("playlistItemData")?.optString("videoId")?.takeIf { it.isNotEmpty() }
            ?.let { WatchTarget(it, null) }
            ?: watchTarget(renderer.optJSONObject("overlay"))
            ?: watchTarget(titleRun?.optJSONObject("navigationEndpoint"))
        val duration = renderer.optJSONArray("fixedColumns")?.optJSONObject(0)
            ?.optJSONObject("musicResponsiveListItemFixedColumnRenderer")?.optJSONObject("text")
            ?.let(::text)?.let(::parseDuration) ?: -1
        if (watch != null) {
            return KeyTubeItem(
                kind = kindOfVideo(watch.musicVideoType),
                title = title,
                subtitle = subtitle,
                artist = artist,
                videoId = watch.videoId,
                durationSeconds = duration,
                setVideoId = renderer.optJSONObject("playlistItemData")?.optString("playlistSetVideoId")?.takeIf { it.isNotEmpty() },
            )
        }
        val browse = browseTarget(renderer.optJSONObject("navigationEndpoint"))
            ?: browseTarget(titleRun?.optJSONObject("navigationEndpoint"))
            ?: return null
        return KeyTubeItem(kind = browse.kind, title = title, subtitle = subtitle, artist = artist, openRef = browse.id)
    }

    private fun twoRowItem(renderer: JSONObject): KeyTubeItem? {
        val title = text(renderer.optJSONObject("title"))
        if (title.isEmpty()) return null
        val subtitleObject = renderer.optJSONObject("subtitle")
        val subtitle = text(subtitleObject)
        val endpoint = renderer.optJSONObject("navigationEndpoint")
        val watch = watchTarget(endpoint)
        if (watch != null) {
            val artist = subtitleObject?.optJSONArray("runs")?.let { runs ->
                (0 until runs.length()).mapNotNull { runs.optJSONObject(it) }
                    .firstOrNull { it.has("navigationEndpoint") }?.optString("text")
            }.orEmpty()
            return KeyTubeItem(
                kind = kindOfVideo(watch.musicVideoType),
                title = title,
                subtitle = subtitle,
                artist = artist,
                videoId = watch.videoId,
            )
        }
        val browse = browseTarget(endpoint) ?: return null
        return KeyTubeItem(kind = browse.kind, title = title, subtitle = subtitle, openRef = browse.id)
    }

    private fun shelfTitle(shelf: JSONObject): String {
        val header = shelf.optJSONObject("header")
        val candidates = listOfNotNull(
            header?.optJSONObject("musicCarouselShelfBasicHeaderRenderer")?.optJSONObject("title"),
            header?.optJSONObject("gridHeaderRenderer")?.optJSONObject("title"),
            header?.optJSONObject("musicImmersiveCarouselShelfBasicHeaderRenderer")?.optJSONObject("title"),
            shelf.optJSONObject("title"),
        )
        return candidates.map(::text).firstOrNull { it.isNotEmpty() }.orEmpty()
    }

    private class WatchTarget(val videoId: String, val musicVideoType: String?)

    private class BrowseTarget(val id: String, val kind: KeyTubeItem.Kind)

    private fun watchTarget(node: JSONObject?): WatchTarget? {
        node ?: return null
        var target: WatchTarget? = null
        walk(node) { key, value ->
            if (target != null) return@walk true
            if (key == "watchEndpoint") {
                val id = value.optString("videoId")
                if (id.isNotEmpty()) {
                    val type = value.optJSONObject("watchEndpointMusicSupportedConfigs")
                        ?.optJSONObject("watchEndpointMusicConfig")?.optString("musicVideoType")
                    target = WatchTarget(id, type)
                }
                true
            } else {
                false
            }
        }
        return target
    }

    private fun browseTarget(endpoint: JSONObject?): BrowseTarget? {
        val browse = endpoint?.optJSONObject("browseEndpoint") ?: return null
        val id = browse.optString("browseId").takeIf { it.isNotEmpty() } ?: return null
        val pageType = browse.optJSONObject("browseEndpointContextSupportedConfigs")
            ?.optJSONObject("browseEndpointContextMusicConfig")?.optString("pageType").orEmpty()
        val kind = when {
            pageType == "MUSIC_PAGE_TYPE_ALBUM" || pageType == "MUSIC_PAGE_TYPE_AUDIOBOOK" -> KeyTubeItem.Kind.ALBUM
            pageType == "MUSIC_PAGE_TYPE_PLAYLIST" -> KeyTubeItem.Kind.PLAYLIST
            pageType == "MUSIC_PAGE_TYPE_ARTIST" || pageType == "MUSIC_PAGE_TYPE_USER_CHANNEL" -> KeyTubeItem.Kind.ARTIST
            id.startsWith("MPRE") -> KeyTubeItem.Kind.ALBUM
            id.startsWith("VL") -> KeyTubeItem.Kind.PLAYLIST
            id.startsWith("UC") -> KeyTubeItem.Kind.ARTIST
            else -> return null
        }
        return BrowseTarget(id, kind)
    }

    private fun kindOfVideo(musicVideoType: String?): KeyTubeItem.Kind = when (musicVideoType) {
        "MUSIC_VIDEO_TYPE_OMV", "MUSIC_VIDEO_TYPE_UGC", "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" -> KeyTubeItem.Kind.VIDEO
        else -> KeyTubeItem.Kind.SONG
    }

    // --- Utilidades ---------------------------------------------------------

    /** O texto de um bloco `{runs: [...]}` ou `{simpleText: ...}`. */
    fun text(node: JSONObject?): String {
        node ?: return ""
        node.optString("simpleText").takeIf { it.isNotEmpty() }?.let { return it.trim() }
        val runs = node.optJSONArray("runs") ?: return ""
        return buildString { for (i in 0 until runs.length()) append(runs.optJSONObject(i)?.optString("text").orEmpty()) }.trim()
    }

    /** "3:45" ou "1:02:03" em segundos; -1 quando não é uma duração. */
    fun parseDuration(text: String): Long {
        val parts = text.trim().split(':')
        if (parts.size !in 2..3 || parts.any { it.isEmpty() || !it.all(Char::isDigit) }) return -1
        return parts.fold(0L) { total, part -> total * 60 + part.toLong() }
    }

    /**
     * Passa por todos os objetos de [node]. [visit] recebe a chave e o objeto; quando
     * devolve `true`, a busca não entra nele.
     */
    private fun walk(node: Any?, visit: (String, JSONObject) -> Boolean) {
        when (node) {
            is JSONObject -> {
                val keys = node.keys()
                while (keys.hasNext()) {
                    val key = keys.next()
                    val child = node.opt(key)
                    if (child is JSONObject && visit(key, child)) continue
                    walk(child, visit)
                }
            }
            is JSONArray -> for (i in 0 until node.length()) walk(node.opt(i), visit)
        }
    }
}
