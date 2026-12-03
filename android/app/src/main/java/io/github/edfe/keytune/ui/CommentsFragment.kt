package io.github.edfe.keytune.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.text.InputType
import android.view.View
import androidx.core.content.getSystemService
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.CommentsPage
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.YouTubeComment
import io.github.edfe.keytune.keytube.YouTubePost
import io.github.edfe.keytune.keytube.YouTubeWeb
import io.github.edfe.keytune.playback.Cues
import kotlinx.coroutines.Job

/**
 * Os comentários de um vídeo ou de um post do YouTube, como a lista de comentários do
 * KeyTune para Windows: "Escrever um comentário..." no alto (com a conta), cada
 * comentário com o autor, o texto e os detalhes, e "Carregar mais" no fim. Tocar num
 * comentário com respostas abre as respostas na mesma tela; o Voltar volta à lista, com o
 * foco no comentário de onde se saiu. Ler funciona sem conta; escrever, responder,
 * curtir, editar e apagar pedem a conta do YouTube conectada no KeyTube.
 */
class CommentsFragment : ListScreen() {
    private val args: Bundle get() = requireArguments()
    private val shownTitle: String get() = args.getString(ARG_TITLE).orEmpty()
    private val videoId: String? get() = args.getString(ARG_VIDEO)

    private val post: YouTubePost?
        get() = args.getString(ARG_POST_ID)?.let { id ->
            YouTubePost(
                id = id,
                author = args.getString(ARG_POST_AUTHOR).orEmpty(),
                text = args.getString(ARG_POST_TEXT).orEmpty(),
                detailParams = args.getString(ARG_POST_PARAMS),
            )
        }

    private val source: YouTubeWeb.CommentsSource
        get() = if (videoId != null) YouTubeWeb.CommentsSource.VIDEO else YouTubeWeb.CommentsSource.POST

    override val screenTitle: String get() = getString(R.string.comments_title, shownTitle)

    private val web: YouTubeWeb get() = app.youTubeWeb
    private val signedIn: Boolean get() = app.keyTubeAccount.isSignedIn

    private var comments: List<YouTubeComment> = emptyList()
    private var nextToken: String? = null
    private var createParams: String? = null
    private var countText = ""
    private var newestToken: String? = null
    private var newest = false

    /** O comentário cujas respostas estão na tela; `null` na lista principal. */
    private var parent: YouTubeComment? = null
    private var replies: List<YouTubeComment> = emptyList()
    private var repliesNext: String? = null

