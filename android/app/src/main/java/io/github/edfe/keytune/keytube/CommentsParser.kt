package io.github.edfe.keytune.keytube

import org.json.JSONArray
import org.json.JSONObject

/**
 * Lê os comentários do YouTube comum, de vídeos e de posts. Desde 2024 cada comentário
 * chega em duas partes: o cartão (`commentViewModel`), só com chaves, e os dados dele nas
 * `frameworkUpdates` (o texto, o autor, os números e os comandos de curtir, responder,
 * editar e apagar). Sem a conta, os comandos vêm vazios e a página não traz como escrever.
 */
object CommentsParser {
    /** A continuação que abre os comentários de um vídeo, na resposta de `next`. */
    fun videoCommentsToken(root: JSONObject): String? {
        var token: String? = null
        WebParser.walkAll(root) { key, value ->
            if (token == null && key == "itemSectionRenderer" &&
                (value.optString("sectionIdentifier") == "comment-item-section" || value.optString("targetId") == "comments-section")
            ) {
                token = WebParser.findContinuationToken(value)
            }
        }
        if (token != null) return token
        val panels = root.optJSONArray("engagementPanels") ?: return null
        for (i in 0 until panels.length()) {
            val panel = panels.optJSONObject(i)?.optJSONObject("engagementPanelSectionListRenderer") ?: continue
            if (!panel.optString("panelIdentifier").contains("comment")) continue
            panel.optJSONObject("content")?.let { content -> WebParser.findContinuationToken(content)?.let { return it } }
        }
        return null
    }

    /**
     * A mesma lista com os mais recentes primeiro. Num vídeo, o menu de ordem vem no painel
     * de comentários da resposta de `next`; num post, no cabeçalho da própria lista.
     */
    fun newestToken(root: JSONObject): String? {
        var token: String? = null
        WebParser.walkAll(root) { key, value ->
            if (token == null && key == "sortFilterSubMenuRenderer") {
                val item = value.optJSONArray("subMenuItems")?.optJSONObject(1) ?: return@walkAll
                token = WebParser.findContinuationToken(item)
            }
        }
        return token
    }

    /** A continuação que abre os comentários de um post, na página dele (`FEpost_detail`). */
    fun postCommentsToken(root: JSONObject): String? {
        var token: String? = null
        WebParser.walkAll(root) { key, value ->
            if (token == null && key == "itemSectionRenderer") {
                val contents = value.optJSONArray("contents") ?: return@walkAll
                for (i in 0 until contents.length()) {
                    contents.optJSONObject(i)?.optJSONObject("continuationItemRenderer")?.let { token = WebParser.findContinuationToken(it) }
                }
            }
        }
        return token
    }

    /** Uma página de comentários ou de respostas. */
    fun page(root: JSONObject): CommentsPage {
        val entities = entities(root)
        val comments = mutableListOf<YouTubeComment>()
        var next: String? = null
        var createParams: String? = null
        var countText = ""
        var newest: String? = null
        for (items in continuationItems(root)) {
            for (i in 0 until items.length()) {
                val item = items.optJSONObject(i) ?: continue
                item.optJSONObject("commentsHeaderRenderer")?.let { header ->
                    countText = WebParser.text(header.optJSONObject("countText"))
                    header.optJSONObject("createRenderer")?.let { createParams = WebParser.findString(it, "createCommentParams") }
                    newest = newestToken(header)
                }
                item.optJSONObject("commentThreadRenderer")?.let { thread ->
                    val view = thread.optJSONObject("commentViewModel")?.let { it.optJSONObject("commentViewModel") ?: it }
                    val replies = thread.optJSONObject("replies")?.optJSONObject("commentRepliesRenderer")
                    view?.let { comment(it, entities, replies?.let(WebParser::findContinuationToken)) }?.let(comments::add)
                }
                item.optJSONObject("commentViewModel")?.let { view -> comment(view, entities, null)?.let(comments::add) }
                item.optJSONObject("continuationItemRenderer")?.let { next = WebParser.findContinuationToken(it) }
            }
        }
        return CommentsPage(comments.distinctBy { it.id }, next, createParams, countText, newest)
    }

