package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import io.github.edfe.keytune.core.QueueRestore
import io.github.edfe.keytune.core.SavedQueue
import io.github.edfe.keytune.core.SavedQueueItem
import io.github.edfe.keytune.data.QueueStore
import io.github.edfe.keytune.data.Settings
import java.util.concurrent.Executor
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Guarda a fila do player (as faixas, a atual e onde ela estava) enquanto ela muda e,
 * quando o serviço sobe com o player vazio, põe tudo de volta pausado, como o "Restaurar
 * sessão ao iniciar" do KeyTune para Windows. Nada começa a tocar sozinho: a pessoa dá
 * o play. A gravação sai da linha principal; só o retrato da fila é tirado nela.
 */
internal class QueueRestorer(
    context: Context,
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    /** O que cada item ganha antes de voltar (a legenda ao lado do vídeo, para "Ler legendas"). */
    private val prepare: (MediaItem) -> MediaItem = { it },
    /** Onde [prepare] roda para os itens mais adiante, fora da linha principal; null prepara só os primeiros. */
    private val background: Executor? = null,
) {
    private val store = QueueStore(context.filesDir)
    private val resolver = context.contentResolver
    private val writer: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "KeyTune-Queue").apply { priority = Thread.MIN_PRIORITY }
    }
    private var started = false
    private var released = false

    private val saveSoon = Runnable { save() }

    private val tick = object : Runnable {
        override fun run() {
            save()
            if (player.isPlaying) handler.postDelayed(this, QueueRestore.POSITION_INTERVAL_MS)
        }
    }

    private val listener = object : Player.Listener {
        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            if (reason == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) schedule()
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) = schedule()

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason == Player.DISCONTINUITY_REASON_SEEK) schedule()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            handler.removeCallbacks(tick)
            if (isPlaying) handler.postDelayed(tick, QueueRestore.POSITION_INTERVAL_MS) else schedule()
        }
    }

    /**
     * Com o player vazio e a opção ligada, põe a última fila de volta, pausada, e começa a
     * acompanhar as mudanças. `true` quando havia uma fila para voltar.
     */
    fun start(): Boolean {
        val restored = if (settings.restoreQueue && player.mediaItemCount == 0) restore() else false
        if (!started) {
            started = true
            player.addListener(listener)
        }
        return restored
    }

    /** Grava agora (o serviço vai fechar) e para de acompanhar. */
    fun release() {
        released = true
        handler.removeCallbacks(saveSoon)
        handler.removeCallbacks(tick)
        if (started) player.removeListener(listener)
        if (writer.isShutdown) return
        // Pela mesma fila de gravação, para uma gravação antiga não vir depois desta.
        save()
        writer.shutdown()
        runCatching { writer.awaitTermination(2, TimeUnit.SECONDS) }
    }

    private fun restore(): Boolean {
        val saved = runCatching { store.read() }.getOrNull()?.let(QueueRestore::restorePoint) ?: return false
        // Um arquivo aberto por outro app só vale enquanto aquele app deixa; depois, ele fica de fora.
        val kept = saved.items.indices.filter { canOpen(saved.items[it].location) }
        if (kept.isEmpty()) return false
        val index = kept.indexOf(saved.index)
        val first = index.coerceAtLeast(0)
        // Na linha principal, só a atual e as duas seguintes ganham a legenda, para abrir rápido;
        // as outras (até o limite de uma pasta) são olhadas por fora e entram depois.
        val now = first until first + PREPARED_NOW
        val later = first + PREPARED_NOW until first + SidecarSubtitles.MAX_ITEMS
        val items = kept.mapIndexed { at, original ->
            val item = toMediaItem(saved.items[original])
            if (at in now) prepare(item) else item
        }
        val position = if (index >= 0 && saved.positionMs > 0) saved.positionMs else C.TIME_UNSET
        player.setMediaItems(items, first, position)
        player.playWhenReady = false
        player.prepare()
        prepareLater(items, later)
        return true
    }

    /**
     * Prepara fora da linha principal os itens de [range] e troca na fila os que ganharam algo,
     * enquanto eles ainda estão no mesmo lugar e não começaram a tocar.
     */
    private fun prepareLater(items: List<MediaItem>, range: IntRange) {
        val executor = background ?: return
        val targets = range.filter { it in items.indices }.map { it to items[it] }
        if (targets.isEmpty()) return
        runCatching {
            executor.execute {
                val ready = targets.mapNotNull { (at, item) ->
                    val prepared = runCatching { prepare(item) }.getOrNull()
                    if (prepared == null || prepared == item) null else Triple(at, item, prepared)
                }
                if (ready.isNotEmpty()) handler.post { swapPrepared(ready) }
            }
        }.onFailure { Log.w(TAG, "could not look for subtitles", it) }
    }

    private fun swapPrepared(ready: List<Triple<Int, MediaItem, MediaItem>>) {
        if (released) return
        for ((at, original, prepared) in ready) {
            if (at >= player.mediaItemCount || at == player.currentMediaItemIndex) continue
            if (player.getMediaItemAt(at) != original) continue
            player.replaceMediaItem(at, prepared)
        }
    }

    private fun schedule() {
        handler.removeCallbacks(saveSoon)
        handler.postDelayed(saveSoon, QueueRestore.SAVE_DELAY_MS)
    }

    private fun save() {
        if (writer.isShutdown) return
        val queue = snapshot()
        writer.execute { runCatching { store.write(queue) }.onFailure { Log.w(TAG, "could not save the queue", it) } }
    }

    /** O retrato da fila agora (na linha principal, onde o player vive). */
    private fun snapshot(): SavedQueue? {
        val count = player.mediaItemCount
        if (count == 0) return null
        val items = (0 until count).map { toSaved(player.getMediaItemAt(it)) }
        val ended = player.playbackState == Player.STATE_ENDED
        val position = if (ended || player.isCurrentMediaItemLive) 0L else player.currentPosition
        return QueueRestore.snapshot(items, player.currentMediaItemIndex, position)
    }

    /**
     * Um content:// só volta se o app ainda pode lê-lo: está dentro de uma pasta que a pessoa
     * liberou de vez (a da biblioteca) ou abre agora. Links e arquivos do app sempre voltam.
     */
    private fun canOpen(location: String): Boolean {
        if (!location.startsWith("content://")) return true
        if (resolver.persistedUriPermissions.any { it.isReadPermission && location.startsWith(it.uri.toString()) }) return true
        return runCatching { resolver.openAssetFileDescriptor(Uri.parse(location), "r")?.close() != null }.getOrDefault(false)
    }

    private fun toSaved(item: MediaItem): SavedQueueItem {
        val metadata = item.mediaMetadata
        val mime = MediaItems.savedMimeTypeOf(item)
        return SavedQueueItem(
            location = item.requestMetadata.mediaUri?.toString() ?: item.localConfiguration?.uri?.toString() ?: item.mediaId,
            mediaType = metadata.mediaType ?: MediaMetadata.MEDIA_TYPE_MUSIC,
            mimeType = mime,
            title = metadata.title?.toString(),
            displayTitle = metadata.displayTitle?.toString(),
            artist = metadata.artist?.toString(),
            album = metadata.albumTitle?.toString(),
            station = metadata.station?.toString(),
            artwork = metadata.artworkUri?.toString(),
            playlistId = MediaItems.playlistId(item),
            live = metadata.mediaType == MediaMetadata.MEDIA_TYPE_RADIO_STATION || MediaItems.isLiveStream(item),
            externalWeb = MediaItems.externalWebUrl(item) != null,
            externalWebPage = MediaItems.isExternalWebPage(item),
        )
    }

    private fun toMediaItem(saved: SavedQueueItem): MediaItem {
        val builder = MediaMetadata.Builder().setMediaType(saved.mediaType)
        saved.title?.let { builder.setTitle(it) }
        saved.displayTitle?.let { builder.setDisplayTitle(it) }
        saved.artist?.let { builder.setArtist(it) }
        saved.album?.let { builder.setAlbumTitle(it) }
        saved.station?.let { builder.setStation(it) }
        saved.artwork?.let { builder.setArtworkUri(Uri.parse(it)) }
        return MediaItems.restored(saved.location, saved.mimeType, builder.build(), saved.playlistId, saved.externalWeb, saved.externalWebPage, saved.live)
    }

    private companion object {
        const val TAG = "KeyTuneQueue"
        /** Quantos itens, a partir do atual, ganham a legenda antes de a fila voltar. */
        const val PREPARED_NOW = 3
    }
}
