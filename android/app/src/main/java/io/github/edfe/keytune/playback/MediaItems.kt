package io.github.edfe.keytune.playback

import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import io.github.edfe.keytune.core.MediaKind
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.core.WebMediaLink
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.radio.RadioStation

/**
 * Como cada coisa vira um item do player. O endereço vai também em `requestMetadata`,
 * porque é o que chega ao serviço quando a tela manda os itens pela sessão.
 */
object MediaItems {
    private const val EXTRA_MIME = "keytune_mime"
    private const val EXTRA_TRANSIENT_HLS = "keytune_transient_hls"
    private const val EXTRA_HLS_VOD = "keytune_hls_vod"
    private const val EXTRA_WEB = "keytune_external_web"
    private const val WEB_DIRECT = "direct"
    private const val WEB_PAGE = "page"
    private const val EXTRA_PLAYLIST = "keytune_playlist"

    fun local(uri: Uri, fileName: String): MediaItem =
        build(uri.toString(), null, metadata(displayTitle = MediaTypes.baseName(fileName), type = MediaMetadata.MEDIA_TYPE_MUSIC))

    /**
     * Uma música ou um vídeo do KeyTube. O item guarda o link `watch?v=`; o endereço do
     * áudio vem na hora de tocar, porque vence em algumas horas.
     */
    fun keyTube(item: KeyTubeItem): MediaItem? {
        val videoId = item.videoId ?: return null
        return build(
            YouTubeLinks.watchUrl(videoId),
            if (item.isLive) MimeTypes.APPLICATION_M3U8 else null,
            metadata(
                title = item.title,
                displayTitle = item.title,
                artist = item.artist.ifEmpty { null },
                type = if (item.kind == KeyTubeItem.Kind.VIDEO) MediaMetadata.MEDIA_TYPE_VIDEO else MediaMetadata.MEDIA_TYPE_MUSIC,
            ),
        )
    }

    /** An explicitly opened page or stream. Its public address is the persistent identity. */
    fun externalWeb(location: String, title: String, mimeType: String?, needsResolver: Boolean, video: Boolean): MediaItem =
        markWeb(
            build(location, mimeType, metadata(title = title, displayTitle = title,
                type = if (video) MediaMetadata.MEDIA_TYPE_VIDEO else MediaMetadata.MEDIA_TYPE_MUSIC)),
            if (needsResolver) WEB_PAGE else WEB_DIRECT,
        )

    fun externalWebUrl(item: MediaItem): String? =
        item.requestMetadata.mediaUri?.toString()?.takeIf { item.requestMetadata.extras?.getString(EXTRA_WEB) != null }

    fun isExternalWebPage(item: MediaItem): Boolean = item.requestMetadata.extras?.getString(EXTRA_WEB) == WEB_PAGE

    private fun markWeb(item: MediaItem, kind: String): MediaItem {
        val extras = Bundle(item.requestMetadata.extras ?: Bundle()).apply { putString(EXTRA_WEB, kind) }
        val builder = item.buildUpon().setRequestMetadata(item.requestMetadata.buildUpon().setExtras(extras).build())
        if (kind == WEB_PAGE) builder.setUri(WebMediaStreams.playbackUri(item.mediaId))
        return builder.build()
    }

    /** Uma linha de playlist: um arquivo da biblioteca (`content://`) ou um link. */
    fun fromLocation(location: String, title: String?): MediaItem {
        YouTubeLinks.videoId(location)?.let { videoId ->
            // Um vídeo do YouTube numa playlist (do Android ou do Windows) toca pelo KeyTube.
            val name = title?.takeIf { it.isNotBlank() } ?: location
            return build(YouTubeLinks.watchUrl(videoId), null, metadata(title = title, displayTitle = name, type = MediaMetadata.MEDIA_TYPE_MUSIC))
        }
        return build(location, null, metadata(displayTitle = title ?: fallbackName(location), type = MediaMetadata.MEDIA_TYPE_MUSIC))
    }

    /** O nome de um endereço sem título: o do arquivo, sem a extensão. */
    private fun fallbackName(location: String): String {
        val lastSegment = Uri.decode(location.substringBefore('?').trimEnd('/')).substringAfterLast('/').substringAfterLast(':')
        return MediaTypes.baseName(lastSegment).ifEmpty { location }
    }

