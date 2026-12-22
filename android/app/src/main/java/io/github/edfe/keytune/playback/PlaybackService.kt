package io.github.edfe.keytune.playback

import android.app.PendingIntent
import android.content.Intent
import android.media.AudioManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Metadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.Tracks
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.metadata.icy.IcyInfo
import androidx.media3.extractor.metadata.id3.InternalFrame
import androidx.media3.extractor.metadata.id3.TextInformationFrame
import androidx.media3.extractor.metadata.vorbis.VorbisComment
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.PlaybackModes
import io.github.edfe.keytune.core.PlaylistResume
import io.github.edfe.keytune.core.PlaylistResumePoint
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.ResumePolicy
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.net.YtDlpResolver
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.StreamHeaders
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.ui.MainActivity
import java.util.concurrent.Callable
import java.util.concurrent.Executors

/**
 * O serviço de mídia: dono do player, da notificação e da sessão de mídia.
 *
 * O MediaSessionService do Media3 sobe o serviço em primeiro plano (tipo
 * `mediaPlayback`) quando o usuário dá play, que é o que o Android 14+ exige e o
 * que o Android 17 pede para o áudio não ser cortado com a tela desligada. Fones,
 * relógio, carro e a tela de bloqueio controlam o player por aqui.
 *
 * Além do player comum, o serviço cuida da repetição A-B, do pular silêncio, de
 * lembrar onde as mídias longas pararam, do temporizador e do equalizador.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null
    private lateinit var player: ExoPlayer
    /** Os dois players por trás de [player], para o crossfade. */
    private lateinit var players: SwitchingPlayer
    private val app: KeyTuneApp get() = application as KeyTuneApp
    private val handler = Handler(Looper.getMainLooper())

    private lateinit var abLoop: AbLoopController

    private var noticeText = ""
    private var noticeSequence = 0
    private var noticeKind = AnnounceKind.GENERAL
    private val durations = mutableMapOf<String, Long>()
    private lateinit var sleepTimer: SleepTimer
    private lateinit var chapters: ChapterTracker
    private lateinit var history: HistoryTracker
    private lateinit var sponsorBlock: SponsorBlockTracker
    private lateinit var youTubeHistory: YouTubeHistoryReporter
    private lateinit var relatedAutoplay: RelatedAutoplay
    private lateinit var youTubeNotifications: YouTubeNotificationWatcher
    private lateinit var equalizer: PlayerEqualizer
    /** A playlist cujas ordem aleatória e repetição estão no player (null: as gerais). */
    private var modesPlaylist: String? = null
    /**
     * "Tocar apenas esta faixa": o player fica sem repetição e para ao fim da faixa. Como a
     * repetição, é da playlist que toca (o repeat_mode "stop" de cada aba do Windows).
     */
    private val newListModes = NewListModes()

    private var stopAtEnd = false
    /** Se a próxima faixa é carregada antes da hora; não, quando o player vai parar ao fim desta. */
    private var preloadingNext = true
    /** A música que a rádio atual diz que está tocando (o título ICY, já limpo). */
    private lateinit var radioTitle: RadioTitleTracker
    /** As tentativas de reconectar a transmissão ao vivo que caiu, como no Windows. */
    private lateinit var liveReconnect: LiveReconnector
    /** O aviso de sessão restaurada, que espera a tela do KeyTune se ligar ao player. */
    private var pendingRestoreNotice: String? = null
    private val restoreNotice = Runnable {
        pendingRestoreNotice?.let { notice(it, AnnounceKind.CONFIRMATIONS) }
        pendingRestoreNotice = null
    }
    private val refreshSessionMetadata = Runnable { if (::sessionPlayer.isInitialized) sessionPlayer.refreshMetadata() }
    private lateinit var sessionPlayer: SeekStepPlayer
    private lateinit var crossfader: Crossfader
    private lateinit var autoDj: AutoDjEngine
    private lateinit var autoDjSession: AutoDjSessionController
    private lateinit var queueRestorer: QueueRestorer
    private lateinit var shortFade: ShortFade
    private val localAudioTracks = LocalAudioTracks(this)
    private lateinit var subtitleReader: SubtitleReader
    /** Procura as legendas ao lado dos vídeos fora da linha principal. */
    private val subtitleSearch = MoreExecutors.listeningDecorator(Executors.newSingleThreadExecutor())
    private lateinit var announcer: TrackAnnouncer
    private var announcedMediaId: String? = null
    /** O nome da faixa que entrou no crossfade, à espera do fim dele para ser falado. */
    private var pendingAnnouncement: (() -> Unit)? = null
    /** Conta as faixas que começaram: uma fala atrasada de uma faixa que já saiu não entra. */
    private var announceSerial = 0
    private lateinit var dataSources: DataSource.Factory
    /** O vídeo do KeyTube que já ganhou um link novo depois de um erro, para não tentar sem parar. */
    private var retriedVideoId: String? = null
    private var alternateVideoId: String? = null
    private var retryMediaId: String? = null
    private var formatCorrections = 0
    private var webRefreshed = false
    /**
     * Os vídeos do KeyTube que estão na fila. Com "Mostrar o vídeo" ligado, só eles pedem ao
     * YouTube o arquivo com imagem; as músicas continuam só com o áudio, como no Windows.
     */
    @Volatile
    private var queuedVideos: Set<String> = emptySet()

    private val saveRunnable = object : Runnable {
        override fun run() {
            rememberCurrentPosition(force = false)
            if (player.isPlaying) handler.postDelayed(this, SAVE_INTERVAL_MS)
        }
    }

    override fun onCreate() {
        super.onCreate()
        val settings = app.settings
        stopAtEnd = settings.repeatStop
        // Os links do YouTube viram o endereço do áudio só na hora de tocar (KeyTubeStreams), e
        // as músicas ficam guardadas um tempo (StreamCache): no crossfade, o player que toca a
        // faixa que entra lê o que o outro já tinha baixado dela.
        dataSources = StreamCache.factory(this, DefaultDataSource.Factory(this))
        KeyTubeStreams.wantsVideo = { videoId -> settings.showVideo && videoId in queuedVideos }
        val resolverContext = applicationContext
        KeyTubeStreams.alternate = { videoId, video ->
            val mode = if (video) YtDlpResolver.Mode.PLAYBACK else YtDlpResolver.Mode.PLAYBACK_AUDIO
            val result = YtDlpResolver.resolveBlocking(
                resolverContext, YouTubeLinks.extractorUrl(videoId), mode,
                cookieHeader = app.keyTubeAccount.sessionCookie(),
            )
            val stream = result.primary
            val now = System.currentTimeMillis()
            val expires = minOf(StreamHeaders.expiresAtMs(stream.url, now), now + 5 * 60_000L)
            KeyTubeExtractor.ResolvedAudio(stream.url, PlaybackStreamPolicy.safeHeaders(stream.headers), expires,
                isLive = result.isLive, fromFallback = true, isHls = stream.isHls)
        }
        // Dois players iguais, e o serviço vê sempre o que toca: no crossfade, a faixa que entra
        // toca no outro e passa a ser a do serviço, sem trocar de player no meio (Crossfader).
        players = SwitchingPlayer(buildPlayer(handlesAudioFocus = true), buildPlayer(handlesAudioFocus = false))
        player = players
        // A próxima faixa da fila já começa a carregar antes da hora, como o preload do Windows:
        // a troca (com ou sem crossfade) não espera o link do KeyTube nem o começo do arquivo.
        player.preloadConfiguration = ExoPlayer.PreloadConfiguration(NEXT_ITEM_PRELOAD_US)
        // A velocidade e o tom voltam como estavam, como no Windows.
        player.playbackParameters = PlaybackParameters(settings.speed, Shortcuts.pitchScale(settings.pitchSemitones))
        player.repeatMode = if (settings.repeatStop) Player.REPEAT_MODE_OFF else settings.repeatMode
        player.shuffleModeEnabled = settings.shuffle
        // Uma sessão de áudio só do KeyTune, para o equalizador valer só para o que ele toca.
        getSystemService(AudioManager::class.java)?.generateAudioSessionId()
            ?.takeIf { it > 0 }
            ?.let { player.audioSessionId = it }
        Cues.attach(this)
        announcer = TrackAnnouncer(this, settings)
        // Antes de ouvir o player: a troca de faixa e os erros já passam por eles.
        abLoop = AbLoopController(this, player, bookmarksFor = { app.bookmarks.bookmarksFor(it) }, changed = ::publishState)
        radioTitle = RadioTitleTracker(
            this,
            player,
            settings,
            announcer,
            notice = { notice(it, AnnounceKind.TRACK) },
            changed = ::publishState,
            metadataChanged = ::postSessionMetadata,
        )
        liveReconnect = LiveReconnector(this, player, handler, notice = { notice(it, AnnounceKind.PLAYBACK) })
        sleepTimer = SleepTimer(
            this,
            player,
            handler,
            notice = { notice(it, AnnounceKind.TIMER) },
            changed = ::publishState,
            keepsPausingAtEnd = ::stopsAtEndOfTrack,
        )
        chapters = ChapterTracker(this, player, handler, session = { app.keyTubeAccount.sessionCookie() }, notice = { notice(it, AnnounceKind.CHAPTER) }, changed = ::publishState)
        history = HistoryTracker(player, handler, settings, app.libraryMarks)
        youTubeHistory = YouTubeHistoryReporter(player, handler, settings, app.keyTubeAccount) { app.youTubeWeb }
        equalizer = PlayerEqualizer(settings, app.equalizerPresets, playlistId = ::currentPlaylistId)
        equalizer.attach(player.audioSessionId)
        player.addListener(playerListener)
        subtitleReader = SubtitleReader(player, settings, notice = { notice(it) })
        subtitleReader.applyTrackPreference()
        autoDj = AutoDjEngine(this, player, handler, settings, app.playlists)
        crossfader = Crossfader(
            players,
            handler,
            settings,
            allowed = { !isLive() && !abLoop.isActive },
            showsVideo = { item -> YouTubeLinks.videoId(item.mediaId)?.let(KeyTubeStreams.wantsVideo) == true },
            autoDj = autoDj,
            mixChanged = ::applySkipSilence,
            fadeEnded = ::announceAfterCrossfade,
        )
        shortFade = ShortFade(
            handler,
            sounding = { player.isPlaying || crossfader.outgoingSounding },
            setGain = crossfader::setFadeGain,
        )
        sponsorBlock = SponsorBlockTracker(
            this,
            player,
            handler,
            settings,
            setMuted = crossfader::setSegmentMuted,
            notice = ::notice,
            changed = ::publishState,
        )
        autoDjSession = AutoDjSessionController(this, player, autoDj, app.playlists, changed = ::publishState, prepare = ::withSubtitles)
        relatedAutoplay = RelatedAutoplay(
            player,
            handler,
            settings,
            app.keyTubeAccount,
            notice = ::notice,
            text = ::getString,
            busy = { autoDjSession.isActive },
            stopsAtEnd = ::stopsAtEndOfTrack,
        )
        youTubeNotifications = YouTubeNotificationWatcher(this, handler, settings, app.keyTubeAccount, app.youTubeWeb, notice = { notice(it, AnnounceKind.YT_NOTIFICATIONS) })
        youTubeNotifications.refresh()
        // A última fila volta pausada, como a sessão que o Windows restaura ao iniciar.
        queueRestorer = QueueRestorer(this, player, handler, settings, prepare = ::withSubtitles, background = subtitleSearch)
        if (queueRestorer.start()) pendingRestoreNotice = restoredNotice()

        val openApp = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(MainActivity.EXTRA_OPEN_PLAYER, true),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        sessionPlayer = SeekStepPlayer(player, settings, shortFade, crossfader, radioTitle = { radioTitle.title })
        session = MediaSession.Builder(this, sessionPlayer)
            .setCallback(sessionCallback)
            .setSessionActivity(openApp)
            .build()
        setMediaNotificationProvider(TitleFallbackNotificationProvider(this))
        applySkipSilence()
        publishState()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Fechar o app pela lista de recentes não para a música que está tocando.
        val current = session?.player
        if (current == null || !current.playWhenReady || current.mediaItemCount == 0 ||
            current.playbackState == Player.STATE_ENDED
        ) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        KeyTubeStreams.wantsVideo = { false }
        KeyTubeStreams.alternate = null
        alternateVideoId?.let(KeyTubeStreams::stopForcingAlternate)
        sleepTimer.release()
        chapters.release()
        history.release()
        youTubeHistory.release()
        sponsorBlock.release()
        relatedAutoplay.release()
        youTubeNotifications.release()
        crossfader.release()
        autoDjSession.release()
        autoDj.release()
        queueRestorer.release()
        shortFade.release()
        subtitleSearch.shutdownNow()
        announcer.release()
        equalizer.release()
        rememberCurrentPosition()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    private fun noteVideos(items: List<MediaItem>) {
        val found = videoIdsOf(items)
        if (found.isNotEmpty()) queuedVideos = queuedVideos + found
    }

    private fun videoIdsOf(items: List<MediaItem>): Set<String> = items.asSequence()
        .filter { it.mediaMetadata.mediaType == MediaMetadata.MEDIA_TYPE_VIDEO }
        .mapNotNull { YouTubeLinks.videoId(it.mediaId) }
        .toSet()

    private val sessionCallback = object : MediaSession.Callback {
        override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
            if (controller.packageName != packageName) return super.onConnect(session, controller)
            val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon()
            PlaybackCommands.ALL.forEach { commands.add(PlaybackCommands.command(it)) }
            return MediaSession.ConnectionResult.accept(commands.build(), MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS)
        }

        override fun onPostConnect(session: MediaSession, controller: MediaSession.ControllerInfo) {
            // A sessão restaurada é anunciada quando a tela do KeyTune já ouve o player, um pouco
            // depois de ligar, para o aviso não se perder na abertura.
            if (controller.packageName != packageName || pendingRestoreNotice == null) return
            handler.removeCallbacks(restoreNotice)
            handler.postDelayed(restoreNotice, RESTORE_NOTICE_DELAY_MS)
        }

        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> {
            val resolved = mediaItems.map(MediaItems::resolve)
            // Antes de o player pedir o primeiro endereço: um vídeo já sai com a imagem.
            noteVideos(resolved)
            // Outro app só põe na fila endereços da internet; arquivos e conteúdos do aparelho
            // vêm só das telas do próprio KeyTune.
            if (controller.packageName != packageName) return Futures.immediateFuture(resolved.filter(::isWebItem).toMutableList())
            if (!app.settings.readSubtitles) return Futures.immediateFuture(resolved.toMutableList())
            // Os vídeos de uma pasta ganham a legenda que estiver ao lado, para "Ler legendas".
            return subtitleSearch.submit(
                Callable<MutableList<MediaItem>> {
                    resolved.mapIndexed { index, item ->
                        if (index < SidecarSubtitles.MAX_ITEMS) SidecarSubtitles.attach(this@PlaybackService, item) else item
                    }.toMutableList()
                },
            )
        }

        private fun isWebItem(item: MediaItem): Boolean =
            item.localConfiguration?.uri?.scheme?.lowercase() in setOf("http", "https")

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            if (controller.packageName != packageName) {
                return Futures.immediateFuture(SessionResult(SessionError.ERROR_PERMISSION_DENIED))
            }
            val message = when (customCommand.customAction) {
                PlaybackCommands.AB_PRESS -> abLoop.press()
                PlaybackCommands.AB_BOOKMARKS -> abLoop.loopBetweenBookmarks()
                PlaybackCommands.AB_CLEAR -> abLoop.clear(announce = true)
                PlaybackCommands.SET_SKIP_SILENCE -> setSkipSilence(args.getBoolean(PlaybackCommands.ARG_ENABLED))
                PlaybackCommands.SET_REPEAT -> setRepeat(args.getInt(PlaybackCommands.ARG_MODE, RepeatModes.OFF))
                PlaybackCommands.CYCLE_REPEAT -> setRepeat(RepeatModes.next(currentRepeatMode()))
                PlaybackCommands.NEW_LIST_MODES -> newListModes.expect(args)
                PlaybackCommands.SET_AUTOPLAY_NEXT -> setAutoplayNext(args.getBoolean(PlaybackCommands.ARG_ENABLED, true))
                PlaybackCommands.SLEEP_SET -> {
                    val minutes = args.getInt(PlaybackCommands.ARG_MINUTES, 0)
                    if (minutes > 0) sleepTimer.start(minutes) else sleepTimer.startAtEndOfItem(isLive())
                }
                PlaybackCommands.SLEEP_CANCEL -> sleepTimer.cancel()
                PlaybackCommands.CHAPTER_NEXT -> chapters.next()
                PlaybackCommands.CHAPTER_PREVIOUS -> chapters.previous()
                PlaybackCommands.CHAPTER_GO -> chapters.goTo(args.getInt(PlaybackCommands.ARG_INDEX, -1))
                PlaybackCommands.CHAPTERS_REQUEST -> chapters.request()
                PlaybackCommands.SET_LOCAL_AUDIO_TRACK -> localAudioTracks.select(
                    player,
                    args.getInt(PlaybackCommands.ARG_AUDIO_TRACK_REVISION, -1),
                    args.getInt(PlaybackCommands.ARG_INDEX, -1),
                )
                PlaybackCommands.EQ_APPLY -> {
                    equalizer.apply()
                    publishState()
                    ""
                }
                PlaybackCommands.AUTODJ_REFRESH -> {
                    autoDj.refresh()
                    ""
                }
                PlaybackCommands.SB_SKIP -> sponsorBlock.skipPending()
                PlaybackCommands.SB_UNDO -> sponsorBlock.undo()
                PlaybackCommands.SB_MARK_START -> sponsorBlock.markStart()
                PlaybackCommands.SB_SUBMIT -> sponsorBlock.submit(
                    args.getString(PlaybackCommands.ARG_CATEGORY).orEmpty(),
                    args.getLong(PlaybackCommands.ARG_END_MS, -1L),
                )
                PlaybackCommands.SB_VOTE -> sponsorBlock.vote(args.getBoolean(PlaybackCommands.ARG_ENABLED, true))
                PlaybackCommands.YT_NOTIFY_REFRESH -> {
                    youTubeNotifications.refresh()
                    ""
                }
                PlaybackCommands.SB_REFRESH -> {
                    sponsorBlock.refresh()
                    ""
                }
                PlaybackCommands.AUTODJ_SESSION_START -> autoDjSession.start(
                    args.getString(PlaybackCommands.ARG_PLAYLIST).orEmpty(),
                    args.getInt(PlaybackCommands.ARG_INDEX, 0),
                )
                PlaybackCommands.AUTODJ_SESSION_NEXT -> autoDjSession.replaceNext()
                PlaybackCommands.AUTODJ_SESSION_RECALCULATE -> autoDjSession.recalculate()
                PlaybackCommands.AUTODJ_SESSION_PREPARATION -> autoDjSession.togglePreparation()
                PlaybackCommands.AUTODJ_SESSION_END -> autoDjSession.end()
                else -> return Futures.immediateFuture(SessionResult(SessionError.ERROR_NOT_SUPPORTED))
            }
            val extras = Bundle().apply { putString(PlaybackCommands.RESULT_MESSAGE, message) }
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS, extras))
        }
    }

    private val playerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            // A duração aparece quando a mídia carrega, mesmo que a passagem de uma
            // faixa para a outra não passe por STATE_READY de novo.
            recordDuration()
            if (events.contains(Player.EVENT_TRACKS_CHANGED) || events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION)) {
                if (localAudioTracks.refresh(player)) publishState()
            }
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            if (reason == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) {
                // Uma lista nova que não é playlist começa com os modos de "Listas novas". Se a lista
                // nova substitui uma sessão AutoDJ, a sessão só acaba depois deste aviso (e devolve
                // os modos de antes dela): o pedido fica para a troca de faixa, logo em seguida.
                if (!inAutoDjSession()) applyNewListModes()
                relatedAutoplay.onQueueChanged()
                queuedVideos = videoIdsOf((0 until player.mediaItemCount).map(player::getMediaItemAt))
            }
        }

        override fun onCues(cueGroup: CueGroup) {
            subtitleReader.onCues(cueGroup)
        }

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason == Player.DISCONTINUITY_REASON_SEEK) subtitleReader.onSeek()
            val oldItem = oldPosition.mediaItem ?: return
            if (oldPosition.mediaItemIndex != newPosition.mediaItemIndex || oldItem != newPosition.mediaItem) {
                val ended = reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION
                remember(oldItem.mediaId, oldPosition.positionMs, ended)
                rememberPlaylistPoint(oldItem, oldPosition.mediaItemIndex, if (ended) 0L else oldPosition.positionMs, force = true)
                if (ended) markEpisodeFinished(oldItem)
            }
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            // O crossfade vê a troca primeiro: uma faixa escolhida no meio dele o fecha (a que
            // saía desce depressa, ou para já se estava pausada), para a faixa nova ser vista sem
            // ele: ela volta ao ponto onde parou e o locutor não espera.
            crossfader.itemChanged()
            if (retryMediaId != mediaItem?.mediaId) {
                retryMediaId = mediaItem?.mediaId
                retriedVideoId = null
                formatCorrections = 0
                webRefreshed = false
                alternateVideoId?.let(KeyTubeStreams::stopForcingAlternate)
                alternateVideoId = null
            }
            liveReconnect.cancel()
            pendingRestoreNotice = null
            radioTitle.clear()
            chapters.onItemChanged(mediaItem)
            history.onItemChanged(mediaItem?.mediaId, reason)
            youTubeHistory.onItemChanged(mediaItem)
            sponsorBlock.onItemChanged(mediaItem)
            relatedAutoplay.onItemChanged()
            subtitleReader.onItemChanged()
            if (reason != Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT) {
                localAudioTracks.itemChanged(player)
                publishState()
            }
            onPlaylistMaybeChanged()
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && !inAutoDjSession()) applyNewListModes()
            rememberPlaylistPoint(mediaItem, player.currentMediaItemIndex, player.currentPosition, force = true)
            abLoop.clear(announce = false)
            applySkipSilence()
            announceTrack(mediaItem, reason)
            if (mediaItem == null || reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT) return
            if (!app.settings.resumeLongMedia) return
            // Na mistura do crossfade ou do AutoDJ, a próxima já entra no ponto planejado.
            if (crossfader.isOwnChange) return
            val saved = app.resume.get(mediaItem.mediaId) ?: return
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && player.currentPosition > 1_000) return
            val target = ResumePolicy.resumePosition(saved)
            player.seekTo(target)
            notice(getString(R.string.notice_resumed, PositionText.format(target)), AnnounceKind.PLAYBACK)
        }

        override fun onPlayerError(error: PlaybackException) {
            val item = player.currentMediaItem
            val videoId = item?.let { YouTubeLinks.videoId(it.mediaId) }
            val causes = generateSequence<Throwable>(error) { it.cause }.take(12).toList()
            val changed = causes.filterIsInstance<PlaybackStreamPolicy.FormatChanged>().firstOrNull()
            if (item != null && changed != null && formatCorrections < 2) {
                formatCorrections++
                val switched = MediaItems.withResolvedStreamFormat(item, changed.hls, changed.live, transient = videoId != null)
                val index = player.currentMediaItemIndex
                val resumeAt = player.currentPosition
                history.continueAfterReplacing(item.mediaId)
                player.replaceMediaItem(index, switched)
                if (changed.live) player.seekToDefaultPosition(index) else player.seekTo(index, resumeAt)
                player.prepare()
                return
            }

            val status = causes.filterIsInstance<HttpDataSource.InvalidResponseCodeException>().firstOrNull()
            val retryStatus = status?.let { PlaybackStreamPolicy.retryableYouTubeStatus(it.responseCode, it.dataSpec.uri.host) } == true
            val onAlternate = videoId != null && (alternateVideoId == videoId || KeyTubeStreams.usedAlternate(videoId) ||
                KeyTubeStreams.failedAlternate(error))
            val webPage = item?.takeIf(MediaItems::isExternalWebPage)?.let(MediaItems::externalWebUrl)
            if (webPage != null && !webRefreshed && (status?.responseCode == 404 || status?.responseCode == 410)) {
                webRefreshed = true
                WebMediaStreams.invalidate(webPage)
                player.prepare()
                return
            }

            // Um endereço expira: tenta primeiro renovar o link nativo, uma vez. Não tenta
            // outro extrator ao receber uma resposta de autenticação ou acesso negado.
            if (videoId != null && !onAlternate && videoId != retriedVideoId && retryStatus) {
                retriedVideoId = videoId
                KeyTubeStreams.invalidate(videoId)
                player.prepare()
                return
            }
            val canAlternate = if (status != null || error.errorCode == PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS) {
                retryStatus
            } else alternateCanHelp(error.errorCode)
            if (videoId != null && !onAlternate && changed == null && canAlternate &&
                KeyTubeStreams.allowsAlternate(KeyTubeException.reasonOf(error)) && !KeyTubeStreams.isLive(videoId)
            ) {
                alternateVideoId = videoId
                KeyTubeStreams.requestAlternate(videoId)
                player.prepare()
                return
            }
            if (onAlternate && videoId != null) {
                // A tentativa alternativa já foi gasta. A próxima visita resolve um link novo.
                alternateVideoId = videoId
                KeyTubeStreams.discardAlternate(videoId)
            }
            // Uma rádio ou live nativa que caiu por erro de rede volta sozinha, três vezes.
            if (item != null && !onAlternate && changed == null && liveReconnect.onError(item, error.errorCode)) return
            val title = item?.let { MediaItems.label(it.mediaMetadata) }.orEmpty().ifEmpty { getString(R.string.untitled) }
            val message = if (videoId != null) {
                KeyTubeException.message(this@PlaybackService, error)
            } else if (item?.let(MediaItems::externalWebUrl) != null && status != null) {
                getString(R.string.web_stream_http_error, title, status.responseCode)
            } else {
                getString(R.string.playback_error, title)
            }
            notice(message, AnnounceKind.ERRORS)
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            // O temporizador "ao fim da faixa" vem antes, como no Windows: ele só pausa.
            val timerAtEnd = sleepTimer.pausesAtEndOfItem
            sleepTimer.onPlayWhenReadyChanged(playWhenReady, reason)
            if (!playWhenReady) announcer.stop()
            if (!playWhenReady && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM && !timerAtEnd && stopsAtEndOfTrack()) {
                finishTrack()
            }
        }

        override fun onTracksChanged(tracks: Tracks) {
            equalizer.setReplayGain(replayGainOf(tracks), player.currentMediaItem?.mediaId)
            // As tags da faixa vão no estado, para a cópia com os efeitos saber do ReplayGain.
            publishState()
        }

        override fun onAudioSessionIdChanged(audioSessionId: Int) {
            equalizer.attach(audioSessionId)
            publishState()
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            val timerAtEnd = sleepTimer.pausesAtEndOfItem
            sleepTimer.onPlaybackStateChanged(playbackState)
            val item = player.currentMediaItem ?: return
            when (playbackState) {
                Player.STATE_READY -> recordDuration()
                Player.STATE_ENDED -> {
                    app.resume.remove(item.mediaId)
                    markEpisodeFinished(item)
                    // A última faixa da fila também acaba com o aviso de "Tocar apenas esta faixa".
                    if (!timerAtEnd && player.playWhenReady && stopsAtEndOfTrack()) {
                        notice(getString(R.string.track_finished), AnnounceKind.PLAYBACK)
                    }
                }
            }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            // Voltou a tocar: a próxima queda tem as três tentativas de novo.
            liveReconnect.onIsPlayingChanged(isPlaying)
            chapters.onIsPlayingChanged(isPlaying)
            history.onIsPlayingChanged(isPlaying)
            youTubeHistory.onIsPlayingChanged(isPlaying)
            sponsorBlock.onIsPlayingChanged(isPlaying)
            handler.removeCallbacks(saveRunnable)
            if (isPlaying) handler.postDelayed(saveRunnable, SAVE_INTERVAL_MS) else rememberCurrentPosition()
        }

        override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) {
            // A música calada por um tempo (uma ligação tocando, o aviso de outro app): a voz
            // do locutor, que não tem o foco de áudio, se cala junto.
            if (playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE) announcer.stop()
        }

        override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
            applySkipSilence()
            // A mudança chega às telas e à notificação sem a música da rádio; ela volta logo depois.
            if (radioTitle.title.isNotEmpty()) postSessionMetadata()
        }

        override fun onMetadata(metadata: Metadata) {
            for (index in 0 until metadata.length()) {
                val icy = metadata.get(index) as? IcyInfo ?: continue
                radioTitle.onTitle(icy.title)
            }
        }

        override fun onPlaybackParametersChanged(playbackParameters: PlaybackParameters) {
            // No AutoDJ, a faixa que entra anda no tempo da que sai só durante a transição.
            if (!crossfader.drivesSpeed) app.settings.speed = playbackParameters.speed
            // O tom só muda pelas telas e pelo teclado; a transição mexe só na velocidade.
            app.settings.pitchSemitones = Shortcuts.semitones(playbackParameters.pitch)
        }

        // A sessão AutoDJ desliga os dois só enquanto dura; isso não fica guardado.
        override fun onRepeatModeChanged(repeatMode: Int) {
            // Uma repetição ligada por outro controle (a notificação, o relógio) tira "Tocar apenas esta faixa".
            if (!inAutoDjSession() && repeatMode != Player.REPEAT_MODE_OFF) stopAtEnd = false
            rememberModes()
            publishState()
        }

        override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) = rememberModes()
    }

    private fun currentPlaylistId(): String? = player.currentMediaItem?.let(MediaItems::playlistId)

    /**
     * A faixa nova pode vir de outra playlist: como a troca de aba no Windows, valem o
     * equalizador, a ordem aleatória e a repetição dela (ou os gerais, fora de uma playlist).
     */
    private fun onPlaylistMaybeChanged() {
        val playlist = currentPlaylistId()
        val equalizerChanged = equalizer.onItemChanged()
        val playlistChanged = playlist != modesPlaylist
        if (playlistChanged && !inAutoDjSession()) {
            modesPlaylist = playlist
            applyModes(effectiveModes(playlist))
        }
        if (equalizerChanged || playlistChanged) publishState()
    }

    /** Põe no player a ordem aleatória e a repetição de [modes]; "Tocar apenas esta faixa" deixa o player sem repetição. */
    private fun applyModes(modes: PlaybackModes) {
        stopAtEnd = modes.repeatMode == RepeatModes.STOP
        if (player.shuffleModeEnabled != modes.shuffle) player.shuffleModeEnabled = modes.shuffle
        val repeat = RepeatModes.playerMode(modes.repeatMode)
        if (player.repeatMode != repeat) player.repeatMode = repeat
    }

    private fun effectiveModes(playlist: String?): PlaybackModes =
        PlaybackModes.effective(app.settings.globalModes, playlist?.let(app.settings::playlistModes))

    /**
     * Guarda a ordem aleatória e a repetição: na playlist que toca, como cada aba do Windows
     * guarda as suas, ou nas gerais, fora de uma playlist. Uma playlist só ganha as suas quando
     * elas ficam diferentes das que ela já segue; a sessão do AutoDJ não muda nenhuma.
     */
    private fun rememberModes() {
        if (inAutoDjSession()) return
        saveModes(PlaybackModes(player.shuffleModeEnabled, RepeatModes.of(player.repeatMode, stopAtEnd)), currentPlaylistId())
    }

    private fun saveModes(modes: PlaybackModes, playlist: String?) {
        if (playlist == null) {
            app.settings.shuffle = modes.shuffle
            app.settings.repeatMode = RepeatModes.playerMode(modes.repeatMode)
            app.settings.repeatStop = modes.repeatMode == RepeatModes.STOP
        } else if (modes != effectiveModes(playlist)) {
            app.settings.setPlaylistModes(playlist, modes)
        }
    }

    /** O modo de repetição que a pessoa escolheu; na sessão AutoDJ, o que volta quando ela acabar. */
    private fun currentRepeatMode(): Int {
        val playerMode = if (inAutoDjSession()) autoDjSession.modesAfterSession?.second ?: player.repeatMode else player.repeatMode
        return RepeatModes.of(playerMode, stopAtEnd)
    }

    // --- ReplayGain ------------------------------------------------------------

    /** As tags de ReplayGain da faixa de áudio que está tocando, como o MPV as lê no Windows. */
    private fun inAutoDjSession(): Boolean = ::autoDjSession.isInitialized && autoDjSession.isActive

    /**
     * O item com a legenda que estiver ao lado do vídeo, para "Ler legendas", nas filas que
     * não passam pela sessão (a restaurada ao abrir e a da sessão AutoDJ).
     */
    private fun withSubtitles(item: MediaItem): MediaItem =
        if (app.settings.readSubtitles) SidecarSubtitles.attach(this, item) else item

    private fun replayGainOf(tracks: Tracks): AudioDynamics.ReplayGainTags? {
        val pairs = mutableListOf<Pair<String, String>>()
        for (group in tracks.groups) {
            if (group.type != C.TRACK_TYPE_AUDIO || !group.isSelected) continue
            for (index in 0 until group.length) {
                if (!group.isTrackSelected(index)) continue
                val metadata = group.getTrackFormat(index).metadata ?: continue
                for (entry in 0 until metadata.length()) {
                    when (val item = metadata.get(entry)) {
                        is TextInformationFrame -> item.description?.let { name -> item.values.firstOrNull()?.let { pairs += name to it } }
                        is VorbisComment -> pairs += item.key to item.value
                        is InternalFrame -> pairs += item.description to item.text
                    }
                }
            }
        }
        return AudioDynamics.replayGainTags(pairs).takeUnless { it.isEmpty }
    }

    // --- Crossfade -------------------------------------------------------------

    /**
     * Um dos dois players: o mesmo jeito de abrir as mídias e o equalizador nos dois. Só o
     * player que toca a faixa do serviço tem o foco de áudio e para com os fones desconectados
     * ([SwitchingPlayer.swap] passa os dois de um para o outro).
     */
    private fun alternateCanHelp(code: Int): Boolean = when (code) {
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED,
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT,
        PlaybackException.ERROR_CODE_IO_INVALID_HTTP_CONTENT_TYPE,
        PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND,
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED,
        PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED -> true
        else -> false
    }

    private fun buildPlayer(handlesAudioFocus: Boolean): ExoPlayer = ExoPlayer.Builder(this, EffectsRenderersFactory(this))
        .setMediaSourceFactory(WebMediaStreams.mediaSources(applicationContext, DefaultMediaSourceFactory(dataSources)) { expectedHls ->
            StreamCache.factory(applicationContext, DefaultDataSource.Factory(applicationContext), expectedHls)
        })
        .setAudioAttributes(AUDIO_ATTRIBUTES, handlesAudioFocus)
        .setHandleAudioBecomingNoisy(handlesAudioFocus)
        .setWakeMode(C.WAKE_MODE_NETWORK)
        .build()

    // --- Retomada -------------------------------------------------------------

    private fun recordDuration() {
        val item = player.currentMediaItem ?: return
        // Ao vivo, a "duração" é só a janela que dá para voltar: não há onde retomar.
        if (player.isCurrentMediaItemLive) return
        val duration = player.duration
        if (item.mediaId.isNotEmpty() && duration != C.TIME_UNSET) durations[item.mediaId] = duration
    }

    /** [force] grava a posição na playlist mesmo que ela tenha andado pouco (pausa, parada, fim do serviço). */
    private fun rememberCurrentPosition(force: Boolean = true) {
        recordDuration()
        val item = player.currentMediaItem ?: return
        val ended = player.playbackState == Player.STATE_ENDED
        remember(item.mediaId, player.currentPosition, ended = ended)
        // A playlist tocou até o fim: o próximo Tocar começa do primeiro item, não da última faixa.
        if (ended) {
            MediaItems.playlistId(item)?.takeIf { it.isNotEmpty() }?.let(app.playlistResume::remove)
            return
        }
        rememberPlaylistPoint(item, player.currentMediaItemIndex, player.currentPosition, force)
    }

    /**
     * Guarda onde a playlist do item parou (a faixa e a posição), como cada aba do Windows;
     * itens fora de uma playlist não guardam nada. Ao vivo, só a faixa.
     */
    private fun rememberPlaylistPoint(item: MediaItem?, index: Int, positionMs: Long, force: Boolean) {
        if (item == null || item.mediaId.isEmpty()) return
        val playlist = MediaItems.playlistId(item)?.takeIf { it.isNotEmpty() } ?: return
        val live = MediaItems.isLiveRadio(item.mediaMetadata) || MediaItems.isLiveStream(item)
        val point = PlaylistResumePoint(item.mediaId, index, if (live) 0L else positionMs.coerceAtLeast(0L))
        if (PlaylistResume.shouldSave(app.playlistResume.get(playlist), point, force)) app.playlistResume.put(playlist, point)
    }

    private fun remember(mediaId: String, positionMs: Long, ended: Boolean) {
        if (mediaId.isEmpty()) return
        val duration = durations[mediaId] ?: return
        val settings = app.settings
        val edgeMs = settings.resumeEdgeSeconds * 1_000L
        if (!ended && settings.resumeLongMedia && ResumePolicy.shouldRemember(positionMs, duration, settings.resumeMinimumMinutes * 60_000L, edgeMs)) {
            app.resume.put(mediaId, positionMs)
        } else if (ended || duration - positionMs <= edgeMs) {
            app.resume.remove(mediaId)
        }
    }

    /** Um episódio que tocou até o fim fica marcado como ouvido na lista do podcast. */
    private fun markEpisodeFinished(item: MediaItem) {
        if (item.mediaMetadata.mediaType == MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE) {
            app.podcastStore.setFinished(item.mediaId, true)
        }
    }

    // --- Pular silêncio -------------------------------------------------------

    /** Rádio ao vivo toca normal: não há o que adiantar num stream que chega em tempo real. */
    private fun isLive(): Boolean =
        player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata) ||
            (player.currentMediaItem?.mediaMetadata?.let(MediaItems::isLiveRadio) ?: false)

    private fun applySkipSilence() {
        // A transição do AutoDJ cuida da velocidade das duas faixas; pular silêncio brigaria com ela.
        val wanted = app.settings.skipSilence && !isLive() && !(::crossfader.isInitialized && crossfader.drivesSpeed)
        if (player.skipSilenceEnabled != wanted) player.skipSilenceEnabled = wanted
    }

    private fun setSkipSilence(enabled: Boolean): String {
        app.settings.skipSilence = enabled
        applySkipSilence()
        publishState()
        return getString(if (enabled) R.string.skip_silence_on else R.string.skip_silence_off)
    }

    // --- Repetição e reprodução automática -------------------------------------

    /** Se o player para ao fim da faixa atual: veja [RepeatModes.stopsAtEnd]. */
    private fun stopsAtEndOfTrack(): Boolean =
        RepeatModes.stopsAtEnd(player.repeatMode, stopAtEnd, app.settings.autoplayNext, inAutoDjSession())

    /**
     * Parar ao fim da faixa é o pauseAtEndOfMediaItems do Media3, que o temporizador "ao fim
     * da faixa" também usa: vale quando um dos dois pede. Também desliga o crossfade e o
     * AutoDJ fora da sessão, que não passam para a próxima com ele ligado.
     */
    private fun syncStopAtEnd() {
        if (!::sleepTimer.isInitialized) return
        val wanted = stopsAtEndOfTrack() || sleepTimer.pausesAtEndOfItem
        if (player.pauseAtEndOfMediaItems != wanted) player.pauseAtEndOfMediaItems = wanted
        // Parando ao fim desta, a próxima não precisa vir antes da hora (e gastar dados à toa).
        val preload = !wanted
        if (preload != preloadingNext) {
            preloadingNext = preload
            player.preloadConfiguration =
                if (preload) ExoPlayer.PreloadConfiguration(NEXT_ITEM_PRELOAD_US) else ExoPlayer.PreloadConfiguration.DEFAULT
        }
    }

    /** Como o Windows ao fim da faixa sem passar para a próxima: ela volta ao começo, parada, e o KeyTune avisa. */
    private fun applyNewListModes() {
        newListModes.takeOnQueueChange(player, enabled = true)?.let { modes ->
            applyModes(modes)
            rememberModes()
            publishState()
        }
    }

    private fun finishTrack() {
        val item = player.currentMediaItem ?: return
        app.resume.remove(item.mediaId)
        markEpisodeFinished(item)
        // A última faixa da playlist acabou: como no fim da lista, o próximo Tocar começa do início.
        if (!player.hasNextMediaItem()) MediaItems.playlistId(item)?.takeIf { it.isNotEmpty() }?.let(app.playlistResume::remove)
        player.seekTo(player.currentMediaItemIndex, 0)
        notice(getString(R.string.track_finished), AnnounceKind.PLAYBACK)
    }

    private fun setRepeat(mode: Int): String {
        val wanted = mode.takeIf { it in RepeatModes.ORDER } ?: RepeatModes.OFF
        stopAtEnd = wanted == RepeatModes.STOP
        val playerMode = RepeatModes.playerMode(wanted)
        if (inAutoDjSession()) {
            // A sessão toca sem repetição, como no Windows: a escolha vale quando ela acabar.
            autoDjSession.setRepeatAfterSession(playerMode)
            autoDjSession.modesAfterSession?.let { (shuffle, _) -> saveModes(PlaybackModes(shuffle, wanted), currentPlaylistId()) }
        } else {
            player.repeatMode = playerMode
            // Entre desligada e "Tocar apenas esta faixa" o player não muda (nem avisa): guarda aqui.
            rememberModes()
        }
        publishState()
        return getString(repeatLabel(wanted)) + "."
    }

    private fun setAutoplayNext(enabled: Boolean): String {
        app.settings.autoplayNext = enabled
        publishState()
        return getString(if (enabled) R.string.autoplay_next_on else R.string.autoplay_next_off)
    }

    // --- Modo locutor ----------------------------------------------------------

    /**
     * O nome da faixa que começou, falado pelo locutor por cima do começo. Repetir a mesma
     * faixa, ou trocar a mesma de lugar na fila (uma reconexão ao vivo), não fala de novo.
     */
    private fun announceTrack(item: MediaItem?, reason: Int) {
        pendingAnnouncement = null
        announceSerial++
        // A faixa nova começa no volume cheio; no crossfade, a que sai ainda toca e a música
        // volta aos poucos, como no Windows.
        announcer.stop(immediate = !crossfader.isMixing)
        if (item == null || reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT) return
        val repeated = reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && item.mediaId == announcedMediaId
        announcedMediaId = item.mediaId
        if (repeated) return
        if (!app.settings.announcerEnabled) {
            // Sem o locutor, a troca de faixa sozinha ou pelo próximo e anterior é falada pelo
            // leitor de tela, como o aviso "Troca de faixa" do Windows (que se cala em Acessibilidade).
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO || reason == Player.MEDIA_ITEM_TRANSITION_REASON_SEEK) {
                notice(MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }, AnnounceKind.TRACK)
            }
            return
        }
        val metadata = item.mediaMetadata
        val track = AnnouncerPhrases.trackOf(metadata.title?.toString(), metadata.artist?.toString(), MediaItems.label(metadata)) ?: return
        val stillPlaying = { isPlayingItem(item) }
        // No meio do crossfade, o locutor espera ele acabar: a música abaixava duas vezes, uma
        // pela subida do crossfade e outra pela voz, por cima uma da outra.
        if (crossfader.isFadingIn) {
            pendingAnnouncement = { if (stillPlaying()) announcer.announce(track, stillPlaying) }
        } else {
            announcer.announce(track, stillPlaying)
        }
    }

    /**
     * Se [item] ainda toca: é a faixa do serviço, ela segue tocando (ou carregando) e nada a
     * calou (o parar, o fim da fila, uma ligação).
     */
    private fun isPlayingItem(item: MediaItem): Boolean {
        val state = player.playbackState
        return player.playWhenReady &&
            (state == Player.STATE_READY || state == Player.STATE_BUFFERING) &&
            player.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE &&
            player.currentMediaItem?.mediaId == item.mediaId
    }

    /** O crossfade acabou: o nome da faixa que entrou é falado agora, com a música já cheia. */
    private fun announceAfterCrossfade() {
        val speak = pendingAnnouncement ?: return
        pendingAnnouncement = null
        val serial = announceSerial
        // O fim do crossfade pode vir no meio de um aviso do player (de outra troca de faixa):
        // o locutor entra depois, e só se ela ainda é a faixa que começou.
        handler.post { if (serial == announceSerial) speak() }
    }

    // --- Rádio: a música de agora --------------------------------------------

    /** Depois dos avisos do player, a sessão (telas, notificação, relógio) recebe o que ela mostra agora. */
    private fun postSessionMetadata() {
        handler.removeCallbacks(refreshSessionMetadata)
        handler.post(refreshSessionMetadata)
    }

    // --- Sessão restaurada -----------------------------------------------------

    /** Como o "Sessão restaurada" do Windows: o que voltou e onde ficou pausado. */
    private fun restoredNotice(): String {
        val item = player.currentMediaItem
        val title = item?.let { MediaItems.label(it.mediaMetadata) }.orEmpty().ifEmpty { getString(R.string.untitled) }
        val position = player.currentPosition
        val live = item != null && (MediaItems.isLiveRadio(item.mediaMetadata) || MediaItems.isLiveStream(item))
        return if (!live && position >= 1_000L) {
            getString(R.string.session_restored_at, title, PositionText.format(position))
        } else {
            getString(R.string.session_restored, title)
        }
    }

    // --- Estado para as telas ------------------------------------------------

    /** Um aviso para a tela falar; [kind] diz em que categoria das Preferências, Acessibilidade ele entra. */
    private fun notice(text: String, kind: AnnounceKind = AnnounceKind.GENERAL) {
        noticeText = text
        noticeKind = kind
        noticeSequence++
        publishState()
    }

    private fun publishState() {
        // O estado muda por muitos caminhos (a sessão AutoDJ, o temporizador, a repetição); a
        // parada ao fim da faixa acompanha todos.
        syncStopAtEnd()
        val extras = Bundle().apply {
            abLoop.putState(this)
            putBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence)
            putBoolean(PlaybackCommands.EXTRA_REPEAT_STOP, stopAtEnd)
            if (radioTitle.title.isNotEmpty()) putString(PlaybackCommands.EXTRA_RADIO_TITLE, radioTitle.title)
            putBoolean(PlaybackCommands.EXTRA_AUTOPLAY_NEXT, app.settings.autoplayNext)
            putString(PlaybackCommands.EXTRA_NOTICE, noticeText)
            putInt(PlaybackCommands.EXTRA_NOTICE_SEQUENCE, noticeSequence)
            putString(PlaybackCommands.EXTRA_NOTICE_KIND, noticeKind.key)
            sleepTimer.putState(this)
            chapters.putState(this)
            localAudioTracks.putState(this)
            equalizer.putState(this)
            if (::sponsorBlock.isInitialized) sponsorBlock.putState(this)
            if (::autoDjSession.isInitialized) autoDjSession.putState(this)
        }
        session?.setSessionExtras(extras)
    }

    private companion object {
        const val SAVE_INTERVAL_MS = 10_000L
        /** Quanto o aviso de sessão restaurada espera depois de a tela se ligar ao player. */
        const val RESTORE_NOTICE_DELAY_MS = 1_500L
        /** Quanto da próxima faixa fica carregado antes de ela começar (em microssegundos). */
        const val NEXT_ITEM_PRELOAD_US = 5_000_000L
        val AUDIO_ATTRIBUTES: AudioAttributes =
            AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build()
    }
}
