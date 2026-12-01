package io.github.edfe.keytune.keytube

/**
 * O que o YouTube comum devolve além das listas de vídeos: comentários, mensagens do chat
 * ao vivo, posts, a página "Sobre" de um canal e o que a conta acompanha nele. Os tokens
 * guardados aqui são os que o próprio YouTube manda para agir sobre cada coisa depois.
 */

/** Um comentário (ou uma resposta) e o que a conta pode fazer com ele. */
data class YouTubeComment(
    val id: String,
    val author: String,
    val text: String,
    val published: String = "",
    val likes: String = "",
    val replyCount: String = "",
    /** A continuação que abre as respostas; só nos comentários principais. */
    val repliesToken: String? = null,
    val isPinned: Boolean = false,
    val isMine: Boolean = false,
    val isLiked: Boolean = false,
    val replyParams: String? = null,
    val likeAction: String? = null,
    val unlikeAction: String? = null,
    val deleteAction: String? = null,
    val editParams: String? = null,
    val editReplyParams: String? = null,
) {
    val canReply: Boolean get() = replyParams != null
    val canEdit: Boolean get() = editParams != null || editReplyParams != null
    val canDelete: Boolean get() = deleteAction != null
}

/**
 * Uma página de comentários. [createParams] só vem quando a conta pode escrever ali;
 * [newestToken] é a mesma lista com os mais recentes primeiro.
 */
data class CommentsPage(
    val comments: List<YouTubeComment>,
    val nextToken: String? = null,
    val createParams: String? = null,
    val countText: String = "",
    val newestToken: String? = null,
)

/** Uma mensagem do chat ao vivo; [amount] é o valor de um Super Chat. */
data class LiveChatMessage(val id: String, val author: String, val text: String, val amount: String = "")

/**
 * O que um pedido ao chat trouxe: as mensagens novas, a continuação e quanto esperar até
 * pedir de novo. Sem [sendParams], [restriction] diz por que a conta não pode escrever.
 */
data class LiveChatBatch(
    val messages: List<LiveChatMessage>,
    val continuation: String?,
    val timeoutMs: Long,
    val sendParams: String?,
    val restriction: String?,
)

/** Um post da aba "Posts" de um canal. */
data class YouTubePost(
    val id: String,
    val author: String,
    val text: String,
    val published: String = "",
    val likes: String = "",
    /** O vídeo que o post mostra, quando há. */
    val videoId: String? = null,
    val videoTitle: String = "",
    /** O que abre a página do post, de onde saem os comentários dele. */
    val detailParams: String? = null,
)

data class PostsPage(val posts: List<YouTubePost>, val nextToken: String?)

/** A página "Sobre" de um canal. */
data class ChannelAbout(
    val description: String = "",
    val subscribers: String = "",
    val videos: String = "",
    val views: String = "",
    val joined: String = "",
    val country: String = "",
    val url: String = "",
    val links: List<String> = emptyList(),
)

/** Se a conta está inscrita num canal e o que o sino dele avisa. */
data class ChannelState(val subscribed: Boolean, val bell: Bell?) {
    /** Os três avisos do sino, na ordem do YouTube; [index] é o que o pedido leva. */
    enum class Bell(val index: Int) { ALL(2), PERSONALIZED(1), NONE(3) }
}

/** Uma notificação da conta e o que a marca como lida ou a oculta. */
data class YouTubeNotification(
    val id: String,
    val message: String,
    val sent: String = "",
    val read: Boolean = false,
    val videoId: String? = null,
    /** O comentário a que a notificação se refere, quando ela é de um comentário. */
    val commentId: String? = null,
    val readToken: String? = null,
    val hideToken: String? = null,
)

data class NotificationsPage(val notifications: List<YouTubeNotification>, val nextToken: String?)

/** O que o YouTube manda para registrar uma reprodução no histórico da conta. */
data class PlaybackTracking(val playbackUrl: String, val watchtimeUrl: String?)
