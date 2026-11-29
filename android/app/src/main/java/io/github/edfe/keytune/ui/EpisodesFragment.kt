package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.MediaItems
import java.text.DateFormat
import java.util.Date

/** Os episódios de um podcast, do mais novo para o mais antigo. */
class EpisodesFragment : ListScreen() {
    private lateinit var show: PodcastShow
    private var episodes: List<PodcastEpisode> = emptyList()
    private var loaded = false

    override val screenTitle: String get() = show.title

    override fun onCreate(savedInstanceState: Bundle?) {
        val args = requireArguments()
        show = PodcastShow(
            title = args.getString(ARG_TITLE).orEmpty(),
            feedUrl = args.getString(ARG_FEED).orEmpty(),
            author = args.getString(ARG_AUTHOR).orEmpty(),
            imageUrl = args.getString(ARG_IMAGE).orEmpty(),
        )
        super.onCreate(savedInstanceState)
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(show.title)
        updateActions()
        if (loaded) showEpisodes(focusIndex = null) else load(refresh = false)
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // Ao voltar do player, o estado de cada episódio (ouvido, onde parou) pode ter mudado.
        if (!hidden && isViewReady && loaded) showEpisodes(focusIndex = null)
    }

    override fun onResume() {
        super.onResume()
        if (isViewReady && loaded) showEpisodes(focusIndex = null)
    }

    private fun updateActions() {
        val subscribed = app.podcastStore.isSubscribed(show.feedUrl)
        setActions(
            listOf(
                ScreenAction(getString(R.string.refresh)) { load(refresh = true) },
                ScreenAction(getString(if (subscribed) R.string.podcast_unsubscribe else R.string.podcast_subscribe)) { toggleSubscription() },
                ScreenAction(getString(R.string.podcast_about)) {
                    Dialogs.showText(requireContext(), show.title, show.description.ifEmpty { getString(R.string.podcast_no_description) })
                },
            ),
        )
    }

    private fun load(refresh: Boolean) {
        showRows(emptyList(), getString(R.string.loading))
        background(
            work = { app.podcasts.feed(show.feedUrl, refresh) },
            onError = {
                showRows(emptyList(), getString(R.string.podcast_feed_error))
                announce(getString(R.string.podcast_feed_error))
            },
        ) { feed ->
            // O feed traz a descrição e às vezes um nome mais novo; o endereço continua o mesmo.
            show = feed.show.copy(feedUrl = show.feedUrl, imageUrl = feed.show.imageUrl.ifEmpty { show.imageUrl })
            if (app.podcastStore.isSubscribed(show.feedUrl)) app.podcastStore.subscribe(show)
            episodes = feed.episodes
            loaded = true
            setHeading(show.title)
            showEpisodes(focusIndex = if (refresh) null else 0)
            announce(getString(R.string.episodes_count, episodes.size))
        }
    }

    private fun showEpisodes(focusIndex: Int?) {
        val dateFormat = DateFormat.getDateInstance(DateFormat.MEDIUM)
        val rows = episodes.mapIndexed { index, episode ->
            val finished = app.podcastStore.isFinished(episode.mediaUrl)
            val resumeAt = app.resume.get(episode.mediaUrl)
            val detail = buildList {
                if (episode.publishedEpochSeconds > 0) add(dateFormat.format(Date(episode.publishedEpochSeconds * 1000)))
                if (episode.durationMs > 0) add(PositionText.format(episode.durationMs))
                when {
                    finished -> add(getString(R.string.episode_finished))
                    resumeAt != null -> add(getString(R.string.episode_stopped_at, PositionText.format(resumeAt)))
                }
            }.joinToString(". ")
            Row(
                id = episode.key,
                title = episode.title,
                detail = detail,
                clickLabel = getString(R.string.play),
                onClick = { play(index) },
                actions = listOf(
                    RowAction(getString(R.string.play_next)) {
                        main.hub.playNext(listOf(MediaItems.episode(show, episode)))
                        announce(getString(R.string.added_next))
                    },
                    RowAction(getString(R.string.add_to_queue)) {
                        main.hub.enqueue(listOf(MediaItems.episode(show, episode)))
                        announce(getString(R.string.added_to_queue))
                    },
                    RowAction(getString(R.string.episode_description)) {
                        Dialogs.showText(requireContext(), episode.title, episode.description.ifEmpty { getString(R.string.podcast_no_description) })
                    },
                    RowAction(getString(if (finished) R.string.episode_mark_unplayed else R.string.episode_mark_played)) {
                        app.podcastStore.setFinished(episode.mediaUrl, !finished)
                        if (!finished) app.resume.remove(episode.mediaUrl)
                        announce(getString(if (finished) R.string.episode_marked_unplayed else R.string.episode_marked_played))
                        showEpisodes(focusIndex = index)
                    },
                ),
            )
        }
        showRows(rows, getString(R.string.episodes_empty), focusIndex)
    }

    /** Só o episódio escolhido vai para a fila: quem ouve podcast quase nunca quer o seguinte. */
    private fun play(index: Int) {
        val episode = episodes.getOrNull(index) ?: return
        main.hub.play(listOf(MediaItems.episode(show, episode)))
    }

    private fun toggleSubscription() {
        if (app.podcastStore.isSubscribed(show.feedUrl)) {
            app.podcastStore.unsubscribe(show.feedUrl)
            announce(getString(R.string.podcast_unsubscribed, show.title))
        } else {
            app.podcastStore.subscribe(show)
            announce(getString(R.string.podcast_subscribed, show.title))
        }
        updateActions()
    }

    companion object {
        private const val ARG_TITLE = "title"
        private const val ARG_FEED = "feed_url"
        private const val ARG_AUTHOR = "author"
        private const val ARG_IMAGE = "image_url"

        fun create(show: PodcastShow) = EpisodesFragment().apply {
            arguments = bundleOf(
                ARG_TITLE to show.title,
                ARG_FEED to show.feedUrl,
                ARG_AUTHOR to show.author,
                ARG_IMAGE to show.imageUrl,
            )
        }
    }
}
