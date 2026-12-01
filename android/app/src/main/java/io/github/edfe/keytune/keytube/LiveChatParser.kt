package io.github.edfe.keytune.keytube

import org.json.JSONObject

/**
 * Lê o chat de uma transmissão ao vivo. A primeira resposta traz as mensagens recentes; as
 * seguintes, só as que chegaram desde a anterior, e cada uma diz quanto esperar até a
 * próxima consulta, como o site faz.
 */
object LiveChatParser {
    private const val DEFAULT_TIMEOUT_MS = 5_000L
    private val MESSAGE_RENDERERS = listOf(
        "liveChatTextMessageRenderer",
        "liveChatPaidMessageRenderer",
        "liveChatMembershipItemRenderer",
        "liveChatPaidStickerRenderer",
    )

    /** A continuação que abre o chat, na resposta de `next`; `null` sem chat ou numa reprise. */
    fun chatToken(root: JSONObject): String? {
        var token: String? = null
        WebParser.walkAll(root) { key, value ->
            if (token == null && key == "liveChatRenderer" && !value.optBoolean("isReplay")) {
                val continuations = value.optJSONArray("continuations") ?: return@walkAll
                token = WebParser.findContinuationToken(org.json.JSONObject().put("c", continuations))
            }
        }
        return token
    }

    fun batch(root: JSONObject): LiveChatBatch? {
        val chat = root.optJSONObject("continuationContents")?.optJSONObject("liveChatContinuation") ?: return null
        val messages = mutableListOf<LiveChatMessage>()
        chat.optJSONObject("itemList")?.optJSONObject("liveChatItemListRenderer")?.optJSONArray("items")?.let { items ->
            for (i in 0 until items.length()) items.optJSONObject(i)?.let { message(it) }?.let(messages::add)
        }
        chat.optJSONArray("actions")?.let { actions ->
            for (i in 0 until actions.length()) {
                actions.optJSONObject(i)?.optJSONObject("addChatItemAction")?.optJSONObject("item")?.let { message(it) }?.let(messages::add)
            }
        }
        var continuation: String? = null
        var timeout = DEFAULT_TIMEOUT_MS
        chat.optJSONArray("continuations")?.optJSONObject(0)?.let { first ->
            val keys = first.keys()
            while (keys.hasNext()) {
                val data = first.optJSONObject(keys.next()) ?: continue
                continuation = data.optString("continuation").ifEmpty { null }
                if (data.has("timeoutMs")) timeout = data.optLong("timeoutMs", DEFAULT_TIMEOUT_MS)
            }
        }
        val panel = chat.optJSONObject("actionPanel")
        val sendParams = panel?.optJSONObject("liveChatMessageInputRenderer")?.let { input ->
            var params: String? = null
            WebParser.walkAll(input) { key, value ->
                if (params == null && key == "sendLiveChatMessageEndpoint") params = value.optString("params").ifEmpty { null }
            }
            params
        }
        val restriction = if (sendParams != null) null else panel?.let(::restrictionText)
        return LiveChatBatch(messages.distinctBy { it.id }, continuation, timeout.coerceIn(1_000L, 30_000L), sendParams, restriction)
    }

    private fun restrictionText(panel: JSONObject): String? {
        panel.optJSONObject("liveChatRestrictedParticipationRenderer")?.let { return WebParser.text(it.optJSONObject("message")).ifEmpty { null } }
        panel.optJSONObject("liveChatMessageInputRenderer")?.let { return null }
        // Sem a conta, o painel é o botão de entrar ("Faça login para bater papo").
        var label: String? = null
        WebParser.walkAll(panel) { key, value ->
            if (label == null && (key == "messageRenderer" || key == "buttonRenderer")) {
                label = WebParser.text(value.optJSONObject("text")).ifEmpty { null }
            }
        }
        return label
    }

    private fun message(item: JSONObject): LiveChatMessage? {
        val key = MESSAGE_RENDERERS.firstOrNull { item.has(it) } ?: return null
        val renderer = item.optJSONObject(key) ?: return null
        val id = renderer.optString("id").ifEmpty { return null }
        val notice = renderer.optJSONObject("headerSubtext")?.let(::messageText).orEmpty()
        val sticker = renderer.optJSONObject("sticker")?.optJSONObject("accessibility")
            ?.optJSONObject("accessibilityData")?.optString("label").orEmpty()
        val text = listOf(notice, renderer.optJSONObject("message")?.let(::messageText).orEmpty(), sticker)
            .filter { it.isNotEmpty() }.joinToString(" ")
        val amount = WebParser.text(renderer.optJSONObject("purchaseAmountText"))
        if (text.isEmpty() && amount.isEmpty()) return null
        return LiveChatMessage(id, WebParser.text(renderer.optJSONObject("authorName")), text, amount)
    }

    /** O texto de uma mensagem, com o emoji no lugar da figura (ou o atalho do emoji do canal). */
    private fun messageText(message: JSONObject): String {
        message.optString("simpleText").takeIf { it.isNotEmpty() }?.let { return it.trim() }
        val runs = message.optJSONArray("runs") ?: return ""
        return buildString {
            for (i in 0 until runs.length()) {
                val run = runs.optJSONObject(i) ?: continue
                if (run.has("text")) {
                    append(run.optString("text"))
                    continue
                }
                val emoji = run.optJSONObject("emoji") ?: continue
                append(
                    if (emoji.optBoolean("isCustomEmoji")) emoji.optJSONArray("shortcuts")?.optString(0).orEmpty()
                    else emoji.optString("emojiId"),
                )
            }
        }.trim()
    }
}
