package io.github.edfe.keytune.keytube

import io.github.edfe.keytune.core.AudioLanguage
import org.schabi.newpipe.extractor.InfoItem
import org.schabi.newpipe.extractor.ListExtractor
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.Page
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.channel.ChannelInfo
import org.schabi.newpipe.extractor.channel.ChannelInfoItem
import org.schabi.newpipe.extractor.channel.tabs.ChannelTabInfo
import org.schabi.newpipe.extractor.channel.tabs.ChannelTabs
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
import org.schabi.newpipe.extractor.stream.Stream
import org.schabi.newpipe.extractor.stream.StreamInfo
import org.schabi.newpipe.extractor.stream.StreamInfoItem
import org.schabi.newpipe.extractor.stream.StreamType
import java.io.IOException

/**
 * A busca e o áudio do KeyTube, pela NewPipeExtractor, sem conta. Tudo aqui bloqueia a
 * thread (é rede), então roda fora da thread principal.
 */
object KeyTubeExtractor {
    private const val MAX_SEGMENTS = 200

    /** Onde buscar, como no Windows: no YouTube Music ou no YouTube. */
    enum class Source { MUSIC, YOUTUBE }

    /**
     * O tipo de busca de cada lugar, na ordem do Windows. [liveOnly] pede ao YouTube só as
     * transmissões que estão no ar agora.
     */
    enum class SearchKind(
        val source: Source,
        val filter: String,
        val itemKind: KeyTubeItem.Kind,
        val liveOnly: Boolean = false,
    ) {
        SONGS(Source.MUSIC, "music_songs", KeyTubeItem.Kind.SONG),
        VIDEOS(Source.MUSIC, "music_videos", KeyTubeItem.Kind.VIDEO),
        ALBUMS(Source.MUSIC, "music_albums", KeyTubeItem.Kind.ALBUM),
        ARTISTS(Source.MUSIC, "music_artists", KeyTubeItem.Kind.ARTIST),
        PLAYLISTS(Source.MUSIC, "music_playlists", KeyTubeItem.Kind.PLAYLIST),
        YOUTUBE_VIDEOS(Source.YOUTUBE, "videos", KeyTubeItem.Kind.VIDEO),
        YOUTUBE_LIVE(Source.YOUTUBE, "videos", KeyTubeItem.Kind.VIDEO, liveOnly = true),
        YOUTUBE_CHANNELS(Source.YOUTUBE, "channels", KeyTubeItem.Kind.CHANNEL),
        YOUTUBE_PLAYLISTS(Source.YOUTUBE, "playlists", KeyTubeItem.Kind.PLAYLIST),
        ;

        companion object {
            fun of(source: Source): List<SearchKind> = entries.filter { it.source == source }
        }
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
        val fromFallback: Boolean = false,
        val isHls: Boolean = isLive,
    )

    /** A versão do [ContentLocale] com que o NewPipe foi iniciado; -1 antes da primeira vez. */
    @Volatile
    private var readyVersion = -1

    private fun ensureReady() {
        if (readyVersion == ContentLocale.version) return
        synchronized(this) {
            val version = ContentLocale.version
            if (readyVersion == version) return
            val (language, country) = ContentLocale.languageAndCountry()
            NewPipe.init(KeyTubeDownloader(), Localization(language, country), ContentCountry(country ?: "US"))
            readyVersion = version
        }
    }

    fun search(query: String, kind: SearchKind): KeyTubePage = guarded {
        ensureReady()
        val service = ServiceList.YouTube
        val handler = service.searchQHFactory.fromQuery(query, listOf(kind.filter), "")
        val info = liveSearch(kind) { SearchInfo.getInfo(service, handler) }
        page(info.relatedItems, if (info.hasNextPage()) info.nextPage else null, kind.itemKind) { next ->
            liveSearch(kind) { SearchInfo.getMoreItems(service, handler, next) }
        }
    }

