package io.github.edfe.keytune.ui

import android.os.Bundle
import android.text.InputType
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.PodcastShow

/**
 * Os podcasts assinados e a busca no diretório da Apple, como no KeyTune para Windows:
 * a busca no alto, as assinaturas na lista, e o Voltar sai dos resultados da busca.
 */
class PodcastsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.tab_podcasts)

    private var results: List<PodcastShow>? = null
    private var query = ""
    private var request = 0

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(listOf(ScreenAction(getString(R.string.podcast_add_feed)) { addFeed() }))
        enableSearch(getString(R.string.podcast_search_hint)) { text -> search(text) }
        val previous = results
        if (previous != null) showResults(previous, focusIndex = null) else showSubscriptions()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady && results == null) showSubscriptions()
    }

    override fun onBack() = showSubscriptions()

    private fun showSubscriptions(focusIndex: Int? = null) {
        results = null
        request++
        setCanGoBack(false)
        setHeading(getString(R.string.podcast_subscriptions))
        val shows = app.podcastStore.subscriptions()
        showRows(shows.map(::rowFor), getString(R.string.podcast_subscriptions_empty), focusIndex)
    }

    private fun search(text: String) {
        val term = text.trim()
        if (term.isEmpty()) {
            showSubscriptions()
            return
        }
        query = term
        setCanGoBack(true)
        val id = ++request
        setHeading(getString(R.string.search_results_for, term))
        showRows(emptyList(), getString(R.string.loading))
        background(
            work = { app.podcasts.search(term) },
            onError = {
                if (id == request) {
                    showRows(emptyList(), getString(R.string.podcast_error))
                    announce(getString(R.string.podcast_error))
                }
            },
        ) { found ->
            if (id != request) return@background
            results = found
            showResults(found, focusIndex = 0)
            announce(getString(R.string.podcast_count, found.size))
        }
    }

    private fun showResults(found: List<PodcastShow>, focusIndex: Int?) {
        setCanGoBack(true)
        setHeading(getString(R.string.search_results_for, query))
        showRows(found.map(::rowFor), getString(R.string.search_nothing_found), focusIndex)
    }

    private fun rowFor(show: PodcastShow): Row {
        val subscribed = app.podcastStore.isSubscribed(show.feedUrl)
        val detail = buildList {
            if (show.author.isNotEmpty()) add(show.author)
            if (subscribed && results != null) add(getString(R.string.podcast_is_subscribed))
        }.joinToString(". ")
        return Row(
            id = show.feedUrl,
            title = show.title,
            detail = detail,
            clickLabel = getString(R.string.podcast_open_episodes),
            onClick = { main.push(EpisodesFragment.create(show)) },
            actions = listOf(
                if (subscribed) {
                    RowAction(getString(R.string.podcast_unsubscribe)) { toggle(show) }
                } else {
                    RowAction(getString(R.string.podcast_subscribe)) { toggle(show) }
                },
            ),
        )
    }

    private fun toggle(show: PodcastShow) {
        if (app.podcastStore.isSubscribed(show.feedUrl)) {
            app.podcastStore.unsubscribe(show.feedUrl)
            announce(getString(R.string.podcast_unsubscribed, show.title))
        } else {
            app.podcastStore.subscribe(show)
            announce(getString(R.string.podcast_subscribed, show.title))
        }
        val current = results
        if (current == null) {
            showSubscriptions(focusIndex = 0)
        } else {
            showResults(current, current.indexOfFirst { it.feedUrl == show.feedUrl }.takeIf { it >= 0 })
        }
    }

    /** Assina pelo endereço do feed, para podcasts que não estão no diretório. */
    private fun addFeed() {
        Dialogs.askText(
            requireContext(),
            getString(R.string.podcast_add_feed),
            getString(R.string.podcast_feed_label),
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI,
        ) { text ->
            if (!MediaTypes.isWebUrl(text)) {
                announce(getString(R.string.podcast_feed_invalid))
                return@askText
            }
            announce(getString(R.string.loading))
            background(
                work = { app.podcasts.feed(text, refresh = true) },
                onError = { announce(getString(R.string.podcast_feed_error)) },
            ) { feed ->
                app.podcastStore.subscribe(feed.show)
                announce(getString(R.string.podcast_subscribed, feed.show.title))
                if (results == null) showSubscriptions()
                main.push(EpisodesFragment.create(feed.show))
            }
        }
    }
}