    /** As listas da resposta: a primeira página (`reload...`) ou a seguinte (`append...`). */
    private fun continuationItems(root: JSONObject): List<JSONArray> {
        val lists = mutableListOf<JSONArray>()
        val endpoints = root.optJSONArray("onResponseReceivedEndpoints") ?: return lists
        for (i in 0 until endpoints.length()) {
            val endpoint = endpoints.optJSONObject(i) ?: continue
            val command = endpoint.optJSONObject("reloadContinuationItemsCommand") ?: endpoint.optJSONObject("appendContinuationItemsAction") ?: continue
            command.optJSONArray("continuationItems")?.let(lists::add)
        }
        return lists
    }

    private fun entities(root: JSONObject): Map<String, JSONObject> {
        val map = HashMap<String, JSONObject>()
        val mutations = root.optJSONObject("frameworkUpdates")?.optJSONObject("entityBatchUpdate")?.optJSONArray("mutations") ?: return map
        for (i in 0 until mutations.length()) {
            val mutation = mutations.optJSONObject(i) ?: continue
            val key = mutation.optString("entityKey")
            val payload = mutation.optJSONObject("payload") ?: continue
            if (key.isNotEmpty()) map[key] = payload
        }
        return map
    }

    private fun comment(view: JSONObject, entities: Map<String, JSONObject>, repliesToken: String?): YouTubeComment? {
        val entity = entities[view.optString("commentKey")]?.optJSONObject("commentEntityPayload") ?: return null
        val properties = entity.optJSONObject("properties") ?: return null
        val id = properties.optString("commentId").ifEmpty { view.optString("commentId") }.ifEmpty { return null }
        val author = entity.optJSONObject("author")
        val toolbar = entity.optJSONObject("toolbar")
        val state = entities[view.optString("toolbarStateKey")]?.optJSONObject("engagementToolbarStateEntityPayload")
        val surface = Surface()
        entities[view.optString("toolbarSurfaceKey")]?.optJSONObject("engagementToolbarSurfaceEntityPayload")?.let(surface::read)
        entities[view.optString("commentSurfaceKey")]?.optJSONObject("commentSurfaceEntityPayload")?.let(surface::read)
        return YouTubeComment(
            id = id,
            author = author?.optString("displayName").orEmpty().trim(),
            text = properties.optJSONObject("content")?.optString("content").orEmpty().trim(),
            published = properties.optString("publishedTime").trim(),
            likes = toolbar?.optString("likeCountNotliked").orEmpty().trim(),
            replyCount = toolbar?.optString("replyCount").orEmpty().trim(),
            repliesToken = repliesToken,
            isPinned = view.has("pinnedText") || properties.has("pinnedText"),
            isMine = author?.optBoolean("isCurrentUser") == true,
            isLiked = state?.optString("likeState") == "TOOLBAR_LIKE_STATE_LIKED",
            replyParams = surface.replyParams,
            likeAction = surface.likeAction,
            unlikeAction = surface.unlikeAction,
            deleteAction = surface.deleteAction,
            editParams = surface.editParams,
            editReplyParams = surface.editReplyParams,
        )
    }

    /** Os comandos que a conta tem sobre o comentário; vazios sem ela. */
    private class Surface {
        var replyParams: String? = null
        var likeAction: String? = null
        var unlikeAction: String? = null
        var deleteAction: String? = null
        var editParams: String? = null
        var editReplyParams: String? = null

        fun read(payload: JSONObject) {
            replyParams = replyParams ?: payload.optJSONObject("replyCommand")?.let { WebParser.findString(it, "createReplyParams") }
            likeAction = likeAction ?: actionOf(payload.optJSONObject("likeCommand"))
            unlikeAction = unlikeAction ?: actionOf(payload.optJSONObject("unlikeCommand"))
            val menu = payload.optJSONObject("menuCommand") ?: return
            WebParser.walkAll(menu) { key, value ->
                if (key != "menuServiceItemRenderer" && key != "menuNavigationItemRenderer") return@walkAll
                when (value.optJSONObject("icon")?.optString("iconType")) {
                    "DELETE" -> deleteAction = deleteAction ?: actionOf(value)
                    "EDIT" -> {
                        editParams = editParams ?: WebParser.findString(value, "updateCommentParams")
                        editReplyParams = editReplyParams ?: WebParser.findString(value, "updateReplyParams")
                    }
                }
            }
        }

        private fun actionOf(node: JSONObject?): String? {
            node ?: return null
            var action: String? = null
            WebParser.walkAll(node) { key, value ->
                if (action == null && key == "performCommentActionEndpoint") action = value.optString("action").ifEmpty { null }
            }
            return action
        }
    }
}
