package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.util.Log
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Chapter
import io.github.edfe.keytune.core.ChapterReader
import io.github.edfe.keytune.core.Chapters
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Os capítulos da mídia que está tocando, como no KeyTune para Windows.
 *
 * Os do arquivo (MP3, M4B e M4A, do aparelho ou de um episódio de podcast) são lidos
 * sozinhos quando a faixa começa. Os de um vídeo do YouTube só quando pedidos, porque a
 * busca na página do vídeo é mais lenta; enquanto isso, o aviso é "Carregando os capítulos".
 * Durante a reprodução, o começo de cada capítulo é anunciado.
 */
internal class ChapterTracker(
    private val context: Context,
    private val player: Player,
    private val handler: Handler,
    private val session: () -> String?,
    private val notice: (String) -> Unit,
    private val changed: () -> Unit,
) {
    private val executor: ExecutorService = Executors.newSingleThreadExecutor()
    private var generation = 0
    private var mediaId: String? = null
    var chapters: List<Chapter> = emptyList()
        private set
    private var loading = false
    private var attempted = false
    private var lastIndex = -1
    private var lastPositionMs = 0L

    private val ticker = object : Runnable {
        override fun run() {
            if (chapters.isEmpty() || !player.isPlaying) return
            val position = player.currentPosition
            val index = Chapters.indexAt(chapters, position)
            // Só o capítulo que começou tocando, não o de um salto (que se anuncia sozinho).
            val natural = position >= lastPositionMs && position - lastPositionMs < NATURAL_GAP_MS
            if (index != lastIndex && index >= 0 && natural && lastIndex >= 0) notice(announcement(index))
            lastIndex = index
            lastPositionMs = position
            handler.postDelayed(this, TICK_MS)
        }
    }

    fun onItemChanged(item: MediaItem?) {
        if (item != null && item.mediaId == mediaId && (chapters.isNotEmpty() || loading)) {
            // A mesma mídia de novo (repetir uma): os capítulos continuam valendo.
            lastIndex = -1
            return
        }
        generation++
        handler.removeCallbacks(ticker)
        mediaId = item?.mediaId
        chapters = emptyList()
        loading = false
        attempted = false
        lastIndex = -1
        if (item != null && readsFromFile(item)) load(item, announce = false)
        changed()
    }

    fun onIsPlayingChanged(isPlaying: Boolean) {
        handler.removeCallbacks(ticker)
        if (isPlaying && chapters.isNotEmpty()) {
            lastPositionMs = player.currentPosition
            lastIndex = Chapters.indexAt(chapters, lastPositionMs)
            handler.postDelayed(ticker, TICK_MS)
        }
    }

    private fun isLive(item: MediaItem): Boolean =
        player.isCurrentMediaItemLive || item.mediaMetadata.mediaType == MediaMetadata.MEDIA_TYPE_RADIO_STATION ||
            YouTubeLinks.videoId(item.mediaId)?.let(KeyTubeStreams::isLive) == true

    private fun uriOf(item: MediaItem): Uri? = item.localConfiguration?.uri ?: item.requestMetadata.mediaUri

    /** Arquivos do aparelho e episódios: o que dá para ler direto, sem a página do YouTube. */
    private fun readsFromFile(item: MediaItem): Boolean {
        if (item.mediaMetadata.mediaType == MediaMetadata.MEDIA_TYPE_RADIO_STATION) return false
        if (YouTubeLinks.videoId(item.mediaId) != null) return false
        return uriOf(item)?.scheme?.lowercase() in setOf("content", "file", "http", "https")
    }

    private fun load(item: MediaItem, announce: Boolean) {
        val wanted = generation
        loading = true
        val videoId = YouTubeLinks.videoId(item.mediaId)
        val uri = uriOf(item)
        executor.execute {
            val found = try {
                when {
                    videoId != null -> Chapters.fromSeconds(KeyTubeExtractor.chapters(videoId, session()))
                    uri != null -> ChapterSources.open(context, uri)?.use(ChapterReader::read).orEmpty()
                    else -> emptyList()
                }
            } catch (exc: Exception) {
                Log.i(TAG, "No chapters for ${item.mediaId}: ${exc.message}")
                null
            }
            handler.post {
                if (released || wanted != generation) return@post
                loading = false
                attempted = true
                chapters = found.orEmpty()
                if (announce) {
                    notice(
                        when {
                            found == null -> context.getString(R.string.chapters_load_failed)
                            chapters.isEmpty() -> context.getString(R.string.chapters_none)
                            else -> context.getString(R.string.chapters_loaded, chapters.size)
                        },
                    )
                }
                onIsPlayingChanged(player.isPlaying)
                changed()
            }
        }
    }

    /**
     * Garante os capítulos antes de andar por eles: devolve null se já estão aqui, ou a frase
     * para dizer (carregando, não tem, ao vivo).
     */
    private fun unavailable(): String? {
        val item = player.currentMediaItem ?: return context.getString(R.string.shortcut_no_media)
        if (isLive(item)) return context.getString(R.string.chapters_live)
        if (chapters.isNotEmpty()) return null
        if (loading) return context.getString(R.string.chapters_loading)
        if (!attempted && YouTubeLinks.videoId(item.mediaId) != null) {
            load(item, announce = true)
            changed()
            return context.getString(R.string.chapters_loading)
        }
        return context.getString(R.string.chapters_none)
    }

    fun next(): String {
        unavailable()?.let { return it }
        val index = Chapters.nextIndex(chapters, player.currentPosition) ?: return context.getString(R.string.chapters_last)
        return goTo(index)
    }

    fun previous(): String {
        unavailable()?.let { return it }
        val index = Chapters.previousIndex(chapters, player.currentPosition) ?: return context.getString(R.string.chapters_first)
        return goTo(index)
    }

    /** Pede os capítulos (para abrir a lista): a frase, ou vazio quando já estão prontos. */
    fun request(): String = unavailable().orEmpty()

    fun goTo(index: Int): String {
        val chapter = chapters.getOrNull(index) ?: return ""
        player.seekTo(chapter.startMs)
        lastIndex = index
        lastPositionMs = chapter.startMs
        return announcement(index)
    }

    private fun announcement(index: Int): String =
        context.getString(R.string.chapter_announcement, title(index), index + 1, chapters.size)

    private fun title(index: Int): String =
        chapters[index].title.ifEmpty { context.getString(R.string.chapter_number, index + 1) }

    fun putState(extras: Bundle) {
        if (chapters.isEmpty() && !loading) return
        extras.putString(PlaybackCommands.EXTRA_CHAPTERS_MEDIA, mediaId)
        extras.putStringArray(PlaybackCommands.EXTRA_CHAPTER_TITLES, Array(chapters.size, ::title))
        extras.putLongArray(PlaybackCommands.EXTRA_CHAPTER_STARTS, LongArray(chapters.size) { chapters[it].startMs })
        extras.putBoolean(PlaybackCommands.EXTRA_CHAPTERS_LOADING, loading)
    }

    /** Depois do fim do serviço, o que uma busca ainda em andamento devolve é ignorado. */
    @Volatile
    private var released = false

    fun release() {
        released = true
        handler.removeCallbacks(ticker)
        executor.shutdownNow()
    }

    private companion object {
        const val TAG = "KeyTuneChapters"
        const val TICK_MS = 1_000L
        /** Entre duas olhadas, a reprodução anda um pouco mais que um segundo (mais, na velocidade 3x). */
        const val NATURAL_GAP_MS = 4_000L
    }
}
