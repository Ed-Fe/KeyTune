package io.github.edfe.keytune.ui

import android.net.Uri
import androidx.fragment.app.Fragment
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems

/**
 * As ações de uma faixa, iguais em todas as listas (fila, playlist, biblioteca, busca,
 * KeyTube, rádios e podcasts): Tocar, Tocar em seguida, Adicionar à fila, Adicionar a uma
 * playlist e Informações. Cada tela só junta as dela depois destas.
 */
object TrackActions {
    /** A linha de playlist M3U de um item do player: o endereço e o nome. */
    fun entryOf(item: MediaItem): M3uEntry? {
        val location = item.requestMetadata.mediaUri?.toString() ?: item.mediaId
        if (location.isEmpty()) return null
        return M3uEntry(location, MediaItems.label(item.mediaMetadata).ifEmpty { null })
    }

    /**
     * As ações de sempre. [play] é o Tocar da linha (o toque duplo); ele vem primeiro no
     * menu do toque longo. [inQueue] tira o Tocar em seguida e o Adicionar à fila, que não
     * fazem sentido para o que já está na fila.
     */
    fun base(
        screen: Fragment,
        item: MediaItem,
        play: (() -> Unit)? = null,
        inQueue: Boolean = false,
        duration: Long? = null,
        extraInfo: List<String> = emptyList(),
    ): List<RowAction> = buildList {
        val context = screen.requireContext()
        val main = screen.activity as? MainActivity
        play?.let { add(RowAction(context.getString(R.string.play), it)) }
        if (!inQueue && main != null) {
            add(RowAction(context.getString(R.string.play_next)) {
                main.hub.playNext(listOf(item))
                Cues.play(Cue.QUEUE_ADDED)
                main.announce(context.getString(R.string.added_next), AnnounceKind.CONFIRMATIONS)
            })
            add(RowAction(context.getString(R.string.add_to_queue)) {
                main.hub.enqueue(listOf(item))
                Cues.play(Cue.QUEUE_ADDED)
                main.announce(context.getString(R.string.added_to_queue), AnnounceKind.CONFIRMATIONS)
            })
        }
        entryOf(item)?.let { entry ->
            add(RowAction(context.getString(R.string.add_to_playlist)) { PlaylistPicker.add(screen, listOf(entry)) })
        }
        if (main != null) {
            TagEditorFragment.targetOf(item)?.let { target ->
                add(RowAction(context.getString(R.string.tags_edit)) { TagEditorFragment.open(main, listOf(target)) })
            }
        }
        main?.let { window -> addAll(LibraryMarkActions.rowActions(context, item, window::announce)) }
        main?.let { window -> addAll(KeyTubeAccountActions.rowActions(window, item)) }
        if (main != null) {
            io.github.edfe.keytune.download.MediaDownloads.requestOf(item)?.let { request ->
                add(RowAction(context.getString(R.string.media_download)) { (context.applicationContext as io.github.edfe.keytune.KeyTuneApp).downloads.enqueue(request) })
            }
        }
        add(RowAction(context.getString(R.string.track_info)) { showInfo(screen, item, duration, extraInfo) })
    }

    /** Título, artista, álbum, duração, tipo e endereço, numa janela que o TalkBack lê inteira. */
    fun showInfo(screen: Fragment, item: MediaItem, duration: Long? = null, extraInfo: List<String> = emptyList()) {
        val context = screen.requireContext()
        val metadata = item.mediaMetadata
        val title = MediaItems.label(metadata).ifEmpty { context.getString(R.string.untitled) }
        val lines = buildList {
            add(context.getString(R.string.info_title, title))
            metadata.artist?.takeIf { it.isNotBlank() }?.let { add(context.getString(R.string.info_artist, it)) }
            metadata.albumTitle?.takeIf { it.isNotBlank() }?.let { add(context.getString(R.string.info_album, it)) }
            metadata.station?.takeIf { it.isNotBlank() && it != title }?.let { add(context.getString(R.string.info_station, it)) }
            duration?.takeIf { it > 0 }?.let { add(context.getString(R.string.info_duration, PositionText.format(it))) }
            add(context.getString(R.string.info_kind, kindText(screen, metadata)))
            addAll(extraInfo)
            addAll(LibraryMarkActions.infoLines(context, item))
            val location = item.requestMetadata.mediaUri?.toString() ?: item.mediaId
            if (location.isNotEmpty()) add(context.getString(R.string.info_location, readableLocation(location)))
        }
        Dialogs.showText(context, context.getString(R.string.track_info), lines.joinToString("\n"))
    }

    private fun kindText(screen: Fragment, metadata: MediaMetadata): String = screen.getString(
        when (metadata.mediaType) {
            MediaMetadata.MEDIA_TYPE_RADIO_STATION -> R.string.info_kind_radio
            MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE -> R.string.info_kind_episode
            MediaMetadata.MEDIA_TYPE_VIDEO -> R.string.keytube_kind_video
            else -> R.string.keytube_kind_song
        },
    )

    /** Um arquivo da biblioteca aparece pelo nome; um link, como é. */
    private fun readableLocation(location: String): String {
        if (!location.startsWith("content://")) return location
        return Uri.decode(location).substringAfterLast('/').substringAfterLast(':').ifEmpty { location }
    }
}
