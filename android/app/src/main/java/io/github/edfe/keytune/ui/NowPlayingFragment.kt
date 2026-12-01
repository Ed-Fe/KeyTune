package io.github.edfe.keytune.ui

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.InputType
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.widget.SeekBar
import androidx.core.os.bundleOf
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Bookmarks
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.databinding.FragmentNowPlayingBinding
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer
import java.text.NumberFormat

/**
 * O player, aberto pelo mini player. Na ordem em que o TalkBack passa:
 *
 * 1. o que está tocando (título, artista, álbum e lugar na fila), num bloco só, que é o
 *    título da tela e tem no menu do TalkBack os atalhos de tocar, pausar, trocar de faixa,
 *    voltar, avançar e criar um marcador;
 * 2. a barra de posição;
 * 3. Anterior, Tocar ou pausar e Próxima;
 * 4. a fila;
 * 5. Mais opções: velocidade, repetição, aleatório, pular silêncio, temporizador,
 *    equalizador, marcadores, repetição A-B e adicionar a uma playlist.
 */
class NowPlayingFragment : Fragment(R.layout.fragment_now_playing), Titled {
    private var _binding: FragmentNowPlayingBinding? = null
    private val binding get() = _binding!!
    private val main: MainActivity get() = requireActivity() as MainActivity
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private val handler = Handler(Looper.getMainLooper())
    private var userSeeking = false
    /** Com o foco do TalkBack na barra, ela não anda sozinha: senão ele leria o tempo a cada segundo. */
    private var seekFocused = false
    /** As ações do bloco do título no menu do TalkBack, e se foram montadas com "Pausar". */
    private val infoActionIds = mutableListOf<Int>()
    private var infoActionsPlaying: Boolean? = null
    /** O player em que a imagem do vídeo está ligada, e a proporção dela (largura por altura). */
    private var videoPlayer: Player? = null
    private var videoRatio = DEFAULT_VIDEO_RATIO

    override val screenTitle: String get() = getString(R.string.tab_now_playing)

    private val ticker = object : Runnable {
        override fun run() {
            main.hub.controller?.let(::updatePosition)
            handler.postDelayed(this, TICK_MS)
        }
    }