    /** Na busca só de lives, troca o filtro de vídeos pelo de vídeos ao vivo (veja [KeyTubeDownloader.searchParams]). */
    private inline fun <T> liveSearch(kind: SearchKind, work: () -> T): T {
        if (!kind.liveOnly) return work()
        KeyTubeDownloader.searchParams.set(KeyTubeDownloader.LIVE_SEARCH_PARAMS)
        return try {
            work()
        } finally {
            KeyTubeDownloader.searchParams.remove()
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
     * Os vídeos de um canal ou de um artista achados na busca: a aba Vídeos, ou a primeira
     * aba que o canal tiver (os canais de artista às vezes só têm álbuns).
     */
    fun channel(url: String): KeyTubePage = guarded {
        ensureReady()
        val service = ServiceList.YouTube
        val info = ChannelInfo.getInfo(service, url)
        val tab = info.tabs.firstOrNull { ChannelTabs.VIDEOS in it.contentFilters }
            ?: info.tabs.firstOrNull()
            ?: return@guarded KeyTubePage(emptyList())
        val tabInfo = ChannelTabInfo.getInfo(service, tab)
        page(tabInfo.relatedItems, if (tabInfo.hasNextPage()) tabInfo.nextPage else null, KeyTubeItem.Kind.VIDEO) { next ->
            ChannelTabInfo.getMoreItems(service, tab, next)
        }
    }

    /**
     * O melhor áudio de um vídeo: só o áudio, a faixa original, com a maior taxa. Se o YouTube
     * pedir para confirmar que não é um robô e houver conta ([session]), o pedido é refeito
     * uma vez com ela; sem conta, nada leva cookie.
     */
    fun resolveAudio(videoId: String, session: String? = null): ResolvedAudio = try {
        resolveWith(videoId, null, video = false)
    } catch (exc: KeyTubeException) {
        if (session == null || exc.reason != KeyTubeException.Reason.BOT_CHECK) throw exc
        resolveWith(videoId, session, video = false)
    }

    /**
     * O arquivo com imagem e som de um vídeo ("Mostrar o vídeo"): o de maior resolução até
     * [MAX_VIDEO_HEIGHT]. Sem nenhum, vem o melhor áudio, como em [resolveAudio].
     */
    fun resolveVideo(videoId: String, session: String? = null): ResolvedAudio = try {
        resolveWith(videoId, null, video = true)
    } catch (exc: KeyTubeException) {
        if (session == null || exc.reason != KeyTubeException.Reason.BOT_CHECK) throw exc
        resolveWith(videoId, session, video = true)
    }

    internal data class DownloadStream(val url: String, val headers: Map<String, String>, val mime: String?, val extension: String?)
    internal data class DownloadStreams(
        val primary: DownloadStream,
        val companionAudio: DownloadStream? = null,
        val height: Int? = null,
    )

    /** Downloads consider adaptive streams without changing the playback stream choice. */
    internal fun resolveDownload(
        videoId: String,
        session: String?,
        video: Boolean,
        height: Int,
        preferM4a: Boolean,
    ): DownloadStreams = try {
        downloadWith(videoId, null, video, height, preferM4a)
    } catch (exc: KeyTubeException) {
        if (session == null || exc.reason != KeyTubeException.Reason.BOT_CHECK) throw exc
        downloadWith(videoId, session, video, height, preferM4a)
    }

    private fun downloadWith(
        videoId: String,
        session: String?,
        video: Boolean,
        height: Int,
        preferM4a: Boolean,
    ): DownloadStreams = guarded {
        ensureReady()
        KeyTubeDownloader.session.set(session)
        val info = try {
            StreamInfo.getInfo(ServiceList.YouTube, YouTubeLinks.extractorUrl(videoId))
        } finally {
            KeyTubeDownloader.session.remove()
        }
        remember(videoId, info)
        if (info.streamType == StreamType.LIVE_STREAM || info.streamType == StreamType.AUDIO_LIVE_STREAM) {
            throw KeyTubeException(KeyTubeException.Reason.LIVE)
        }

        fun Stream.isDirect() = isUrl && deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP &&
            content.startsWith("https://", ignoreCase = true)
        fun Stream.downloadStream(): DownloadStream {
            val urlMime = io.github.edfe.keytune.core.DownloadNames.youTubeMime(content)
            return DownloadStream(content, StreamHeaders.forUrl(content), format?.mimeType ?: urlMime, format?.suffix)
        }

        val direct = info.audioStreams.filter { it.isDirect() }
        val preferred = AudioLanguage.choose(
            direct, AudioLanguage.preference, { it.audioLocale?.toLanguageTag() },
            { stream -> stream.audioTrackType?.let { it == AudioTrackType.ORIGINAL } },
        )
        val original = direct.filter { it.audioTrackType == null || it.audioTrackType == AudioTrackType.ORIGINAL }
        val tracks = preferred.ifEmpty { original }.ifEmpty { direct }
        val m4a = tracks.filter {
            it.format == org.schabi.newpipe.extractor.MediaFormat.M4A ||
                (it.format == null && it.downloadStream().mime == "audio/mp4")
        }
        fun bestAudio(forMp4: Boolean) =
            (if (forMp4) m4a.ifEmpty { tracks } else tracks).maxByOrNull { it.averageBitrate }

        if (!video) {
            val audio = bestAudio(preferM4a) ?: throw KeyTubeException(KeyTubeException.Reason.NO_AUDIO)
            return@guarded DownloadStreams(audio.downloadStream())
        }
        val videos = (info.videoStreams + info.videoOnlyStreams).filter {
            it.isDirect() && (!it.isVideoOnly || tracks.isNotEmpty())
        }
        val selected = DownloadVideoChoice.select(
            videos.map {
                DownloadVideoChoice.Candidate(
                    it, it.height.takeIf { value -> value > 0 }
                        ?: it.resolution.orEmpty().takeWhile(Char::isDigit).toIntOrNull() ?: 0,
                    it.isVideoOnly, it.format?.suffix, it.fps, it.bitrate,
                )
            },
            height,
        ) ?: throw KeyTubeException(KeyTubeException.Reason.DOWNLOAD_FORMAT)
        val chosen = selected.stream
        DownloadStreams(
            chosen.downloadStream(),
            if (chosen.isVideoOnly) bestAudio(forMp4 = true)?.downloadStream() else null,
            selected.height.takeIf { it > 0 },
        )
    }

    private const val MAX_VIDEO_HEIGHT = 720

    /** Os capítulos já vistos ao pedir o áudio pela NewPipeExtractor, para não pedir a página de novo. */
    private val segments = java.util.concurrent.ConcurrentHashMap<String, List<Pair<String?, Double>>>()

    /**
     * Os capítulos de um vídeo (os que o YouTube monta a partir da descrição), em pares de
     * título e início em segundos. Sem capítulos, a lista vem vazia.
     */
    fun chapters(videoId: String, session: String? = null): List<Pair<String?, Double>> {
        segments[videoId]?.let { return it }
        return guarded {
            ensureReady()
            KeyTubeDownloader.session.set(session)
            val info = try {
                StreamInfo.getInfo(ServiceList.YouTube, YouTubeLinks.extractorUrl(videoId))
            } finally {
                KeyTubeDownloader.session.remove()
            }
            remember(videoId, info)
        }
    }

    /**
     * Uma transcrição: o idioma da legenda que a gerou ([languageTag] e o nome dele), se é a
     * automática e as falas. [lines] vazia quer dizer que a legenda veio vazia.
     */
    data class Transcript(
        val languageTag: String,
        val languageName: String,
        val autoGenerated: Boolean,
        val lines: List<TranscriptLine>,
    )

    /**
     * A transcrição de um vídeo pelas legendas dele, como no Windows: a do autor no idioma
     * do aparelho, senão a automática (no idioma original). `null` quando o vídeo não tem
     * legenda que sirva.
     */
    fun transcript(videoId: String, session: String? = null): Transcript? = guarded {
        ensureReady()
        KeyTubeDownloader.session.set(session)
        val info = try {
            StreamInfo.getInfo(ServiceList.YouTube, YouTubeLinks.extractorUrl(videoId))
        } finally {
            KeyTubeDownloader.session.remove()
        }
        remember(videoId, info)
        val streams = info.subtitles.orEmpty().filter { it.isUrl && it.content.isNotEmpty() }
        val tracks = streams.map { CaptionTrack(it.languageTag, it.isAutoGenerated, it.content) }.distinctBy { it.languageTag to it.autoGenerated }
        val track = VideoDetailsParser.pickTrack(tracks, listOf(ContentLocale.hl().substringBefore('-'))) ?: return@guarded null
        val stream = streams.first { it.content == track.url }
        val response = NewPipe.getDownloader().get(VideoDetailsParser.json3Url(track.url))
        if (response.responseCode() !in 200..299) throw IOException("HTTP ${response.responseCode()}")
        val body = response.responseBody().orEmpty()
        val lines = if (body.isBlank()) emptyList() else VideoDetailsParser.json3(org.json.JSONObject(body))
        Transcript(track.languageTag, stream.displayLanguageName.orEmpty().ifEmpty { track.languageTag }, track.autoGenerated, lines)
    }

    private fun remember(videoId: String, info: StreamInfo): List<Pair<String?, Double>> {
        val found = info.streamSegments.orEmpty().map { it.title to it.startTimeSeconds.toDouble() }
        if (segments.size > MAX_SEGMENTS) segments.clear()
        segments[videoId] = found
        return found
    }

    private fun resolveWith(videoId: String, session: String?, video: Boolean): ResolvedAudio = guarded {
        ensureReady()
        KeyTubeDownloader.session.set(session)
        val info = try {
            StreamInfo.getInfo(ServiceList.YouTube, YouTubeLinks.extractorUrl(videoId))
        } finally {
            KeyTubeDownloader.session.remove()
        }
        remember(videoId, info)
        if (info.streamType == StreamType.LIVE_STREAM || info.streamType == StreamType.AUDIO_LIVE_STREAM) {
            // Ao vivo não há arquivo de áudio: o YouTube entrega uma lista HLS.
            val hls = info.hlsUrl?.takeIf { it.isNotEmpty() } ?: throw KeyTubeException(KeyTubeException.Reason.LIVE)
            return@guarded ResolvedAudio(hls, StreamHeaders.forUrl(hls), StreamHeaders.expiresAtMs(hls, System.currentTimeMillis()), isLive = true)
        }
        if (video) {
            // Os arquivos que já trazem imagem e som juntos; os só de imagem pediriam dois.
            val muxed = info.videoStreams
                .filter { it.isUrl && !it.isVideoOnly && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }
                .map { it to (it.resolution.orEmpty().takeWhile(Char::isDigit).toIntOrNull() ?: 0) }
            val pick = muxed.filter { it.second <= MAX_VIDEO_HEIGHT }.maxByOrNull { it.second }?.first
                ?: muxed.minByOrNull { it.second }?.first
            if (pick != null) {
                val url = pick.content
                return@guarded ResolvedAudio(url, StreamHeaders.forUrl(url), StreamHeaders.expiresAtMs(url, System.currentTimeMillis()))
            }
        }
        val direct = info.audioStreams.filter { it.isUrl && it.deliveryMethod == DeliveryMethod.PROGRESSIVE_HTTP }
        // A faixa que a preferência "Áudio dos vídeos dublados" pede; sem ela, a original.
        val preferred = AudioLanguage.choose(
            direct,
            AudioLanguage.preference,
            { it.audioLocale?.toLanguageTag() },
            { stream -> stream.audioTrackType?.let { it == AudioTrackType.ORIGINAL } },
        )
        val original = direct.filter { it.audioTrackType == null || it.audioTrackType == AudioTrackType.ORIGINAL }
        val best = preferred.ifEmpty { original }.ifEmpty { direct }.maxByOrNull { it.averageBitrate }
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
        is ChannelInfoItem -> KeyTubeItem(
            kind = if (kind == KeyTubeItem.Kind.ARTIST) KeyTubeItem.Kind.ARTIST else KeyTubeItem.Kind.CHANNEL,
            title = item.name.orEmpty(),
            openRef = item.url,
        )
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
