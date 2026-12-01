package io.github.edfe.keytune.ui

import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.M3u
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Um arquivo de áudio, vídeo ou playlist M3U aberto por outro app (o gerenciador de arquivos,
 * um anexo, o "Abrir com"), como o KeyTune do Windows abre o que o Explorer manda: a mídia toca
 * na hora e a playlist toca o que dela estiver na biblioteca ou na internet. Com algo já na
 * fila, uma pergunta só escolhe entre tocar agora, tocar em seguida e adicionar à fila, para
 * a fila não ser trocada sem aviso.
 */
object ExternalFiles {
    /** Se o pedido é um arquivo do aparelho, e não um link do YouTube. */
    fun handles(intent: Intent?): Boolean =
        intent?.action == Intent.ACTION_VIEW && intent.data?.scheme?.lowercase() == "content"

    fun open(window: MainActivity, intent: Intent) {
        val uri = intent.data ?: return
        // A permissão de leitura vem com o pedido; quando o outro app deixa, ela fica guardada.
        if (intent.flags and Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION != 0) {
            runCatching { window.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        val name = displayName(window, uri) ?: uri.lastPathSegment?.substringAfterLast('/').orEmpty()
        val type = intent.type ?: runCatching { window.contentResolver.getType(uri) }.getOrNull()
        if (MediaTypes.isPlaylistName(name, type)) {
            openPlaylist(window, uri, name)
            return
        }
        val title = name.ifEmpty { window.getString(R.string.untitled) }
        deliver(window, title, listOf(MediaItems.local(uri, title))) {
            window.openPlayer()
        }
    }

    /**
     * Toca [items] direto com a fila vazia; com algo nela, pergunta uma vez, com o foco em
     * Tocar agora: tocar agora (e [afterPlay]), tocar em seguida ou adicionar à fila.
     */
    private fun deliver(window: MainActivity, title: String, items: List<MediaItem>, note: String = "", afterPlay: () -> Unit) {
        window.hub.run { player ->
            if (player.mediaItemCount == 0) {
                window.hub.play(items)
                afterPlay()
                return@run
            }
            val choices = listOf(
                window.getString(R.string.play_now),
                window.getString(R.string.play_next),
                window.getString(R.string.add_to_queue),
            )
            Dialogs.choose(window, window.getString(R.string.external_open_title, title), choices, 0) { which ->
                when (which) {
                    0 -> {
                        window.hub.play(items)
                        afterPlay()
                    }
                    1 -> {
                        window.hub.playNext(items)
                        queued(window, if (items.size == 1) window.getString(R.string.added_next) else window.getString(R.string.added_count_next, items.size), note)
                    }
                    else -> {
                        window.hub.enqueue(items)
                        queued(window, if (items.size == 1) window.getString(R.string.added_to_queue) else window.getString(R.string.added_count_to_queue, items.size), note)
                    }
                }
            }
        }
    }

    /** Como as ações de faixa: o som da fila e a confirmação falada, com o [note] dos itens que faltaram. */
    private fun queued(window: MainActivity, message: String, note: String) {
        Cues.play(Cue.QUEUE_ADDED)
        window.announce(message + note, AnnounceKind.CONFIRMATIONS)
    }

    private fun openPlaylist(window: MainActivity, uri: Uri, name: String) {
        val app = window.applicationContext as KeyTuneApp
        window.announce(window.getString(R.string.loading), AnnounceKind.PROGRESS)
        window.lifecycleScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val text = M3u.decode(app.library.readBytes(uri))
                    // Um .m3u8 de HLS (o de uma transmissão ou de um vídeo em partes) é uma mídia só,
                    // não uma lista de faixas: toca inteiro, como o mpv do Windows faz.
                    if (isHls(text)) return@runCatching listOf(MediaItems.asLive(MediaItems.local(uri, name))) to HLS
                    val document = M3u.parse(text)
                    val index = app.library.index()
                    var missing = 0
                    val items = document.entries.mapNotNull { entry ->
                        if (MediaTypes.isRemote(entry.location)) {
                            MediaItems.fromLocation(entry.location, entry.title)
                        } else {
                            val found = index.paths.resolve("", entry.location)
                            if (found == null) missing++
                            found?.let { MediaItems.fromLocation(it.uri.toString(), entry.title ?: MediaTypes.baseName(it.name)) }
                        }
                    }
                    items to missing
                }
            }
            val (items, missing) = result.getOrElse {
                window.announce(window.getString(R.string.playlist_file_error), AnnounceKind.ERRORS)
                return@launch
            }
            if (missing == HLS) {
                deliver(window, name, items) { window.openPlayer() }
                return@launch
            }
            val note = if (missing == 0) "" else " " + window.getString(R.string.playlist_missing, missing)
            if (items.isEmpty()) {
                window.announce(window.getString(R.string.playlist_nothing_to_play) + note)
                return@launch
            }
            deliver(window, name.ifEmpty { window.getString(R.string.untitled) }, items, note) {
                window.announce(window.getString(R.string.playing_count, items.size) + note)
            }
        }
    }

    /** Marca que a resposta é uma mídia HLS, e não uma playlist com faixas faltando. */
    private const val HLS = -1

    private fun isHls(text: String): Boolean =
        HLS_TAGS.any { text.contains(it) }

    private val HLS_TAGS = listOf("#EXT-X-TARGETDURATION", "#EXT-X-STREAM-INF", "#EXT-X-MEDIA-SEQUENCE")

    private fun displayName(window: MainActivity, uri: Uri): String? =
        try {
            window.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        } catch (_: Exception) {
            null
        }
}
