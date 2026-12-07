package io.github.edfe.keytune.ui

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.getSystemService
import androidx.fragment.app.Fragment
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems

/**
 * As ações de uma faixa, iguais em todas as listas (fila, playlist, biblioteca, busca,
 * KeyTube, rádios e podcasts): Tocar, Tocar em seguida, Adicionar à fila, Adicionar a uma
 * playlist, Copiar link e Compartilhar (o que tem endereço na internet) e Informações. Cada
 * tela só junta as dela depois destas.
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
     * fazem sentido para o que já está na fila. [copyLink] falso tira o Copiar link de uma
     * tela que já copia o endereço com o nome dela (as rádios: Copiar o endereço do stream).
     */
    fun base(
        screen: Fragment,
        item: MediaItem,
        play: (() -> Unit)? = null,
        inQueue: Boolean = false,
        duration: Long? = null,
        extraInfo: List<String> = emptyList(),
        copyLink: Boolean = true,
        downloadPosition: DownloadFilename.PlaylistPosition? = null,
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
                add(RowAction(context.getString(R.string.media_download)) { DownloadActions.request(main, request.copy(playlistPosition = downloadPosition)) })
            }
        }
        if (main != null && ConversionInput.addressOf(item) != null) {
            add(RowAction(context.getString(R.string.conversion_title)) { ConversionFragment.open(main, item) })
        }
        if (main != null) addAll(linkActions(main, item, copy = copyLink))
        add(RowAction(context.getString(R.string.track_info)) { showInfo(screen, item, duration, extraInfo) })
    }

    // --- Link ----------------------------------------------------------------------

    /**
     * O endereço do item na internet: o link `music.youtube.com/watch?v=` de um vídeo do
     * YouTube (o mesmo das playlists M3U), o do episódio de podcast, o do stream da rádio ou
     * outro link. Um arquivo do aparelho (`content://`) não tem link.
     */
    fun webLinkOf(item: MediaItem): String? {
        KeyTubeAccountActions.videoIdOf(item)?.let { return YouTubeLinks.watchUrl(it) }
        val location = (item.requestMetadata.mediaUri?.toString() ?: item.mediaId).trim()
        return location.takeIf { MediaTypes.isWebUrl(it) }
    }

    /** Copiar link ([copy]) e Compartilhar, só para o que tem link. */
    fun linkActions(window: MainActivity, item: MediaItem, copy: Boolean = true): List<RowAction> {
        if (webLinkOf(item) == null) return emptyList()
        return buildList {
            if (copy) add(RowAction(window.getString(R.string.link_copy)) { copyLink(window, item) })
            add(RowAction(window.getString(R.string.link_share)) { shareLink(window, item) })
        }
    }

    /**
     * Copia o link, como o Copiar do Windows: "Link copiado." numa lista e, para o que está
     * tocando ([current], o `Ctrl+Shift+C`), "Link da mídia atual copiado.".
     */
    fun copyLink(window: MainActivity, item: MediaItem, current: Boolean = false) {
        val link = webLinkOf(item)
        if (link == null) {
            window.announce(window.getString(R.string.link_current_none), AnnounceKind.ERRORS)
            return
        }
        val clipboard = window.getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(labelOf(window, item), link))
        window.announce(window.getString(if (current) R.string.link_current_copied else R.string.link_copied), AnnounceKind.CONFIRMATIONS)
    }

    /** Manda o link para outro app pela janela de compartilhar do Android. */
    fun shareLink(window: MainActivity, item: MediaItem) {
        val link = webLinkOf(item)
        if (link == null) {
            window.announce(window.getString(R.string.link_current_none), AnnounceKind.ERRORS)
            return
        }
        val send = Intent(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, labelOf(window, item))
            .putExtra(Intent.EXTRA_TEXT, link)
        try {
            window.startActivity(Intent.createChooser(send, window.getString(R.string.link_share)))
        } catch (exc: ActivityNotFoundException) {
            window.announce(window.getString(R.string.link_share_failed), AnnounceKind.ERRORS)
        }
    }

    private fun labelOf(context: Context, item: MediaItem): String =
        MediaItems.label(item.mediaMetadata).ifEmpty { context.getString(R.string.untitled) }

    /** Título, artista, álbum, duração, tipo e endereço, uma informação por linha na caixa de leitura. */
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
