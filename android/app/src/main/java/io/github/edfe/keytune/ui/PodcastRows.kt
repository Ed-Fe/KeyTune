package io.github.edfe.keytune.ui

import androidx.fragment.app.Fragment
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.MediaItems
import java.text.DateFormat
import java.util.Date

/**
 * A linha de um episódio, igual na lista de um podcast e nas pastas dos podcasts
 * (episódios novos, continuar ouvindo, ouvidos recentemente, busca de episódios).
 */
object PodcastRows {
    /** Toca só o episódio escolhido (quem ouve podcast quase nunca quer o seguinte) e o guarda nos ouvidos recentemente. */
    fun play(screen: Fragment, show: PodcastShow, episode: PodcastEpisode) {
        val main = screen.activity as? MainActivity ?: return
        main.hub.play(listOf(MediaItems.episode(show, episode)))
        app(screen).podcastHistory.remember(show, episode)
    }

    /**
     * [withShow] põe o nome do podcast no detalhe e a ação Abrir o podcast, para as listas
     * que juntam episódios de vários. [changed] refaz a lista depois de marcar o episódio.
     */
    fun episodeRow(
        screen: Fragment,
        show: PodcastShow,
        episode: PodcastEpisode,
        withShow: Boolean,
        changed: () -> Unit,
    ): Row {
        val app = app(screen)
        val context = screen.requireContext()
        val main = screen.activity as? MainActivity
        val finished = app.podcastStore.isFinished(episode.mediaUrl)
        val resumeAt = app.resume.get(episode.mediaUrl)
        val detail = buildList {
            if (withShow) add(show.title)
            if (episode.publishedEpochSeconds > 0) {
                add(DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(episode.publishedEpochSeconds * 1000)))
            }
            if (episode.durationMs > 0) add(PositionText.format(episode.durationMs))
            when {
                finished -> add(context.getString(R.string.episode_finished))
                resumeAt != null -> add(context.getString(R.string.episode_stopped_at, PositionText.format(resumeAt)))
            }
        }.joinToString(". ")
        val play = { play(screen, show, episode) }
        val actions = buildList {
            addAll(
                TrackActions.base(
                    screen,
                    MediaItems.episode(show, episode),
                    play = play,
                    duration = episode.durationMs,
                    extraInfo = listOfNotNull(
                        context.getString(R.string.info_podcast, show.title),
                        episode.publishedEpochSeconds.takeIf { it > 0 }?.let {
                            context.getString(R.string.info_published, DateFormat.getDateInstance(DateFormat.LONG).format(Date(it * 1000)))
                        },
                    ),
                ),
            )
            add(
                RowAction(context.getString(R.string.episode_description)) {
                    Dialogs.showText(context, episode.title, episode.description.ifEmpty { context.getString(R.string.podcast_no_description) })
                },
            )
            add(
                RowAction(context.getString(if (finished) R.string.episode_mark_unplayed else R.string.episode_mark_played)) {
                    app.podcastStore.setFinished(episode.mediaUrl, !finished)
                    if (!finished) app.resume.remove(episode.mediaUrl)
                    main?.announce(context.getString(if (finished) R.string.episode_marked_unplayed else R.string.episode_marked_played))
                    changed()
                },
            )
            if (resumeAt != null && !finished) {
                add(
                    RowAction(context.getString(R.string.episode_restart)) {
                        app.resume.remove(episode.mediaUrl)
                        main?.announce(context.getString(R.string.episode_restarted))
                        changed()
                    },
                )
            }
            if (withShow && main != null) {
                add(RowAction(context.getString(R.string.episode_open_podcast)) { main.push(EpisodesFragment.create(show)) })
            }
        }
        return Row(
            id = "episode|${episode.mediaUrl}",
            title = episode.title,
            detail = detail,
            clickLabel = context.getString(R.string.play),
            onClick = play,
            actions = actions,
        )
    }

    private fun app(screen: Fragment): KeyTuneApp = screen.requireContext().applicationContext as KeyTuneApp
}
