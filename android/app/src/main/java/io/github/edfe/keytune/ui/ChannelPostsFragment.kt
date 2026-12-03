package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.PostsPage
import io.github.edfe.keytune.keytube.YouTubePost
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job

/**
 * A pasta Posts de um canal, como no Windows: cada post com o autor, a data e as
 * curtidas. Tocar no post abre os comentários dele; as ações leem o post inteiro e
 * tocam o vídeo que ele mostra, quando há. Aberta do canal, é uma pasta como as da
 * biblioteca: a Pasta acima no topo, o caminho no nome da lista, o som de pasta aberta
 * quando os posts chegam e o de volta ao sair.
 */
class ChannelPostsFragment : ListScreen() {
    private val args: Bundle get() = requireArguments()
    private val channel: String get() = args.getString(ARG_CHANNEL).orEmpty()

    override val screenTitle: String get() = getString(R.string.yt_channel_posts_of, channel)

    private var posts: List<YouTubePost> = emptyList()
    private var nextToken: String? = null
    private var job: Job? = null

    /** Se o som de entrar na pasta ainda vai tocar, quando os posts chegarem (uma vez só). */
    private var openCuePending = false

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        // Aberta como pasta, o Voltar (e a Pasta acima) a fecha com o som de volta.
        val nested = parentList != null
        setCanGoBack(nested)
        openCuePending = nested && savedInstanceState == null
        setHeading(if (nested) nestedHeading(getString(R.string.yt_channel_posts)) else screenTitle)
        val url = args.getString(ARG_URL).orEmpty()
        showStatus(getString(R.string.loading))
        job = background(
            work = {
                val id = app.youTubeWeb.channelId(url) ?: throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE)
                app.youTubeWeb.channelPosts(id)
            },
            onError = ::showError,
        ) { page ->
            posts = page.posts
            nextToken = page.nextToken
            render(focusIndex = 0)
            playOpenCue()
            announce(getString(R.string.keytube_count, posts.size))
        }
    }

    override fun onBack() = closeNested()

    private fun playOpenCue() {
        if (!openCuePending) return
        openCuePending = false
        Cues.play(Cue.OPEN)
    }

    /** Só um aviso ([text]), depois da Pasta acima quando a lista foi aberta como pasta. */
    private fun showStatus(text: String) {
        val rows = nestedUpRow()?.let { up -> listOf(up, Row(id = "status", title = text)) }.orEmpty()
        showRows(rows, text)
    }

    private fun showError(exc: Exception) {
        val message = KeyTubeException.message(requireContext(), exc)
        showStatus(message)
        // Mesmo sem posts, a pasta abriu: o som de entrar toca, e o Voltar sai com o de volta.
        playOpenCue()
        announce(message)
    }

    private fun loadMore() {
        val token = nextToken ?: return
        val firstNew = posts.size
        nextToken = null
        Cues.play(Cue.LOADING)
        render(focusIndex = null, loading = true)
        job = background(
            work = { app.youTubeWeb.morePosts(token) },
            onError = { exc ->
                nextToken = token
                render(focusIndex = null)
                announce(KeyTubeException.message(requireContext(), exc))
            },
        ) { page: PostsPage ->
            posts = posts + page.posts
            nextToken = page.nextToken
            render(focusIndex = leadingCount + firstNew)
            announce(getString(R.string.keytube_more_loaded, page.posts.size))
        }
    }

    /** Quantas linhas vêm antes dos posts: a Pasta acima, quando a lista foi aberta como pasta. */
    private val leadingCount: Int get() = if (parentList != null) 1 else 0

    private fun render(focusIndex: Int?, loading: Boolean = false) {
        val rows = (listOfNotNull(nestedUpRow()) + posts.mapIndexed { index, post -> rowFor(post, index) }).toMutableList()
        val empty = getString(R.string.yt_channel_no_posts)
        // Na pasta sem posts, o aviso fica depois da Pasta acima, como na biblioteca.
        if (posts.isEmpty() && rows.isNotEmpty()) rows += Row(id = "status", title = empty)
        if (loading) {
            rows += Row(id = "more", title = getString(R.string.loading))
        } else if (nextToken != null) {
            rows += Row(
                id = "more",
                title = getString(R.string.keytube_load_more),
                clickLabel = getString(R.string.keytube_load_more),
                onClick = { loadMore() },
            )
        }
        showRows(rows, empty, focusIndex)
    }

    private fun rowFor(post: YouTubePost, index: Int): Row {
        val detail = buildList {
            add(post.author)
            if (post.published.isNotEmpty()) add(post.published)
            if (post.likes.isNotEmpty()) add(getString(R.string.yt_likes, post.likes))
            if (post.videoId != null) add(getString(R.string.yt_post_has_video, post.videoTitle.ifEmpty { post.videoId.orEmpty() }))
        }.joinToString(". ")
        return Row(
            id = "${post.id}-$index",
            title = post.text.ifEmpty { getString(R.string.yt_post_of, post.author) },
            detail = detail,
            clickLabel = getString(R.string.yt_post_comments),
            onClick = { openComments(post) },
            actions = buildList {
                add(RowAction(getString(R.string.yt_post_read)) { readPost(post) })
                add(RowAction(getString(R.string.yt_post_comments)) { openComments(post) })
                if (post.videoId != null) add(RowAction(getString(R.string.yt_post_play_video)) { playVideo(post) })
            },
        )
    }

    private fun openComments(post: YouTubePost) {
        if (post.detailParams == null) {
            announce(getString(R.string.yt_post_no_comments))
            return
        }
        CommentsFragment.openPost(main, post)
    }

    private fun readPost(post: YouTubePost) {
        val lines = buildList {
            add(post.author + (if (post.published.isNotEmpty()) ". " + post.published else ""))
            add("")
            add(post.text)
            if (post.videoId != null) addAll(listOf("", getString(R.string.yt_post_has_video, post.videoTitle.ifEmpty { post.videoId.orEmpty() })))
        }
        Dialogs.showText(requireContext(), getString(R.string.yt_post_of, post.author), lines.joinToString("\n"))
    }

    private fun playVideo(post: YouTubePost) {
        val videoId = post.videoId ?: return
        val title = post.videoTitle.ifEmpty { getString(R.string.keytube_link_video, videoId) }
        val media = MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = title, artist = post.author, videoId = videoId)) ?: return
        main.hub.play(listOf(media), 0)
        announce(getString(R.string.keytube_opening, title))
    }

    companion object {
        private const val ARG_URL = "url"
        private const val ARG_CHANNEL = "channel"

        /** [parent] é o canal de onde os posts foram abertos como pasta. */
        fun create(channelUrl: String, channel: String, parent: ParentList? = null) = ChannelPostsFragment().apply {
            arguments = bundleOf(ARG_URL to channelUrl, ARG_CHANNEL to channel).also { bundle -> parent?.putInto(bundle) }
        }
    }
}