    /**
     * Uma mídia de volta do histórico (ou de uma lista da biblioteca inteligente) com o tipo
     * guardado: uma rádio volta como rádio e um episódio como episódio, não como música; um
     * vídeo do YouTube volta como vídeo. Sem tipo, é uma linha de playlist ([fromLocation]).
     */
    fun fromHistory(location: String, title: String?, artist: String?, kind: MediaKind?): MediaItem {
        val name = title?.takeIf { it.isNotBlank() }
        val by = artist?.takeIf { it.isNotBlank() }
        return when (kind) {
            MediaKind.RADIO -> (name ?: fallbackName(location)).let { station ->
                build(location, null, metadata(title = station, displayTitle = station, station = station, type = MediaMetadata.MEDIA_TYPE_RADIO_STATION))
            }
            MediaKind.PODCAST -> build(
                location,
                null,
                metadata(title = name, displayTitle = name ?: fallbackName(location), artist = by, type = MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE),
            )
            MediaKind.YOUTUBE_VIDEO, MediaKind.YOUTUBE_MUSIC -> YouTubeLinks.videoId(location)?.let { videoId ->
                val type = if (kind == MediaKind.YOUTUBE_VIDEO) MediaMetadata.MEDIA_TYPE_VIDEO else MediaMetadata.MEDIA_TYPE_MUSIC
                build(YouTubeLinks.watchUrl(videoId), null, metadata(title = name, displayTitle = name ?: location, artist = by, type = type))
            } ?: fromLocation(location, name)
            // A link plays again the way "Open link" plays it: a page through the resolver
            // (yt-dlp), not as if the page address were the audio itself.
            MediaKind.LINK -> WebMediaLink.reopen(location)?.let { link ->
                externalWeb(link.url, name ?: fallbackWebName(link.url), if (link.hls) MimeTypes.APPLICATION_M3U8 else null, link.page, link.video)
            } ?: fromLocation(location, name)
            MediaKind.LOCAL, null -> fromLocation(location, name)
        }
    }

    /** The name of a page with no title: its site, as "Open link" announces it. */
    private fun fallbackWebName(url: String): String = WebMediaLink.parse(url)?.host ?: fallbackName(url)

    /** O tipo que o histórico guarda para [item]. */
    fun kindOf(item: MediaItem): MediaKind {
        val type = item.mediaMetadata.mediaType
        return when {
            type == MediaMetadata.MEDIA_TYPE_RADIO_STATION -> MediaKind.RADIO
            type == MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE -> MediaKind.PODCAST
            externalWebUrl(item) != null -> MediaKind.LINK
            YouTubeLinks.videoId(item.mediaId) != null ->
                if (type == MediaMetadata.MEDIA_TYPE_VIDEO) MediaKind.YOUTUBE_VIDEO else MediaKind.YOUTUBE_MUSIC
            else -> MediaKind.infer(item.mediaId)
        }
    }

    fun radio(station: RadioStation): MediaItem =
        build(
            station.streamUrl,
            null,
            metadata(title = station.name, displayTitle = station.name, station = station.name, type = MediaMetadata.MEDIA_TYPE_RADIO_STATION),
        )

    fun episode(show: PodcastShow, episode: PodcastEpisode): MediaItem =
        build(
            episode.mediaUrl,
            episode.mimeType.ifEmpty { null },
            metadata(
                title = episode.title,
                displayTitle = episode.title,
                artist = show.title,
                artwork = show.imageUrl,
                type = MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE,
            ),
        )

    /** Recupera o endereço de um item que chegou pela sessão sem a configuração local. */
    fun resolve(item: MediaItem): MediaItem {
        if (item.localConfiguration != null) return item
        val uri = item.requestMetadata.mediaUri ?: return item
        val builder = item.buildUpon().setUri(if (isExternalWebPage(item)) WebMediaStreams.playbackUri(uri.toString()) else uri)
        item.requestMetadata.extras?.getString(EXTRA_MIME)?.let { builder.setMimeType(it) }
        return builder.build()
    }

    /**
     * O mesmo item, tocado como transmissão ao vivo (lista HLS). Serve para um link de
     * playlist que só ao abrir se revela ao vivo.
     */
    fun asLive(item: MediaItem): MediaItem = asHls(item, live = true)

    fun asHls(item: MediaItem, live: Boolean, transient: Boolean = false): MediaItem {
        val extras = Bundle(item.requestMetadata.extras ?: Bundle()).apply {
            putString(EXTRA_MIME, MimeTypes.APPLICATION_M3U8)
            putBoolean(EXTRA_HLS_VOD, !live)
            putBoolean(EXTRA_TRANSIENT_HLS, transient)
        }
        return item.buildUpon()
            .setMimeType(MimeTypes.APPLICATION_M3U8)
            .setRequestMetadata(item.requestMetadata.buildUpon().setExtras(extras).build())
            .build()
    }

