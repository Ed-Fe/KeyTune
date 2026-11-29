package io.github.edfe.keytune.keytube

import org.schabi.newpipe.extractor.InfoItem
import org.schabi.newpipe.extractor.ListExtractor
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.Page
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.exceptions.AgeRestrictedContentException
import org.schabi.newpipe.extractor.exceptions.ContentNotAvailableException
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException
import org.schabi.newpipe.extractor.localization.ContentCountry
import org.schabi.newpipe.extractor.localization.Localization
import org.schabi.newpipe.extractor.playlist.PlaylistInfo
import org.schabi.newpipe.extractor.playlist.PlaylistInfoItem
import org.schabi.newpipe.extractor.search.SearchInfo
import org.schabi.newpipe.extractor.stream.AudioTrackType
import org.schabi.newpipe.extractor.stream.DeliveryMethod
import org.schabi.newpipe.extractor.stream.StreamInfo
import org.schabi.newpipe.extractor.stream.StreamInfoItem
import org.schabi.newpipe.extractor.stream.StreamType
import java.io.IOException
import java.util.Locale

/**
 * A busca e o áudio do KeyTube, pela NewPipeExtractor, sem conta. Tudo aqui bloqueia a
 * thread (é rede), então roda fora da thread principal.
 */
object KeyTubeExtractor {
    /** O tipo de busca: os mesmos filtros do YouTube Music. */
    enum class SearchKind(val filter: String, val itemKind: KeyTubeItem.Kind) {
        SONGS("music_songs", KeyTubeItem.Kind.SONG),
        VIDEOS("music_videos", KeyTubeItem.Kind.VIDEO),
        ALBUMS("music_albums", KeyTubeItem.Kind.ALBUM),
        PLAYLISTS("music_playlists", KeyTubeItem.Kind.PLAYLIST),
    }

    /**
     * Um áudio pronto para tocar: o link, os cabeçalhos que ele pede e até quando vale. Numa
     * transmissão ao vivo ([isLive]) o link é a lista HLS, que o player lê aos pedaços.
     */
    data class ResolvedAudio(
        val url: String,
        val headers: Map<String, String>,
        val expiresAtMs: Long,
        val isLive: Boolean = false,
    )

    @Volatile
    private var ready = false

    private fun ensureReady() {
        if (ready) return
        synchronized(this) {
            if (ready) return
            val locale = Locale.getDefault()
            val country = locale.country.takeIf { it.length == 2 }
            NewPipe.init(KeyTubeDownloader(), Localization(locale.language, country), ContentCountry(country ?: "US"))
            ready = true
        }
    }

    fun search(query: String, kind: SearchKind): KeyTubePage = guarded {
        ensureReady()
        val service = ServiceList.YouTube
        val handler = service.searchQHFactory.fromQuery(query, listOf(kind.filter), "")
        val info = SearchInfo.getInfo(service, handler)
        page(info.relatedItems, if (info.hasNextPage()) info.nextPage else null, kind.itemKind) { next ->
            SearchInfo.getMoreItems(service, handler, next)
        }
    }

    /** As faixas de um álbum ou de uma playlist achados na busca. */
    fun playlist(url: String): KeyTubePage = guarded {
        ensureReady()
        val service = ServiceList.YouTube
        val info = PlaylistInfo.getInfo(service, url)
        page(info.relatedItems, if (info.hasNextPage()) info.nextPage else null, KeyTubeItem.Kind.SONG) { next ->
            PlaylistInfo.getMoreItems(service, url, next)
        }
    }

    /**
     * O melhor áudio de um vídeo: só o áudio, a faixa original, com a maior taxa. Se o YouTube
     * pedir para confirmar que não é um robô e houver conta ([session]), o pedido é refeito
     * uma vez com ela; sem conta, nada leva cookie.
     */
    fun resolveAudio(videoId: String, session: String? = null): ResolvedAudio = try {
        resolveWith(videoId, null)
    } catch (exc: KeyTubeException) {
        if (session == null || exc.reason != KeyTubeException.Reason.BOT_CHECK) throw exc
        resolveWith(videoId, session)
    }

