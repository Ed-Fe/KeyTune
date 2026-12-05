package io.github.edfe.keytune.ui

import android.util.Log
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.LinkText
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.VideoDetails
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * O que o KeyTune para Windows mostra de um vídeo ou música do YouTube: Ver detalhes (com
 * Ir para o canal), Ver capítulos (tocando de onde se escolher) e Ver transcrição. Vale
 * para qualquer item do YouTube, em qualquer lista, e para o que está tocando. Nada disso
 * precisa de conta.
 */
object YouTubeVideoActions {

    /** As ações do menu de um vídeo do YouTube; [name] é o nome dele na lista. */
    fun rowActions(window: MainActivity, videoId: String, name: String): List<RowAction> = listOf(
        RowAction(window.getString(R.string.yt_details_show)) { showDetails(window, videoId) },
        RowAction(window.getString(R.string.yt_chapters_show)) { window.push(VideoChaptersFragment.create(videoId, name)) },
        RowAction(window.getString(R.string.yt_transcript_show)) { showTranscript(window, videoId, name) },
    )

    /**
     * As opções do "Mais opções" do player para o que está tocando: os detalhes e a
     * transcrição (os capítulos já têm a sua). Vazio quando não é do YouTube.
     */
    fun playerOptions(window: MainActivity, item: MediaItem?): List<Pair<String, () -> Unit>> {
        if (item == null) return emptyList()
        val videoId = KeyTubeAccountActions.videoIdOf(item) ?: return emptyList()
        val name = MediaItems.label(item.mediaMetadata).ifEmpty { window.getString(R.string.untitled) }
        return listOf(
            window.getString(R.string.yt_details_show) to { showDetails(window, videoId) },
            window.getString(R.string.yt_transcript_show) to { showTranscript(window, videoId, name) },
        )
    }

    // --- Detalhes --------------------------------------------------------------

    fun showDetails(window: MainActivity, videoId: String) {
        window.announce(window.getString(R.string.yt_details_loading))
        val web = (window.applicationContext as KeyTuneApp).youTubeWeb
        run(window, R.string.yt_details_failed, work = { web.videoDetails(videoId) }) { details ->
            val goToChannel = details.channelId.takeIf { it.isNotEmpty() }?.let {
                ReadingDialog.Extra(window.getString(R.string.yt_go_to_channel)) { openChannel(window, details) }
            }
            ReadingDialog.show(window, window.getString(R.string.yt_details_title, details.title), detailsLines(window, details), goToChannel)
        }
    }

    /** Abre apenas a descrição, sem detalhes extras nem mudança na reprodução. */
    fun showDescription(window: MainActivity, videoId: String, isCurrent: () -> Boolean) {
        window.announce(window.getString(R.string.yt_details_loading))
        val web = (window.applicationContext as KeyTuneApp).youTubeWeb
        run(window, R.string.yt_details_failed, work = { web.videoDetails(videoId) }, isCurrent = isCurrent) { details ->
            val paragraphs = LinkText.paragraphs(details.description).ifEmpty {
                listOf(window.getString(R.string.yt_details_no_description))
            }
            ReadingDialog.show(window, window.getString(R.string.episode_description), paragraphs.map { ReadingDialog.Line(it) })
        }
    }

    private fun openChannel(window: MainActivity, details: VideoDetails) {
        val channel = KeyTubeItem(
            kind = KeyTubeItem.Kind.CHANNEL,
            title = details.channel.ifEmpty { window.getString(R.string.keytube_link_channel) },
            openRef = YouTubeLinks.channelUrl(details.channelId),
        )
        window.push(KeyTubeListFragment.create(channel))
    }

    /**
     * As linhas da caixa de leitura, uma informação por linha, como no Windows; "Descrição" é
     * um cabeçalho, e cada parágrafo da descrição, com os links dela, uma linha.
     */
    private fun detailsLines(window: MainActivity, details: VideoDetails): List<ReadingDialog.Line> {
        val lines = mutableListOf(details.title)
        if (details.channel.isNotEmpty()) {
            val channel = window.getString(R.string.yt_details_channel, details.channel)
            lines += if (details.subscribers.isNotEmpty()) "$channel (${details.subscribers})" else channel
        }
        when {
            details.isLive -> lines += window.getString(R.string.yt_details_live)
            details.durationSeconds > 0 -> lines += window.getString(R.string.yt_details_duration, PositionText.format(details.durationSeconds * 1000))
        }
        if (details.views.isNotEmpty()) lines += details.views
        if (details.likes.isNotEmpty()) lines += window.getString(R.string.yt_details_likes, details.likes)
        if (details.published.isNotEmpty()) lines += window.getString(R.string.yt_details_published, details.published)
        val result = lines.map { ReadingDialog.Line(it) }.toMutableList()
        if (details.description.isNotEmpty()) {
            result += ReadingDialog.Line(window.getString(R.string.yt_details_description), heading = true)
            result += LinkText.paragraphs(details.description).map { ReadingDialog.Line(it) }
        } else {
            result += ReadingDialog.Line(window.getString(R.string.yt_details_no_description))
        }
        return result
    }

    // --- Transcrição -----------------------------------------------------------

    fun showTranscript(window: MainActivity, videoId: String, name: String) {
        window.announce(window.getString(R.string.yt_transcript_loading))
        run(window, R.string.yt_transcript_failed, work = { KeyTubeExtractor.transcript(videoId) }) { transcript ->
            when {
                transcript == null -> window.announce(window.getString(R.string.yt_transcript_no_track))
                transcript.lines.isEmpty() -> window.announce(window.getString(R.string.yt_transcript_empty))
                else -> {
                    val origin = window.getString(if (transcript.autoGenerated) R.string.yt_transcript_automatic else R.string.yt_transcript_author)
                    val header = window.getString(R.string.yt_transcript_header, origin, transcript.languageName)
                    // O cabeçalho (origem e idioma) é um cabeçalho do TalkBack; cada fala, uma linha.
                    val lines = listOf(ReadingDialog.Line(header, heading = true)) +
                        transcript.lines.map { ReadingDialog.Line("${PositionText.format(it.startMs)}  ${it.text}") }
                    ReadingDialog.show(window, window.getString(R.string.yt_transcript_title, name), lines)
                }
            }
        }
    }

    /** Roda [work] fora da linha principal; o erro é falado com [failed] e o motivo. */
    private fun <T> run(
        window: MainActivity,
        failed: Int,
        work: () -> T,
        isCurrent: () -> Boolean = { true },
        onResult: (T) -> Unit,
    ) {
        window.lifecycleScope.launch {
            val result = try {
                withContext(Dispatchers.IO) { work() }
            } catch (exc: Exception) {
                if (exc is CancellationException) throw exc
                Log.w("KeyTuneUi", "YouTube video action failed", exc)
                if (isCurrent()) window.announce(window.getString(failed) + " " + KeyTubeException.message(window, exc))
                return@launch
            }
            if (isCurrent()) onResult(result)
        }
    }
}