    private var loadingMore = false
    private var job: Job? = null
    private var shownSignedIn: Boolean? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        shownSignedIn = signedIn
        setHeading(screenTitle)
        updateActions()
        reload()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // Volta do login: com a conta, os comentários vêm com o que ela pode fazer.
        if (!hidden && isViewReady && shownSignedIn != signedIn) {
            shownSignedIn = signedIn
            reload()
        }
    }

    // --- Ações da tela ---------------------------------------------------------

    private fun updateActions() {
        val actions = mutableListOf<ScreenAction>()
        if (parent == null && (videoId != null || newestToken != null || newest)) {
            val label = getString(if (newest) R.string.comments_sort_top else R.string.comments_sort_newest)
            actions += ScreenAction(label) {
                newest = !newest
                updateActions()
                reload(notice = getString(if (newest) R.string.comments_sorted_newest else R.string.comments_sorted_top))
            }
        }
        actions += ScreenAction(getString(R.string.refresh)) {
            val current = parent
            if (current != null) openReplies(current) else reload()
        }
        setActions(actions)
    }

    // --- Lista principal -------------------------------------------------------

    private fun reload(notice: String? = null) {
        job?.cancel()
        loadingMore = false
        parent = null
        replies = emptyList()
        repliesNext = null
        setCanGoBack(false)
        setHeading(screenTitle)
        showRows(emptyList(), getString(R.string.loading))
        val wantNewest = newest
        job = background(work = { firstPage(wantNewest) }, onError = { exc -> showError(exc) }) { page ->
            comments = page.comments
            nextToken = page.nextToken
            createParams = page.createParams
            countText = page.countText
            if (page.newestToken != null) newestToken = page.newestToken
            setHeading(if (countText.isEmpty()) screenTitle else getString(R.string.comments_heading_count, screenTitle, countText))
            updateActions()
            render(focusIndex = 0)
            val count = if (comments.isEmpty()) getString(R.string.comments_empty)
            else countText.ifEmpty { getString(R.string.comments_loaded, comments.size) }
            announce(listOfNotNull(notice, count).joinToString(" "))
        }
    }

    private fun firstPage(wantNewest: Boolean): CommentsPage {
        videoId?.let { return web.videoComments(it, wantNewest) }
        val item = post ?: return CommentsPage(emptyList())
        val token = newestToken
        return if (wantNewest && token != null) web.comments(YouTubeWeb.CommentsSource.POST, token) else web.postComments(item)
    }

    private fun showError(exc: Exception) {
        loadingMore = false
        val message = KeyTubeException.message(requireContext(), exc)
        showRows(emptyList(), message)
        announce(message)
    }

    // --- Respostas -------------------------------------------------------------

    private fun openReplies(comment: YouTubeComment) {
        val token = comment.repliesToken ?: return
        job?.cancel()
        loadingMore = false
        parent = comment
        replies = emptyList()
        repliesNext = null
        setCanGoBack(true)
        setHeading(getString(R.string.comments_replies_title, comment.author))
        updateActions()
        showRows(emptyList(), getString(R.string.loading))
        job = background(work = { web.comments(source, token) }, onError = { exc -> showError(exc) }) { page ->
            replies = page.comments.filter { it.id != comment.id }
            repliesNext = page.nextToken
            render(focusIndex = 0)
            announce(getString(R.string.comments_replies_loaded, replies.size))
        }
    }

    /** O Voltar sai das respostas e volta à lista, com o foco no comentário delas. */
    override fun onBack() {
        val current = parent ?: return
        job?.cancel()
        loadingMore = false
        parent = null
        replies = emptyList()
        repliesNext = null
        setCanGoBack(false)
        setHeading(if (countText.isEmpty()) screenTitle else getString(R.string.comments_heading_count, screenTitle, countText))
        updateActions()
        render(focusId = rowId(current))
    }

    // --- Linhas ----------------------------------------------------------------

    private fun rowId(comment: YouTubeComment) = "c:" + comment.id

    private fun render(focusIndex: Int? = null, focusId: String? = null) {
        val current = parent
        val rows = mutableListOf<Row>()
        if (current == null) {
            if (!signedIn) {
                rows += Row(
                    id = "write",
                    title = getString(R.string.comments_sign_in_to_write),
                    clickLabel = getString(R.string.keytube_connect),
                    onClick = { main.push(KeyTubeLoginFragment()) },
                )
            } else if (createParams != null) {
                rows += Row(
                    id = "write",
                    title = getString(R.string.comments_write_row),
                    clickLabel = getString(R.string.comments_write),
                    onClick = { write() },
                )
            }
            if (comments.isEmpty()) rows += Row(id = "none", title = getString(R.string.comments_empty))
            comments.forEach { rows += commentRow(it, inReplies = false) }
            moreRow(nextToken)?.let { rows += it }
        } else {
            if (signedIn && current.canReply) {
                rows += Row(
                    id = "reply",
                    title = getString(R.string.comments_reply_row, current.author),
                    clickLabel = getString(R.string.comments_reply),
                    onClick = { reply(current) },
                )
            }
            replies.forEach { rows += commentRow(it, inReplies = true) }
            moreRow(repliesNext)?.let { rows += it }
        }
        val index = focusId?.let { id -> rows.indexOfFirst { it.id == id }.takeIf { it >= 0 } } ?: focusIndex
        showRows(rows, getString(if (current == null) R.string.comments_empty else R.string.comments_no_replies), index)
    }

    private fun moreRow(token: String?): Row? = when {
        loadingMore -> Row(id = "more", title = getString(R.string.loading))
        token != null -> Row(
            id = "more",
            title = getString(R.string.keytube_load_more),
            clickLabel = getString(R.string.keytube_load_more),
            onClick = { loadMore() },
        )
        else -> null
    }

    private fun commentRow(comment: YouTubeComment, inReplies: Boolean): Row {
        val details = buildList {
            if (comment.isPinned) add(getString(R.string.comments_pinned))
            if (comment.published.isNotEmpty()) add(comment.published)
            if (comment.likes.isNotEmpty() && comment.likes != "0") add(getString(R.string.comments_likes, comment.likes))
            if (comment.isLiked) add(getString(R.string.comments_liked_by_you))
            if (!inReplies && comment.repliesToken != null && comment.replyCount.isNotEmpty()) {
                add(getString(R.string.comments_replies_count, comment.replyCount))
            }
        }
        val opensReplies = !inReplies && comment.repliesToken != null
        val actions = buildList {
            if (opensReplies) add(RowAction(getString(R.string.comments_see_replies)) { openReplies(comment) })
            add(RowAction(getString(R.string.comments_read_whole)) { readWhole(comment) })
            if (signedIn) {
                if (comment.canReply) add(RowAction(getString(R.string.comments_reply)) { reply(comment) })
                if (comment.isLiked && comment.unlikeAction != null) {
                    add(RowAction(getString(R.string.comments_unlike)) { rate(comment, like = false) })
                } else if (!comment.isLiked && comment.likeAction != null) {
                    add(RowAction(getString(R.string.comments_like)) { rate(comment, like = true) })
                }
                if (comment.canEdit) add(RowAction(getString(R.string.comments_edit)) { edit(comment) })
                if (comment.canDelete) add(RowAction(getString(R.string.comments_delete)) { delete(comment) })
            }
            add(RowAction(getString(R.string.comments_copy)) { copy(comment) })
        }
        return Row(
            id = rowId(comment),
            title = getString(R.string.comments_row, comment.author, comment.text),
            detail = details.joinToString(", "),
            clickLabel = getString(if (opensReplies) R.string.comments_see_replies else R.string.comments_read_whole),
            onClick = { if (opensReplies) openReplies(comment) else readWhole(comment) },
            actions = actions,
        )
    }

    private fun loadMore() {
        if (loadingMore) return
        val inReplies = parent
        val token = (if (inReplies != null) repliesNext else nextToken) ?: return
        loadingMore = true
        Cues.play(Cue.LOADING)
        render()
        job = background(
            work = { web.comments(source, token) },
            onError = { exc ->
                loadingMore = false
                render()
                announce(KeyTubeException.message(requireContext(), exc))
            },
        ) { page ->
            loadingMore = false
            val firstNew = page.comments.firstOrNull()
            if (inReplies != null) {
                replies = (replies + page.comments).distinctBy { it.id }
                repliesNext = page.nextToken
            } else {
                comments = (comments + page.comments).distinctBy { it.id }
                nextToken = page.nextToken
            }
            render(focusId = firstNew?.let(::rowId))
            announce(getString(R.string.keytube_more_loaded, page.comments.size))
        }
    }

    // --- O que a conta faz -----------------------------------------------------

    private fun askComment(title: String, label: String, initial: String = "", onText: (String) -> Unit) {
        Dialogs.askText(
            requireContext(),
            title,
            label,
            initial = initial,
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_MULTI_LINE,
            onOk = onText,
        )
    }

    /**
     * Roda uma ação da conta, como no Windows: ao terminar toca [doneCue] (o sucesso, ou a
     * curtida); o erro toca o som de falha e sai com a frase de [failure] e o motivo.
     */
    private fun runAction(work: () -> Unit, failure: Int, doneCue: Cue = Cue.SUCCESS, onDone: () -> Unit) {
        background(
            work = work,
            onError = { exc ->
                Cues.play(requireContext(), Cue.FAILURE)
                announce(getString(failure) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
            },
        ) {
            Cues.play(requireContext(), doneCue)
            onDone()
        }
    }

    private fun write() {
        val params = createParams ?: return
        askComment(getString(R.string.comments_write), getString(R.string.comments_write_label)) { text ->
            runAction({ web.createComment(params, text) }, R.string.comments_publish_failed) {
                reload(notice = getString(R.string.comments_published))
            }
        }
    }

    private fun reply(comment: YouTubeComment) {
        askComment(getString(R.string.comments_reply_title, comment.author), getString(R.string.comments_reply_label)) { text ->
            runAction({ web.reply(comment, text) }, R.string.comments_reply_failed) {
                announce(getString(R.string.comments_reply_published), AnnounceKind.CONFIRMATIONS)
                // Dentro das respostas desse comentário, a lista volta com a nova.
                val current = parent
                if (current != null && (current.id == comment.id || replies.any { it.id == comment.id })) openReplies(current)
            }
        }
    }

    private fun rate(comment: YouTubeComment, like: Boolean) {
        runAction({ web.rate(comment, like) }, R.string.comments_rate_failed, doneCue = if (like) Cue.LIKE else Cue.UNLIKE) {
            replaceComment(comment.copy(isLiked = like))
            announce(getString(if (like) R.string.comments_liked else R.string.comments_unliked, comment.author), AnnounceKind.CONFIRMATIONS)
        }
    }

    private fun edit(comment: YouTubeComment) {
        askComment(getString(R.string.comments_edit_title), getString(R.string.comments_edit_label), initial = comment.text) { text ->
            runAction({ web.edit(comment, text) }, R.string.comments_edit_failed) {
                replaceComment(comment.copy(text = text))
                announce(getString(R.string.comments_edited), AnnounceKind.CONFIRMATIONS)
            }
        }
    }

    private fun delete(comment: YouTubeComment) {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.comments_delete_title),
            getString(R.string.comments_delete_message),
            getString(R.string.comments_delete_confirm),
        ) {
            runAction({ web.delete(comment) }, R.string.comments_delete_failed) {
                val inReplies = parent != null
                val list = if (inReplies) replies else comments
                val index = list.indexOfFirst { it.id == comment.id }
                if (inReplies) replies = replies.filter { it.id != comment.id } else comments = comments.filter { it.id != comment.id }
                val remaining = if (inReplies) replies else comments
                render(focusId = remaining.getOrNull(index.coerceAtMost(remaining.lastIndex).coerceAtLeast(0))?.let(::rowId))
                announce(getString(R.string.comments_deleted), AnnounceKind.CONFIRMATIONS)
            }
        }
    }

    private fun replaceComment(updated: YouTubeComment) {
        val inReplies = replies.any { it.id == updated.id }
        if (inReplies) {
            replies = replies.map { if (it.id == updated.id) updated else it }
        } else {
            comments = comments.map { if (it.id == updated.id) updated else it }
        }
        // Na mesma vista: o foco do TalkBack fica no comentário e ele lê o detalhe novo.
        if ((parent != null) == inReplies) replaceRow(commentRow(updated, inReplies))
    }

    private fun readWhole(comment: YouTubeComment) {
        val details = buildList {
            if (comment.published.isNotEmpty()) add(comment.published)
            if (comment.likes.isNotEmpty() && comment.likes != "0") add(getString(R.string.comments_likes, comment.likes))
        }
        val text = if (details.isEmpty()) comment.text else comment.text + "\n\n" + details.joinToString(", ")
        Dialogs.showText(requireContext(), getString(R.string.comments_by, comment.author), text)
    }

    private fun copy(comment: YouTubeComment) {
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(comment.author, comment.text))
        announce(getString(R.string.comments_copied))
    }

    companion object {
        private const val ARG_TITLE = "title"
        private const val ARG_VIDEO = "video"
        private const val ARG_POST_ID = "post_id"
        private const val ARG_POST_AUTHOR = "post_author"
        private const val ARG_POST_TEXT = "post_text"
        private const val ARG_POST_PARAMS = "post_params"
        private const val POST_TITLE_LENGTH = 60

        /** Os comentários do vídeo [videoId]; [title] é o nome dele, no título da tela. */
        fun openVideo(main: MainActivity, videoId: String, title: String) {
            main.push(CommentsFragment().apply { arguments = bundleOf(ARG_TITLE to title, ARG_VIDEO to videoId) })
        }

        /** Os comentários de um post de canal; o começo do texto dele vai no título. */
        fun openPost(main: MainActivity, post: YouTubePost) {
            val text = post.text.replace('\n', ' ').trim()
            val title = when {
                text.isEmpty() -> post.author
                text.length > POST_TITLE_LENGTH -> text.take(POST_TITLE_LENGTH).trimEnd() + "…"
                else -> text
            }
            main.push(
                CommentsFragment().apply {
                    arguments = bundleOf(
                        ARG_TITLE to title,
                        ARG_POST_ID to post.id,
                        ARG_POST_AUTHOR to post.author,
                        ARG_POST_TEXT to post.text,
                        ARG_POST_PARAMS to post.detailParams,
                    )
                },
            )
        }
    }
}