    /**
     * A MIME-only replacement can reuse the existing ProgressiveMediaSource in Media3.
     * Change the internal URI's fragment so resolution creates a new source/loader. The
     * public identity in RequestMetadata stays intact and the fragment never goes to the CDN.
     */
    fun withResolvedStreamFormat(item: MediaItem, hls: Boolean, live: Boolean, transient: Boolean): MediaItem {
        val switched = if (hls) asHls(item, live, transient) else withProgressiveStream(item)
        val uri = switched.localConfiguration?.uri ?: return switched
        return switched.buildUpon().setUri(uri.buildUpon()
            .fragment(if (hls) "keytune-hls" else "keytune-progressive").build()).build()
    }

    private fun withProgressiveStream(item: MediaItem): MediaItem {
        val extras = Bundle(item.requestMetadata.extras ?: Bundle()).apply {
            remove(EXTRA_MIME)
            remove(EXTRA_HLS_VOD)
            remove(EXTRA_TRANSIENT_HLS)
        }
        return item.buildUpon()
            .setMimeType(null)
            .setRequestMetadata(item.requestMetadata.buildUpon().setExtras(extras).build())
            .build()
    }

    /**
     * O mesmo item, marcado como vindo da playlist [playlistId]: o AutoDJ e o crossfade
     * próprios dela valem enquanto ele toca, como na aba da playlist no Windows.
     */
    fun inPlaylist(item: MediaItem, playlistId: String): MediaItem {
        val extras = Bundle(item.requestMetadata.extras ?: Bundle()).apply { putString(EXTRA_PLAYLIST, playlistId) }
        return item.buildUpon().setRequestMetadata(item.requestMetadata.buildUpon().setExtras(extras).build()).build()
    }

    /** A playlist de onde o item veio, se veio de uma. */
    fun playlistId(item: MediaItem): String? = item.requestMetadata.extras?.getString(EXTRA_PLAYLIST)

    /** O tipo de arquivo que o item pede (por exemplo, a lista HLS de uma live), se pede um. */
    fun mimeTypeOf(item: MediaItem): String? =
        item.localConfiguration?.mimeType ?: item.requestMetadata.extras?.getString(EXTRA_MIME)

    /** A newly resolved YouTube format can change on the next run of the app. */
    fun savedMimeTypeOf(item: MediaItem): String? =
        if (item.requestMetadata.extras?.getBoolean(EXTRA_TRANSIENT_HLS) == true) null else mimeTypeOf(item)

    /** Um item de volta do que a fila guardou ([QueueRestorer]), com o mesmo endereço e os mesmos nomes. */
    fun restored(
        location: String, mimeType: String?, metadata: MediaMetadata, playlistId: String?,
        externalWeb: Boolean = false, externalWebPage: Boolean = false, live: Boolean = true,
    ): MediaItem {
        val raw = build(location, mimeType, metadata)
        val base = if (!live && mimeType == MimeTypes.APPLICATION_M3U8) asHls(raw, live = false) else raw
        val item = if (externalWeb) markWeb(base, if (externalWebPage) WEB_PAGE else WEB_DIRECT) else base
        return if (playlistId.isNullOrEmpty()) item else inPlaylist(item, playlistId)
    }

    fun isLiveRadio(metadata: MediaMetadata): Boolean = metadata.mediaType == MediaMetadata.MEDIA_TYPE_RADIO_STATION

    /** Se o item toca como transmissão ao vivo (uma live do YouTube, que tem chat). */
    fun isLiveStream(item: MediaItem): Boolean =
        externalWebUrl(item) == null && mimeTypeOf(item) == MimeTypes.APPLICATION_M3U8 &&
            item.requestMetadata.extras?.getBoolean(EXTRA_HLS_VOD) != true

    private fun build(location: String, mimeType: String?, metadata: MediaMetadata): MediaItem {
        val uri = Uri.parse(location)
        val extras = Bundle().apply { mimeType?.let { putString(EXTRA_MIME, it) } }
        val builder = MediaItem.Builder()
            .setMediaId(location)
            .setUri(uri)
            .setMediaMetadata(metadata)
            .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).setExtras(extras).build())
        mimeType?.let { builder.setMimeType(it) }
        return builder.build()
    }

    private fun metadata(
        title: String? = null,
        displayTitle: String? = null,
        artist: String? = null,
        station: String? = null,
        artwork: String? = null,
        type: Int,
    ): MediaMetadata {
        val builder = MediaMetadata.Builder().setMediaType(type)
        title?.let { builder.setTitle(it) }
        displayTitle?.let { builder.setDisplayTitle(it) }
        artist?.let { builder.setArtist(it) }
        station?.let { builder.setStation(it) }
        artwork?.takeIf { MediaTypes.isWebUrl(it) }?.let { builder.setArtworkUri(Uri.parse(it)) }
        return builder.build()
    }

    /** O nome que as telas mostram: o título das tags, ou o nome do arquivo quando não há tags. */
    fun label(metadata: MediaMetadata): String =
        (metadata.title ?: metadata.displayTitle ?: metadata.station)?.toString().orEmpty()
}
