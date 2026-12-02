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
import androidx.media3.common.FlagSet
import androidx.media3.common.ForwardingPlayer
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
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.exoplayer.PlayerMessage
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.extractor.metadata.icy.IcyInfo
import androidx.media3.extractor.metadata.id3.InternalFrame
import androidx.media3.extractor.metadata.id3.TextInformationFrame
import androidx.media3.extractor.metadata.vorbis.VorbisComment
import androidx.media3.session.DefaultMediaNotificationProvider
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
import io.github.edfe.keytune.core.AbLoopState
import io.github.edfe.keytune.core.AbRange
import io.github.edfe.keytune.core.AbRepeat
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.LiveReconnect
import io.github.edfe.keytune.core.PlaybackModes
import io.github.edfe.keytune.core.PlaylistResume
import io.github.edfe.keytune.core.PlaylistResumePoint
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.RadioStreamTitle
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.ResumePolicy
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeStreams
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
    private val app: KeyTuneApp get() = application as KeyTuneApp
    private val handler = Handler(Looper.getMainLooper())

    private val abLoop = AbLoopState()
    private var abMessage: PlayerMessage? = null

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
    /** A música que a rádio atual diz que está tocando (o título ICY, já limpo), ou vazio. */
    private var radioTitle = ""
    /** As tentativas de reconectar a transmissão ao vivo que caiu, como no Windows. */
    private var reconnectAttempts = 0
    private var reconnectMediaId: String? = null
    private val reconnect = Runnable { reconnectLive() }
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
    private lateinit var subtitleReader: SubtitleReader
    /** Procura as legendas ao lado dos vídeos fora da linha principal. */
    private val subtitleSearch = MoreExecutors.listeningDecorator(Executors.newSingleThreadExecutor())
    private lateinit var announcer: TrackAnnouncer
    private var announcedMediaId: String? = null
    private lateinit var dataSources: ResolvingDataSource.Factory
    /** As do segundo player do crossfade: os vídeos do KeyTube vêm só com o áudio. */
    private lateinit var audioDataSources: ResolvingDataSource.Factory
    /** O vídeo do KeyTube que já ganhou um link novo depois de um erro, para não tentar sem parar. */
    private var retriedVideoId: String? = null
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
        // Os links do YouTube viram o endereço do áudio só na hora de tocar (KeyTubeStreams).
        dataSources = ResolvingDataSource.Factory(DefaultDataSource.Factory(this), KeyTubeStreams.resolver)
        audioDataSources = ResolvingDataSource.Factory(DefaultDataSource.Factory(this), KeyTubeStreams.audioResolver)
        KeyTubeStreams.wantsVideo = { videoId -> settings.showVideo && videoId in queuedVideos }
        player = ExoPlayer.Builder(this, EffectsRenderersFactory(this))
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSources))
            .setAudioAttributes(AUDIO_ATTRIBUTES, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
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
            player,
            handler,
            settings,
            newPlayer = ::newCrossfadePlayer,
            allowed = { !isLive() && !abLoop.isLooping && abLoop.pendingStartMs == null },
            finished = { item ->
                app.resume.remove(item.mediaId)
                markEpisodeFinished(item)
            },
            autoDj = autoDj,
            mixChanged = ::applySkipSilence,
        )
        shortFade = ShortFade(player, handler)
        sponsorBlock = SponsorBlockTracker(
            this,
            player,
            handler,
            settings,
            crossfading = { crossfader.isActive },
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
        sessionPlayer = SeekStepPlayer(player)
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
                PlaybackCommands.AB_PRESS -> pressAb()
                PlaybackCommands.AB_BOOKMARKS -> loopBetweenBookmarks()
                PlaybackCommands.AB_CLEAR -> clearAb(announce = true)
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
            retriedVideoId = null
            cancelReconnect()
            pendingRestoreNotice = null
            clearRadioTitle()
            chapters.onItemChanged(mediaItem)
            history.onItemChanged()
            youTubeHistory.onItemChanged(mediaItem)
            sponsorBlock.onItemChanged(mediaItem)
            relatedAutoplay.onItemChanged()
            subtitleReader.onItemChanged()
            onPlaylistMaybeChanged()
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && !inAutoDjSession()) applyNewListModes()
            rememberPlaylistPoint(mediaItem, player.currentMediaItemIndex, player.currentPosition, force = true)
            clearAb(announce = false)
            applySkipSilence()
            announceTrack(mediaItem, reason)
            if (mediaItem == null || reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT) return
            if (!app.settings.resumeLongMedia) return
            // Na mistura do crossfade ou do AutoDJ, a próxima já entra no ponto planejado.
            if (crossfader.isActive) return
            val saved = app.resume.get(mediaItem.mediaId) ?: return
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && player.currentPosition > 1_000) return
            val target = ResumePolicy.resumePosition(saved)
            player.seekTo(target)
            notice(getString(R.string.notice_resumed, PositionText.format(target)), AnnounceKind.PLAYBACK)
        }

        override fun onPlayerError(error: PlaybackException) {
            val item = player.currentMediaItem
            val videoId = item?.let { YouTubeLinks.videoId(it.mediaId) }
            // Um link de playlist que se revelou ao vivo: toca de novo como lista HLS.
            if (item != null && videoId != null && KeyTubeStreams.isLive(videoId) &&
                item.localConfiguration?.mimeType != MimeTypes.APPLICATION_M3U8
            ) {
                player.replaceMediaItem(player.currentMediaItemIndex, MediaItems.asLive(item))
                player.prepare()
                return
            }
            // O endereço do áudio do YouTube vence; um 403 pede um endereço novo, uma vez.
            if (videoId != null && videoId != retriedVideoId &&
                error.errorCode == PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS
            ) {
                retriedVideoId = videoId
                KeyTubeStreams.invalidate(videoId)
                player.prepare()
                return
            }
            // Uma rádio ou live que caiu por erro de rede volta sozinha, três vezes, como no Windows.
            if (item != null && isLiveItem(item) && LiveReconnect.isRecoverable(error.errorCode) && scheduleReconnect(item)) return
            val title = item?.let { MediaItems.label(it.mediaMetadata) }.orEmpty().ifEmpty { getString(R.string.untitled) }
            val message = if (videoId != null) {
                KeyTubeException.message(this@PlaybackService, error)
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
            equalizer.setReplayGain(replayGainOf(tracks))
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
            if (isPlaying) reconnectAttempts = 0
            chapters.onIsPlayingChanged(isPlaying)
            history.onIsPlayingChanged(isPlaying)
            youTubeHistory.onIsPlayingChanged(isPlaying)
            sponsorBlock.onIsPlayingChanged(isPlaying)
            handler.removeCallbacks(saveRunnable)
            if (isPlaying) handler.postDelayed(saveRunnable, SAVE_INTERVAL_MS) else rememberCurrentPosition()
        }

        override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
            applySkipSilence()
            // A mudança chega às telas e à notificação sem a música da rádio; ela volta logo depois.
            if (radioTitle.isNotEmpty()) postSessionMetadata()
        }

        override fun onMetadata(metadata: Metadata) {
            for (index in 0 until metadata.length()) {
                val icy = metadata.get(index) as? IcyInfo ?: continue
                onRadioTitle(icy.title)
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
     * O segundo player do crossfade: o mesmo jeito de abrir as mídias (mas só o áudio dos vídeos), a mesma sessão de áudio
     * (o equalizador vale para ele também) e sem foco de áudio próprio, para não pausar o principal.
     */
    private fun newCrossfadePlayer(): ExoPlayer = ExoPlayer.Builder(this, EffectsRenderersFactory(this))
        .setMediaSourceFactory(DefaultMediaSourceFactory(audioDataSources))
        .setAudioAttributes(AUDIO_ATTRIBUTES, /* handleAudioFocus = */ false)
        .setWakeMode(C.WAKE_MODE_NETWORK)
        // Ele só toca o fim da faixa por alguns segundos: fica pronto com pouco buffer.
        .setLoadControl(
            DefaultLoadControl.Builder()
                .setBufferDurationsMs(
                    CROSSFADE_MIN_BUFFER_MS,
                    CROSSFADE_MAX_BUFFER_MS,
                    CROSSFADE_START_BUFFER_MS,
                    CROSSFADE_START_BUFFER_MS,
                )
                .build(),
        )
        .build()
        .also { it.audioSessionId = player.audioSessionId }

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

    // --- Repetição A-B --------------------------------------------------------

    private fun pressAb(): String {
        if (player.currentMediaItem == null || player.isCurrentMediaItemLive) return getString(R.string.ab_unavailable)
        val message = when (val result = abLoop.press(player.currentPosition)) {
            is AbLoopState.Result.StartMarked ->
                getString(R.string.ab_start_marked, PositionText.format(result.positionMs))
            is AbLoopState.Result.LoopOn -> {
                armLoop(result.range)
                getString(R.string.ab_looping, PositionText.format(result.range.startMs), PositionText.format(result.range.endMs))
            }
            AbLoopState.Result.TooShort -> getString(R.string.ab_too_short)
            AbLoopState.Result.Off -> {
                disarmLoop()
                getString(R.string.ab_off)
            }
        }
        publishState()
        return message
    }

    private fun loopBetweenBookmarks(): String {
        val item = player.currentMediaItem ?: return getString(R.string.ab_unavailable)
        val range = AbRepeat.betweenBookmarks(app.bookmarks.bookmarksFor(item.mediaId), player.currentPosition)
            ?: return getString(R.string.ab_no_bookmark_after)
        abLoop.set(range)
        armLoop(range)
        publishState()
        return getString(R.string.ab_looping, PositionText.format(range.startMs), PositionText.format(range.endMs))
    }

    private fun clearAb(announce: Boolean): String {
        val wasActive = abLoop.isLooping || abLoop.pendingStartMs != null
        abLoop.clear()
        disarmLoop()
        publishState()
        return getString(if (wasActive || announce) R.string.ab_off else R.string.ab_none)
    }

    /** Uma mensagem do player no ponto B volta ao ponto A; ela fica valendo a cada passagem. */
    private fun armLoop(range: AbRange) {
        disarmLoop()
        // A mensagem segue a faixa mesmo se a fila for reorganizada; por isso a conferência
        // é pela própria faixa, não pela posição dela na fila.
        val index = player.currentMediaItemIndex
        val item = player.currentMediaItem
        abMessage = player.createMessage { _, _ ->
            if (abLoop.range == range && player.currentMediaItem === item) player.seekTo(player.currentMediaItemIndex, range.startMs)
        }
            .setLooper(Looper.getMainLooper())
            .setPosition(index, range.endMs)
            .setDeleteAfterDelivery(false)
            .send()
        if (player.currentPosition !in range.startMs until range.endMs) player.seekTo(index, range.startMs)
    }

    private fun disarmLoop() {
        abMessage?.cancel()
        abMessage = null
    }

    // --- Modo locutor ----------------------------------------------------------

    /**
     * O nome da faixa que começou, falado pelo locutor por cima do começo. Repetir a mesma
     * faixa, ou trocar a mesma de lugar na fila (uma reconexão ao vivo), não fala de novo.
     */
    private fun announceTrack(item: MediaItem?, reason: Int) {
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
        announcer.announce(track) { player.playWhenReady && player.currentMediaItem?.mediaId == item.mediaId }
    }

    // --- Rádio: a música de agora --------------------------------------------

    /**
     * O stream da rádio mudou de título (ICY): como no Windows, o nome da estação continua o
     * mesmo e a música aparece ao lado dele, na notificação e no anúncio de status (S).
     */
    private fun onRadioTitle(raw: String?) {
        val item = player.currentMediaItem ?: return
        if (!MediaItems.isLiveRadio(item.mediaMetadata)) return
        val station = stationName(item)
        val title = RadioStreamTitle.clean(raw, item.localConfiguration?.uri?.toString() ?: item.mediaId, station)
        if (title == radioTitle) return
        radioTitle = title
        postSessionMetadata()
        if (title.isEmpty()) {
            publishState()
            return
        }
        if (app.settings.announcerEnabled) {
            // Com o locutor, a música da rádio é falada por ele, como a troca de faixa.
            AnnouncerPhrases.trackOf(null, null, title)?.let { track ->
                announcer.announce(track) { player.playWhenReady && player.currentMediaItem?.mediaId == item.mediaId }
            }
            publishState()
        } else {
            notice(getString(R.string.radio_now_playing, station, title), AnnounceKind.TRACK)
        }
    }

    private fun stationName(item: MediaItem): String =
        (item.mediaMetadata.station ?: item.mediaMetadata.title ?: item.mediaMetadata.displayTitle)?.toString().orEmpty()

    private fun clearRadioTitle() {
        if (radioTitle.isEmpty()) return
        radioTitle = ""
        postSessionMetadata()
    }

    /** Depois dos avisos do player, a sessão (telas, notificação, relógio) recebe o que ela mostra agora. */
    private fun postSessionMetadata() {
        handler.removeCallbacks(refreshSessionMetadata)
        handler.post(refreshSessionMetadata)
    }

    // --- Reconexão ao vivo ----------------------------------------------------

    private fun isLiveItem(item: MediaItem): Boolean =
        MediaItems.isLiveRadio(item.mediaMetadata) || MediaItems.isLiveStream(item) || player.isCurrentMediaItemLive

    /** Marca a próxima tentativa; `false` quando as três já foram (o erro é anunciado como sempre). */
    private fun scheduleReconnect(item: MediaItem): Boolean {
        val delay = LiveReconnect.delayFor(reconnectAttempts) ?: return false
        if (reconnectAttempts == 0) notice(getString(R.string.live_reconnecting), AnnounceKind.PLAYBACK)
        reconnectAttempts++
        reconnectMediaId = item.mediaId
        handler.removeCallbacks(reconnect)
        handler.postDelayed(reconnect, delay)
        return true
    }

    private fun reconnectLive() {
        val item = player.currentMediaItem ?: return
        // Outra mídia, ou a pessoa já tocou de novo: a tentativa não vale mais.
        if (item.mediaId != reconnectMediaId || player.playerError == null) return
        // A lista de uma live do YouTube vence: pede uma nova, como o Windows resolve a transmissão de novo.
        YouTubeLinks.videoId(item.mediaId)?.let(KeyTubeStreams::invalidate)
        if (MediaItems.isLiveStream(item) || player.isCurrentMediaItemLive) player.seekToDefaultPosition()
        player.prepare()
    }

    private fun cancelReconnect() {
        handler.removeCallbacks(reconnect)
        reconnectAttempts = 0
        reconnectMediaId = null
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
            abLoop.range?.let {
                putLong(PlaybackCommands.EXTRA_AB_START, it.startMs)
                putLong(PlaybackCommands.EXTRA_AB_END, it.endMs)
            }
            abLoop.pendingStartMs?.let { putLong(PlaybackCommands.EXTRA_AB_PENDING, it) }
            putBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence)
            putBoolean(PlaybackCommands.EXTRA_REPEAT_STOP, stopAtEnd)
            if (radioTitle.isNotEmpty()) putString(PlaybackCommands.EXTRA_RADIO_TITLE, radioTitle)
            putBoolean(PlaybackCommands.EXTRA_AUTOPLAY_NEXT, app.settings.autoplayNext)
            putString(PlaybackCommands.EXTRA_NOTICE, noticeText)
            putInt(PlaybackCommands.EXTRA_NOTICE_SEQUENCE, noticeSequence)
            putString(PlaybackCommands.EXTRA_NOTICE_KIND, noticeKind.key)
            sleepTimer.putState(this)
            chapters.putState(this)
            equalizer.putState(this)
            if (::sponsorBlock.isInitialized) sponsorBlock.putState(this)
            if (::autoDjSession.isInitialized) autoDjSession.putState(this)
        }
        session?.setSessionExtras(extras)
    }

    /**
     * Na notificação, o nome do arquivo entra quando a mídia não tem título nas tags;
     * sem isso, uma faixa sem tags apareceria sem nome.
     */
    private class TitleFallbackNotificationProvider(service: MediaSessionService) : DefaultMediaNotificationProvider(service) {
        override fun getNotificationContentTitle(metadata: MediaMetadata): CharSequence? =
            metadata.title ?: metadata.displayTitle ?: metadata.station
    }

    /**
     * O player que a sessão mostra às telas, fones, relógio, carro e tela de bloqueio: avançar
     * e voltar usam o passo das configurações na hora, mesmo depois que ele muda; pausar e
     * parar passam pelo fade curto; e trocar de faixa pelos controles passa pelo crossfade,
     * quando ele vale também para a troca manual.
     */
    private inner class SeekStepPlayer(private val exo: ExoPlayer) : ForwardingPlayer(exo) {
        private val stepMs: Long get() = app.settings.seekStepSeconds * 1000L
        /** Quem ouve este player (a sessão), para receber a música da rádio quando ela muda. */
        private val metadataListeners = mutableListOf<Player.Listener>()

        override fun addListener(listener: Player.Listener) {
            super.addListener(listener)
            metadataListeners += listener
        }

        override fun removeListener(listener: Player.Listener) {
            super.removeListener(listener)
            metadataListeners -= listener
        }

        /** Numa rádio, a música que o stream anuncia entra na linha do artista; o título continua a estação. */
        override fun getMediaMetadata(): MediaMetadata {
            val metadata = super.getMediaMetadata()
            if (radioTitle.isEmpty()) return metadata
            val radio = MediaItems.isLiveRadio(metadata) || (exo.currentMediaItem?.mediaMetadata?.let(MediaItems::isLiveRadio) ?: false)
            return if (radio) metadata.buildUpon().setArtist(radioTitle).build() else metadata
        }

        /** Avisa a sessão de que [getMediaMetadata] mudou sem o player perceber (a música da rádio). */
        fun refreshMetadata() {
            val metadata = mediaMetadata
            val events = Player.Events(FlagSet.Builder().add(Player.EVENT_MEDIA_METADATA_CHANGED).build())
            metadataListeners.toList().forEach { listener ->
                listener.onMediaMetadataChanged(metadata)
                listener.onEvents(this, events)
            }
        }

        override fun play() {
            shortFade.cancel()
            super.play()
        }

        override fun pause() {
            crossfader.settle()
            shortFade.run { exo.pause() }
        }

        override fun setPlayWhenReady(playWhenReady: Boolean) {
            if (playWhenReady) play() else pause()
        }

        override fun stop() {
            crossfader.settle()
            shortFade.run { exo.stop() }
        }

        override fun seekToNext() {
            if (exo.hasNextMediaItem()) crossfader.change { exo.seekToNextMediaItem() } else super.seekToNext()
        }

        override fun seekToNextMediaItem() {
            if (exo.hasNextMediaItem()) crossfader.change { exo.seekToNextMediaItem() } else super.seekToNextMediaItem()
        }

        override fun seekToPrevious() {
            // Depois dos primeiros segundos, "anterior" volta ao começo da mesma faixa: não é troca.
            if (exo.hasPreviousMediaItem() && exo.currentPosition <= exo.maxSeekToPreviousPosition) {
                crossfader.change { exo.seekToPreviousMediaItem() }
            } else {
                super.seekToPrevious()
            }
        }

        override fun seekToPreviousMediaItem() {
            if (exo.hasPreviousMediaItem()) crossfader.change { exo.seekToPreviousMediaItem() } else super.seekToPreviousMediaItem()
        }

        override fun seekToDefaultPosition(mediaItemIndex: Int) {
            if (mediaItemIndex != exo.currentMediaItemIndex) {
                crossfader.change { exo.seekToDefaultPosition(mediaItemIndex) }
            } else {
                super.seekToDefaultPosition(mediaItemIndex)
            }
        }

        override fun seekTo(mediaItemIndex: Int, positionMs: Long) {
            if (mediaItemIndex != exo.currentMediaItemIndex) {
                crossfader.change { exo.seekTo(mediaItemIndex, positionMs) }
            } else {
                super.seekTo(mediaItemIndex, positionMs)
            }
        }

        override fun getSeekBackIncrement(): Long = stepMs

        override fun getSeekForwardIncrement(): Long = stepMs

        override fun seekBack() = seekByStep(-stepMs)

        override fun seekForward() = seekByStep(stepMs)

        private fun seekByStep(deltaMs: Long) {
            if (!isCurrentMediaItemSeekable) return
            var target = (currentPosition + deltaMs).coerceAtLeast(0)
            val length = duration
            if (length != C.TIME_UNSET) target = target.coerceAtMost(length)
            seekTo(target)
        }
    }

    private companion object {
        const val SAVE_INTERVAL_MS = 10_000L
        /** Quanto o aviso de sessão restaurada espera depois de a tela se ligar ao player. */
        const val RESTORE_NOTICE_DELAY_MS = 1_500L
        /** Quanto da próxima faixa fica carregado antes de ela começar (em microssegundos). */
        const val NEXT_ITEM_PRELOAD_US = 5_000_000L
        /** O buffer do segundo player do crossfade: pronto com meio segundo, no máximo 15. */
        const val CROSSFADE_MIN_BUFFER_MS = 2_000
        const val CROSSFADE_MAX_BUFFER_MS = 15_000
        const val CROSSFADE_START_BUFFER_MS = 500
        val AUDIO_ATTRIBUTES: AudioAttributes =
            AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build()
    }
}