    private val playerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            update(player)
        }
    }

    private val connectionListener: (androidx.media3.session.MediaController) -> Unit = { update(it) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentNowPlayingBinding.bind(view)
        ViewCompat.setScreenReaderFocusable(binding.nowInfo, true)
        ViewCompat.setAccessibilityHeading(binding.nowInfo, true)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)

        binding.playPause.setOnClickListener { withMedia(::togglePlayPause) }
        binding.previous.setOnClickListener { withMedia { it.seekToPrevious() } }
        binding.next.setOnClickListener { withMedia { if (it.hasNextMediaItem()) it.seekToNext() else announce(getString(R.string.no_next_item)) } }
        binding.queue.setOnClickListener { main.push(QueueFragment()) }
        binding.moreOptions.setOnClickListener { withMedia(::moreOptions) }

        binding.seek.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                if (!fromUser) return
                val player = main.hub.controller ?: return
                val target = progress * 1000L
                player.seekTo(target)
                describeSeek(target, player.duration)
            }

            override fun onStartTrackingTouch(seekBar: SeekBar) {
                userSeeking = true
            }

            override fun onStopTrackingTouch(seekBar: SeekBar) {
                userSeeking = false
            }
        })

        ViewCompat.setAccessibilityDelegate(
            binding.seek,
            object : AccessibilityDelegateCompat() {
                override fun sendAccessibilityEvent(host: View, eventType: Int) {
                    when (eventType) {
                        AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED -> seekFocused = true
                        AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED -> seekFocused = false
                    }
                    super.sendAccessibilityEvent(host, eventType)
                }

                // O TalkBack ajusta a barra com estas ações; sem isso ela andaria 5% da duração
                // por vez, a partir de onde estava quando recebeu o foco.
                override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
                    val player = main.hub.controller
                    if (player == null || !host.isEnabled) return super.performAccessibilityAction(host, action, args)
                    val target = when (action) {
                        AccessibilityNodeInfoCompat.ACTION_SCROLL_FORWARD -> player.currentPosition + seekStepMs()
                        AccessibilityNodeInfoCompat.ACTION_SCROLL_BACKWARD -> player.currentPosition - seekStepMs()
                        android.R.id.accessibilityActionSetProgress -> {
                            val value = args?.getFloat(AccessibilityNodeInfoCompat.ACTION_ARGUMENT_PROGRESS_VALUE)
                                ?: return false
                            (value * 1000).toLong()
                        }
                        else -> return super.performAccessibilityAction(host, action, args)
                    }
                    seekFromBar(player, target)
                    return true
                }
            },
        )

        // A imagem ocupa a largura da tela, na proporção do vídeo.
        binding.nowInfo.addOnLayoutChangeListener { _, left, _, right, _, oldLeft, _, oldRight, _ ->
            if (right - left != oldRight - oldLeft) binding.video.post { sizeVideo() }
        }

        main.hub.addPlayerListener(playerListener)
        main.hub.addConnectionListener(connectionListener)
        if (main.hub.controller == null) showEmpty()
    }

    override fun onDestroyView() {
        handler.removeCallbacks(ticker)
        unbindVideo()
        main.hub.removePlayerListener(playerListener)
        main.hub.removeConnectionListener(connectionListener)
        _binding = null
        super.onDestroyView()
    }

    override fun onResume() {
        super.onResume()
        if (!isHidden) startTicker()
    }

    override fun onPause() {
        handler.removeCallbacks(ticker)
        super.onPause()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (hidden) {
            handler.removeCallbacks(ticker)
        } else {
            startTicker()
            // O passo pode ter mudado nos ajustes: as ações do TalkBack dizem de quanto é.
            infoActionsPlaying = null
            main.hub.controller?.let(::update)
        }
    }

    private fun startTicker() {
        handler.removeCallbacks(ticker)
        handler.post(ticker)
    }

    /** Como [withPlayer], mas avisa quando não há nada na fila. */
    private fun withMedia(block: (Player) -> Unit) {
        withPlayer { player ->
            if (player.mediaItemCount == 0) announce(getString(R.string.nothing_playing)) else block(player)
        }
    }

    private fun showEmpty() {
        unbindVideo()
        binding.nowTitle.text = getString(R.string.nothing_playing)
        binding.nowDetail.isVisible = false
        binding.nowQueuePlace.isVisible = false
        binding.nowPosition.text = ""
        setControlsEnabled(false)
        setInfoActions(null)
    }

    private fun setControlsEnabled(enabled: Boolean) {
        listOf(
            binding.seek, binding.previous, binding.playPause, binding.next, binding.queue, binding.moreOptions,
        ).forEach { it.isEnabled = enabled }
    }

    private fun update(player: Player) {
        if (_binding == null) return
        if (player.mediaItemCount == 0) {
            showEmpty()
            return
        }
        setControlsEnabled(true)
        val metadata = player.mediaMetadata
        binding.nowTitle.text = MediaItems.label(metadata).ifEmpty { getString(R.string.untitled) }
        val detail = listOfNotNull(metadata.artist, metadata.albumTitle).joinToString(", ")
        binding.nowDetail.text = detail
        binding.nowDetail.isVisible = detail.isNotEmpty()
        binding.nowQueuePlace.text = getString(R.string.now_in_queue, player.currentMediaItemIndex + 1, player.mediaItemCount)
        binding.nowQueuePlace.isVisible = player.mediaItemCount > 1
        binding.playPause.text = getString(if (player.wantsToPlay) R.string.pause else R.string.play)
        setInfoActions(player.wantsToPlay)
        val live = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(metadata)
        binding.seek.isEnabled = !live && player.isCurrentMediaItemSeekable
        binding.seek.keyProgressIncrement = app.settings.seekStepSeconds
        binding.queue.text = getString(R.string.queue_button, player.currentMediaItemIndex + 1, player.mediaItemCount)
        updateVideo(player)
        updatePosition(player)
    }

    /**
     * Mostra a imagem quando "Mostrar o vídeo" está ligado e o item tem imagem (um vídeo da
     * biblioteca ou do KeyTube). Músicas e rádios não mostram nada, como antes.
     */
    private fun updateVideo(player: Player) {
        val show = app.settings.showVideo && player.currentTracks.isTypeSelected(C.TRACK_TYPE_VIDEO)
        if (!show) {
            unbindVideo()
            return
        }
        if (videoPlayer !== player) {
            unbindVideo()
            player.setVideoTextureView(binding.video)
            videoPlayer = player
        }
        binding.video.isVisible = true
        val ratio = ratioOf(player.videoSize)
        if (ratio != videoRatio || binding.video.layoutParams.height <= 0) {
            videoRatio = ratio
            sizeVideo()
        }
    }

    private fun unbindVideo() {
        val binding = _binding ?: return
        videoPlayer?.clearVideoTextureView(binding.video)
        videoPlayer = null
        binding.video.isVisible = false
    }

    private fun ratioOf(size: VideoSize): Float =
        if (size.width > 0 && size.height > 0) size.width * size.pixelWidthHeightRatio / size.height else DEFAULT_VIDEO_RATIO

    private fun sizeVideo() {
        val binding = _binding ?: return
        val width = binding.nowInfo.width
        if (width <= 0) return
        val height = (width / videoRatio).toInt().coerceAtLeast(1)
        val params = binding.video.layoutParams
        if (params.height != height) {
            params.height = height
            binding.video.layoutParams = params
        }
    }

    private fun updatePosition(player: Player) {
        if (_binding == null || player.mediaItemCount == 0) return
        val duration = player.duration
        val position = player.currentPosition.coerceAtLeast(0)
        val live = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)
        val text = when {
            live -> getString(R.string.live)
            duration == C.TIME_UNSET -> PositionText.format(position)
            else -> getString(R.string.position_text, PositionText.format(position), PositionText.format(duration))
        }
        binding.nowPosition.text = text
        if (seekFocused) return
        if (!userSeeking) {
            val max = if (duration == C.TIME_UNSET || live) 0 else (duration / 1000).toInt()
            if (binding.seek.max != max) binding.seek.max = max
            binding.seek.progress = (position / 1000).toInt().coerceAtMost(max)
        }
        ViewCompat.setStateDescription(binding.seek, text)
    }

    private fun seekFromBar(player: Player, wantedMs: Long) {
        val duration = player.duration
        var target = wantedMs.coerceAtLeast(0)
        if (duration != C.TIME_UNSET) target = target.coerceAtMost((duration - 1).coerceAtLeast(0))
        player.seekTo(target)
        binding.seek.progress = (target / 1000).toInt().coerceAtMost(binding.seek.max)
        describeSeek(target, duration)
    }

    private fun describeSeek(target: Long, duration: Long) {
        val text = if (duration == C.TIME_UNSET) PositionText.format(target)
        else getString(R.string.position_text, PositionText.format(target), PositionText.format(duration))
        ViewCompat.setStateDescription(binding.seek, text)
        binding.nowPosition.text = text
    }

    private fun seekStepMs(): Long = app.settings.seekStepSeconds * 1000L

    /**
     * No bloco do título, o menu de ações do TalkBack toca, pausa e troca de faixa sem
     * precisar ir até os botões. As ações só são refeitas quando o Tocar vira Pausar.
     */
    private fun setInfoActions(playing: Boolean?) {
        if (infoActionsPlaying == playing && (playing == null || infoActionIds.isNotEmpty())) return
        infoActionsPlaying = playing
        infoActionIds.forEach { ViewCompat.removeAccessibilityAction(binding.nowInfo, it) }
        infoActionIds.clear()
        if (playing == null) return
        fun add(label: String, block: (Player) -> Unit) {
            infoActionIds += ViewCompat.addAccessibilityAction(binding.nowInfo, label) { _, _ ->
                withMedia(block)
                true
            }
        }
        add(getString(if (playing) R.string.pause else R.string.play), ::togglePlayPause)
        add(getString(R.string.next)) { if (it.hasNextMediaItem()) it.seekToNext() else announce(getString(R.string.no_next_item)) }
        add(getString(R.string.previous)) { it.seekToPrevious() }
        add(getString(R.string.rewind_step_description, app.settings.seekStepSeconds)) { seekBy(it, -seekStepMs()) }
        add(getString(R.string.forward_step_description, app.settings.seekStepSeconds)) { seekBy(it, seekStepMs()) }
        add(getString(R.string.bookmark_new_here), ::addBookmark)
    }

    private fun seekBy(player: Player, deltaMs: Long) {
        val duration = player.duration
        var target = (player.currentPosition + deltaMs).coerceAtLeast(0)
        if (duration != C.TIME_UNSET) target = target.coerceAtMost((duration - 1).coerceAtLeast(0))
        player.seekTo(target)
        announce(PositionText.format(target))
    }

    // --- Mais opções -----------------------------------------------------------

    /**
     * Os ajustes do que está tocando, numa lista só; cada linha já diz o valor de agora
     * ("Velocidade: 1x"). Marcadores e repetição A-B abrem a sua própria lista.
     */
    private fun moreOptions(player: Player) {
        val live = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)
        val state = main.hub.state
        val skip = state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence)
        val options = mutableListOf<Pair<String, () -> Unit>>()
        options += getString(R.string.speed_button, speedText(player.playbackParameters.speed)) to { withMedia(::chooseSpeed) }
        options += getString(R.string.repeat_button, repeatText(player.repeatMode)) to { withMedia(::chooseRepeat) }
        options += getString(if (player.shuffleModeEnabled) R.string.shuffle_option_on else R.string.shuffle_option_off) to {
            withMedia { setShuffle(it, !it.shuffleModeEnabled) }
        }
        options += getString(if (skip) R.string.skip_silence_option_on else R.string.skip_silence_option_off) to {
            sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to !skip), onMessage = ::announce)
        }
        options += getString(R.string.sleep_button, sleepText(state)) to { chooseSleepTimer() }
        options += getString(R.string.equalizer_button, equalizerText()) to { main.openEqualizer() }
        // A sessão AutoDJ ("Tocar com AutoDJ" numa playlist), enquanto ela está ativa.
        if (state.getBundle(PlaybackCommands.EXTRA_AUTODJ_SESSION) != null) {
            options += getString(R.string.autodj_session_open) to {
                if (main.visibleFragment() !is AutoDjSessionFragment) main.push(AutoDjSessionFragment())
            }
        }
        if (!live) {
            val count = app.bookmarks.bookmarksFor(mediaKey(player)).size
            options += getString(R.string.bookmarks_option, count) to { withMedia(::bookmarkOptions) }
            options += getString(R.string.ab_option, abStateText(state)) to { abOptions(state) }
            options += getString(R.string.chapters_title) to { main.push(ChaptersFragment()) }
            // O menu SponsorBlock do Windows, nos vídeos do YouTube.
            if (SponsorBlockActions.available(main, state)) options += getString(R.string.sb_title) to { SponsorBlockActions.showMenu(main) }
        }
        // Os detalhes e a transcrição de um vídeo do YouTube, como no Windows.
        options += YouTubeVideoActions.playerOptions(main, player.currentMediaItem)
        player.currentMediaItem?.let(TrackActions::entryOf)?.let { entry ->
            options += getString(R.string.add_to_playlist) to { PlaylistPicker.add(this, listOf(entry)) }
        }
        // Os comentários e, numa live, o chat ao vivo do vídeo que está tocando.
        player.currentMediaItem?.let { item ->
            val videoId = KeyTubeAccountActions.videoIdOf(item) ?: return@let
            val name = MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }
            options += getString(R.string.comments_open) to { CommentsFragment.openVideo(main, videoId, name) }
            if (player.isCurrentMediaItemLive || MediaItems.isLiveStream(item)) {
                options += getString(R.string.live_chat_open) to { LiveChatFragment.open(main, videoId, name) }
            }
        }
        // A letra (sincronizada, quando há) e as tags do arquivo, como no Windows.
        options += getString(R.string.lyrics_title) to { if (main.visibleFragment() !is LyricsFragment) main.push(LyricsFragment()) }
        player.currentMediaItem?.let(TagEditorFragment::targetOf)?.let { target ->
            options += getString(R.string.tags_edit) to { TagEditorFragment.open(main, listOf(target)) }
        }
        player.currentMediaItem?.let { item ->
            options += getString(R.string.track_info) to { TrackActions.showInfo(this, item, player.duration.takeIf { it != C.TIME_UNSET }) }
        }
        // As preferências de reprodução (crossfade, passo de busca, retomada) a partir do player.
        options += getString(R.string.prefs_playback_open) to { main.push(PreferencesFragment.newInstance(PreferencesFragment.PLAYBACK)) }
        Dialogs.choose(requireContext(), getString(R.string.more_options), options.map { it.first }) { which ->
            options.getOrNull(which)?.second?.invoke()
        }
    }

    private fun setShuffle(player: Player, enabled: Boolean) {
        player.shuffleModeEnabled = enabled
        announce(getString(if (enabled) R.string.shuffle_option_on else R.string.shuffle_option_off), AnnounceKind.MODES)
    }

    private fun speedText(speed: Float): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 2
        return format.format(speed.toDouble()) + "x"
    }

    private fun chooseSpeed(player: Player) {
        val current = player.playbackParameters.speed
        val labels = SPEEDS.map(::speedText)
        val checked = SPEEDS.indexOfFirst { kotlin.math.abs(it - current) < 0.01f }
        Dialogs.choose(requireContext(), getString(R.string.speed_title), labels, checked.coerceAtLeast(0)) { which ->
            val speed = SPEEDS[which]
            withPlayer { it.playbackParameters = it.playbackParameters.withSpeed(speed) }
            announce(getString(R.string.speed_button, speedText(speed)), AnnounceKind.SPEED)
        }
    }

    private fun repeatText(mode: Int): String = getString(
        when (mode) {
            Player.REPEAT_MODE_ONE -> R.string.repeat_one
            Player.REPEAT_MODE_ALL -> R.string.repeat_all
            else -> R.string.repeat_off
        },
    )

    private fun chooseRepeat(player: Player) {
        val labels = REPEAT_MODES.map(::repeatText)
        Dialogs.choose(requireContext(), getString(R.string.repeat_title), labels, REPEAT_MODES.indexOf(player.repeatMode)) { which ->
            val mode = REPEAT_MODES[which]
            withPlayer { it.repeatMode = mode }
            announce(getString(R.string.repeat_button, repeatText(mode)), AnnounceKind.MODES)
        }
    }

    // --- Temporizador ---------------------------------------------------------

    private fun sleepText(state: Bundle): String {
        val endAt = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1)
        val endOfItem = state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        return when {
            endOfItem -> getString(R.string.sleep_button_end_of_item)
            endAt > 0 -> {
                // Arredonda para cima: com 4 minutos e meio, ainda "faltam 5 minutos".
                val leftMs = (endAt - SystemClock.elapsedRealtime()).coerceAtLeast(0)
                val minutes = ((leftMs + SleepTimer.ONE_MINUTE_MS - 1) / SleepTimer.ONE_MINUTE_MS).toInt().coerceAtLeast(1)
                if (minutes == 1) getString(R.string.sleep_button_left_one) else getString(R.string.sleep_button_left_many, minutes)
            }
            else -> getString(R.string.sleep_button_off)
        }
    }

    private fun chooseSleepTimer() {
        val state = main.hub.state
        val active = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1) > 0 ||
            state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        val labels = SLEEP_MINUTES.map { getString(R.string.sleep_minutes, it) }.toMutableList()
        labels += getString(R.string.sleep_option_end_of_item)
        labels += getString(R.string.sleep_option_custom)
        if (active) labels += getString(R.string.sleep_option_cancel)
        Dialogs.choose(requireContext(), getString(R.string.sleep_title), labels) { which ->
            when {
                which < SLEEP_MINUTES.size -> setSleepTimer(SLEEP_MINUTES[which])
                which == SLEEP_MINUTES.size -> setSleepTimer(0)
                which == SLEEP_MINUTES.size + 1 -> askSleepMinutes()
                else -> sendCommand(PlaybackCommands.SLEEP_CANCEL, onMessage = ::announce)
            }
        }
    }

    private fun askSleepMinutes() {
        Dialogs.askText(
            requireContext(),
            getString(R.string.sleep_title),
            getString(R.string.sleep_custom_label),
            inputType = InputType.TYPE_CLASS_NUMBER,
        ) { text ->
            val minutes = text.toIntOrNull()
            if (minutes == null || minutes !in 1..SleepTimer.MAX_MINUTES) {
                announce(getString(R.string.sleep_custom_invalid))
            } else {
                setSleepTimer(minutes)
            }
        }
    }

    /** [minutes] igual a 0 pausa ao fim da faixa atual. */
    private fun setSleepTimer(minutes: Int) {
        sendCommand(PlaybackCommands.SLEEP_SET, bundleOf(PlaybackCommands.ARG_MINUTES to minutes), onMessage = ::announce)
    }

    // --- Equalizador ----------------------------------------------------------

    private fun equalizerText(): String {
        val settings = app.settings
        return if (settings.equalizerEnabled) EqualizerFragment.presetName(requireContext(), app.equalizerPresets.resolve(settings.equalizerPresetId))
        else getString(R.string.equalizer_button_off)
    }

    // --- Marcadores -----------------------------------------------------------

    private fun mediaKey(player: Player): String? = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }

    private fun bookmarkOptions(player: Player) {
        val count = app.bookmarks.bookmarksFor(mediaKey(player)).size
        val labels = listOf(
            getString(R.string.bookmark_new_here),
            getString(R.string.bookmark_previous),
            getString(R.string.bookmark_next),
            getString(R.string.bookmarks_button, count),
        )
        Dialogs.choose(requireContext(), getString(R.string.bookmarks_title), labels) { which ->
            when (which) {
                0 -> withMedia(::addBookmark)
                1 -> withMedia { jumpToBookmark(it, forward = false) }
                2 -> withMedia { jumpToBookmark(it, forward = true) }
                else -> main.push(BookmarksFragment())
            }
        }
    }

    private fun addBookmark(player: Player) {
        val key = mediaKey(player) ?: return
        if (player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)) {
            announce(getString(R.string.bookmark_live))
            return
        }
        val (bookmark, created) = app.bookmarks.add(key, player.currentPosition, label = MediaItems.label(player.mediaMetadata))
        val position = PositionText.format(bookmark.positionMs)
        announce(getString(if (created) R.string.bookmark_created else R.string.bookmark_exists, position))
    }

    private fun jumpToBookmark(player: Player, forward: Boolean) {
        val bookmarks = app.bookmarks.bookmarksFor(mediaKey(player))
        if (bookmarks.isEmpty()) {
            announce(getString(R.string.bookmarks_none))
            return
        }
        val target = if (forward) Bookmarks.next(bookmarks, player.currentPosition) else Bookmarks.previous(bookmarks, player.currentPosition)
        if (target == null) {
            announce(getString(if (forward) R.string.bookmark_none_after else R.string.bookmark_none_before))
            return
        }
        player.seekTo(target.positionMs)
        announce(BookmarksFragment.describe(requireContext(), bookmarks, target))
    }

    // --- Repetição A-B --------------------------------------------------------

    private fun abStateText(state: Bundle): String {
        val start = state.getLong(PlaybackCommands.EXTRA_AB_START, -1)
        val end = state.getLong(PlaybackCommands.EXTRA_AB_END, -1)
        val pending = state.getLong(PlaybackCommands.EXTRA_AB_PENDING, -1)
        return when {
            start >= 0 && end >= 0 -> getString(R.string.ab_looping, PositionText.format(start), PositionText.format(end))
            pending >= 0 -> getString(R.string.ab_state_pending, PositionText.format(pending))
            else -> getString(R.string.ab_state_off)
        }
    }

    /** O primeiro item marca o início, depois o fim, e com o trecho repetindo, desliga. */
    private fun abOptions(state: Bundle) {
        val looping = state.getLong(PlaybackCommands.EXTRA_AB_START, -1) >= 0 && state.getLong(PlaybackCommands.EXTRA_AB_END, -1) >= 0
        val pending = state.getLong(PlaybackCommands.EXTRA_AB_PENDING, -1) >= 0
        val press = getString(
            when {
                looping -> R.string.ab_button_off
                pending -> R.string.ab_button_end
                else -> R.string.ab_button_start
            },
        )
        val labels = listOf(press, getString(R.string.ab_between_bookmarks))
        Dialogs.choose(requireContext(), abStateText(state), labels) { which ->
            val action = if (which == 0) PlaybackCommands.AB_PRESS else PlaybackCommands.AB_BOOKMARKS
            sendCommand(action, onMessage = ::announce)
        }
    }

    private fun announce(text: String) = main.announce(text)

    private fun announce(text: String, kind: AnnounceKind) = main.announce(text, kind)

    private companion object {
        const val TICK_MS = 1_000L
        const val DEFAULT_VIDEO_RATIO = 16f / 9f
        val SLEEP_MINUTES = listOf(5, 10, 15, 30, 45, 60, 90, 120)
        val SPEEDS = listOf(0.5f, 0.75f, 0.9f, 1f, 1.1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f)
        val REPEAT_MODES = listOf(Player.REPEAT_MODE_OFF, Player.REPEAT_MODE_ALL, Player.REPEAT_MODE_ONE)
    }
}
