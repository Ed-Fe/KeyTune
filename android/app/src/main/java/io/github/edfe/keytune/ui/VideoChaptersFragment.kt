package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.playback.MediaItems

/**
 * Os capítulos de um vídeo do YouTube que não precisa estar tocando, como o "Ver capítulos"
 * do Windows: o nome e o início de cada um; tocar num capítulo toca o vídeo a partir dele.
 */
class VideoChaptersFragment : ListScreen() {
    private val videoId: String get() = requireArguments().getString(ARG_VIDEO).orEmpty()
    private val videoTitle: String get() = requireArguments().getString(ARG_TITLE).orEmpty()

    override val screenTitle: String get() = getString(R.string.yt_chapters_title, videoTitle)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        showRows(emptyList(), getString(R.string.chapters_loading))
        background(
            work = { KeyTubeExtractor.chapters(videoId) },
            onError = { exc ->
                val message = getString(R.string.chapters_load_failed) + " " + KeyTubeException.message(requireContext(), exc)
                showRows(emptyList(), message)
                announce(message)
            },
        ) { chapters ->
            if (chapters.isEmpty()) {
                showRows(emptyList(), getString(R.string.yt_chapters_none))
                announce(getString(R.string.yt_chapters_none))
                return@background
            }
            val rows = chapters.mapIndexed { index, (title, start) ->
                val startMs = (start * 1000).toLong()
                val name = title?.takeIf { it.isNotBlank() } ?: getString(R.string.chapter_number, index + 1)
                Row(
                    id = "chapter_$index",
                    title = name,
                    detail = PositionText.format(startMs),
                    clickLabel = getString(R.string.yt_chapter_play),
                    onClick = { play(name, startMs) },
                )
            }
            showRows(rows, "", focusIndex = 0)
            announce(getString(R.string.chapters_loaded, rows.size))
        }
    }

    private fun play(chapter: String, startMs: Long) {
        val media = MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = videoTitle, videoId = videoId)) ?: return
        main.hub.play(listOf(media), 0, startMs)
        announce(getString(R.string.keytube_opening, chapter))
    }

    companion object {
        private const val ARG_VIDEO = "video"
        private const val ARG_TITLE = "title"

        fun create(videoId: String, title: String) = VideoChaptersFragment().apply {
            arguments = bundleOf(ARG_VIDEO to videoId, ARG_TITLE to title)
        }
    }
}