    private fun resolveWith(videoId: String, session: String?): ResolvedAudio = guarded {
        ensureReady()
        KeyTubeDownloader.session.set(session)
        val info = try {
            StreamInfo.getInfo(ServiceList.YouTube, YouTubeLinks.extractorUrl(videoId))
        } finally {
            KeyTubeDownloader.session.remove()
        }
        if (info.streamType == StreamType.LIVE_STREAM || info.streamType == StreamType.AUDIO_LIVE_STREAM) {
            // Ao vivo não há arquivo de áudio: o YouTube entrega uma lista HLS.
            val hls = info.hlsUrl?.takeIf { it.isNotEmpty() } ?: throw KeyTubeException(KeyTubeException.Reason.LIVE)
            return@guarded ResolvedAudio(hls, StreamHeaders.forUrl(hls), StreamHeaders.expiresAtMs(hls, System.currentTimeMillis()), isLive = true)
        }
        val direct = info.audioStreams.filter { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }
        val original = direct.filter { it.audioTrackType == null || it.audioTrackType == AudioTrackType.ORIGINAL }
        val best = original.ifEmpty { direct }.maxByOrNull { it.averageBitrate }
            ?: throw KeyTubeException(KeyTubeException.Reason.NO_AUDIO)
        val url = best.content
        ResolvedAudio(url, StreamHeaders.forUrl(url), StreamHeaders.expiresAtMs(url, System.currentTimeMillis()))
    }

    private fun <T : InfoItem> page(
        items: List<T>,
        next: Page?,
        kind: KeyTubeItem.Kind,
        more: (Page) -> ListExtractor.InfoItemsPage<T>,
    ): KeyTubePage {
        val converted = items.mapNotNull { convert(it, kind) }
        val loader = next?.let { nextPage ->
            {
                guarded {
                    val result = more(nextPage)
                    page(result.items, if (result.hasNextPage()) result.nextPage else null, kind, more)
                }
            }
        }
        return KeyTubePage(converted, loader)
    }

    private fun convert(item: InfoItem, kind: KeyTubeItem.Kind): KeyTubeItem? = when (item) {
        is StreamInfoItem -> {
            val live = item.streamType == StreamType.LIVE_STREAM || item.streamType == StreamType.AUDIO_LIVE_STREAM
            val id = YouTubeLinks.videoId(item.url)
            if (id == null) {
                null
            } else {
                val artist = item.uploaderName.orEmpty()
                KeyTubeItem(
                    kind = if (kind == KeyTubeItem.Kind.VIDEO) KeyTubeItem.Kind.VIDEO else KeyTubeItem.Kind.SONG,
                    title = item.name.orEmpty(),
                    subtitle = artist,
                    artist = artist,
                    videoId = id,
                    durationSeconds = if (live) -1 else item.duration,
                    isLive = live,
                )
            }
        }
        is PlaylistInfoItem -> KeyTubeItem(
            kind = if (kind == KeyTubeItem.Kind.ALBUM) KeyTubeItem.Kind.ALBUM else KeyTubeItem.Kind.PLAYLIST,
            title = item.name.orEmpty(),
            subtitle = item.uploaderName.orEmpty(),
            artist = item.uploaderName.orEmpty(),
            openRef = item.url,
        )
        else -> null
    }

    /** Troca os erros da biblioteca pelo motivo que a tela explica. */
    private inline fun <T> guarded(work: () -> T): T = try {
        work()
    } catch (exc: KeyTubeException) {
        throw exc
    } catch (exc: ReCaptchaException) {
        throw KeyTubeException(KeyTubeException.Reason.BOT_CHECK, exc)
    } catch (exc: AgeRestrictedContentException) {
        throw KeyTubeException(KeyTubeException.Reason.UNAVAILABLE, exc)
    } catch (exc: Exception) {
        // A verificação "confirme que você não é um robô" chega com classes diferentes
        // conforme a versão da biblioteca (SignInConfirmNotBotException, por exemplo),
        // então é reconhecida pelo nome e pela mensagem antes do resto.
        val reason = when {
            isBotCheck(exc) -> KeyTubeException.Reason.BOT_CHECK
            exc is ContentNotAvailableException -> KeyTubeException.Reason.UNAVAILABLE
            exc is IOException -> KeyTubeException.Reason.NETWORK
            else -> KeyTubeException.Reason.FAILED
        }
        throw KeyTubeException(reason, exc)
    }

    private fun isBotCheck(exc: Throwable): Boolean =
        exc.javaClass.simpleName.contains("Bot", ignoreCase = true) ||
            exc.message.orEmpty().contains("not a bot", ignoreCase = true)
}
