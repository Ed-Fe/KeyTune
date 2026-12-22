package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.download.SavedDownloads
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job

/** Os downloads de mídia do KeyTune; a pasta da Biblioteca continua independente. */
class DownloadsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.saved_downloads)
    private var loadJob: Job? = null
    private var entries: List<SavedDownloads.Entry>? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(screenTitle)
        setActions(listOf(
            failedDownloadsAction(),
            ScreenAction(getString(R.string.download_options_title)) { DownloadOptionsDialog.showDefaults(main) },
            ScreenAction(getString(R.string.refresh)) { load() },
        ))
        load()
        watchRowState { showDownloads() }
    }

    private fun load() {
        loadJob?.cancel()
        entries = null
        val downloads = SavedDownloads(requireContext().applicationContext)
        showRows(emptyList(), getString(R.string.loading))
        loadJob = background(
            work = downloads::entries,
            onError = { showRows(emptyList(), getString(R.string.saved_downloads_error)) },
        ) { downloaded ->
            entries = downloaded
            showDownloads()
        }
    }

    private fun showDownloads() {
        val stored = entries ?: return
        val rows = stored.map { entry ->
            val item = MediaItems.local(entry.uri, entry.name)
            val play = { main.hub.play(listOf(item)) }
            Row(
                id = entry.uri.toString(),
                title = MediaTypes.baseName(entry.name),
                detail = mediaDetail(item.mediaId, playing = item.mediaId == currentMediaId, base = entry.folder),
                clickLabel = getString(R.string.play),
                onClick = play,
                actions = TrackActions.base(this, item, play = play, copyLink = false),
            )
        }
        showRows(rows, getString(R.string.saved_downloads_empty))
    }
}
