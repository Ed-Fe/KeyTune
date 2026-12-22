package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems

/**
 * Os episódios de um podcast, do mais novo para o mais antigo. Aberto de uma lista dos
 * podcasts, é uma pasta como as da biblioteca: a Pasta acima no topo, o caminho no nome
 * da lista, o som de pasta aberta quando os episódios chegam e o de volta ao sair.
 */
class EpisodesFragment : ListScreen() {
    private lateinit var show: PodcastShow
    private var episodes: List<PodcastEpisode> = emptyList()
    private var loaded = false
    private var openCuePending = false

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
        // Aberta como pasta, o Voltar (e a Pasta acima) a fecha com o som de volta.
        setCanGoBack(parentList != null)
        // O som de entrar na pasta toca uma vez só: não ao girar a tela nem ao recarregar.
        openCuePending = parentList != null && savedInstanceState == null && !loaded
        setHeading(nestedHeading(show.title))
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
                ScreenAction(getString(R.string.download_all)) {
                    DownloadActions.requestAll(main, episodes.map { MediaItems.episode(show, it) }, show.title)
                },
                failedDownloadsAction { show.title },
                findAction(),
            ),
        )
    }

    override fun onBack() = closeNested()

    /** Só um aviso ([text]), depois da Pasta acima quando a lista foi aberta como pasta. */
    private fun showStatus(text: String) {
        val rows = nestedUpRow()?.let { up -> listOf(up, Row(id = "status", title = text)) }.orEmpty()
        showRows(rows, text)
    }

    private fun load(refresh: Boolean) {
        showStatus(getString(R.string.loading))
        background(
            work = { app.podcasts.feed(show.feedUrl, refresh) },
            onError = {
                showStatus(getString(R.string.podcast_feed_error))
                announce(getString(R.string.podcast_feed_error))
            },
        ) { feed ->
            // O feed traz a descrição e às vezes um nome mais novo; o endereço continua o mesmo.
            show = feed.show.copy(feedUrl = show.feedUrl, imageUrl = feed.show.imageUrl.ifEmpty { show.imageUrl })
            if (app.podcastStore.isSubscribed(show.feedUrl)) app.podcastStore.subscribe(show)
            episodes = feed.episodes
            loaded = true
            setHeading(nestedHeading(show.title))
            showEpisodes(focusIndex = if (refresh) null else 0)
            if (openCuePending) {
                openCuePending = false
                Cues.play(Cue.OPEN)
            }
            announce(getString(R.string.episodes_count, episodes.size))
        }
    }

    private fun showEpisodes(focusIndex: Int?) {
        val rows = listOfNotNull(nestedUpRow()).toMutableList()
        // A Pasta acima, quando há, vem antes dos episódios.
        val offset = rows.size
        episodes.forEachIndexed { index, episode ->
            rows += PodcastRows.episodeRow(this, show, episode, withShow = false) { showEpisodes(focusIndex = offset + index) }
        }
        val empty = getString(R.string.episodes_empty)
        if (episodes.isEmpty() && rows.isNotEmpty()) rows += Row(id = "status", title = empty)
        showRows(rows, empty, focusIndex)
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

        /** [parent] é a lista de onde o podcast foi aberto como pasta; sem ela (um feed colado), é uma tela só. */
        fun create(show: PodcastShow, parent: ParentList? = null) = EpisodesFragment().apply {
            arguments = bundleOf(
                ARG_TITLE to show.title,
                ARG_FEED to show.feedUrl,
                ARG_AUTHOR to show.author,
                ARG_IMAGE to show.imageUrl,
            ).also { bundle -> parent?.putInto(bundle) }
        }
    }
}
