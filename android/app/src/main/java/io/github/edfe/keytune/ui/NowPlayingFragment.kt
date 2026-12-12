package io.github.edfe.keytune.ui

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.widget.SeekBar
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.databinding.FragmentNowPlayingBinding
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.playback.MediaItems

/**
 * O player, aberto pelo mini player. Na ordem em que o TalkBack passa:
 *
 * 1. o que está tocando (título, artista, álbum e lugar na fila), num bloco só, que é o
 *    título da tela e tem no menu do TalkBack os atalhos de tocar, pausar, trocar de faixa,
 *    voltar, avançar e criar um marcador;
 * 2. a barra de posição;
 * 3. Anterior, Tocar ou pausar e Próxima;
 * 4. os atalhos do YouTube, quando é conteúdo desse serviço;
 * 5. a fila;
 * 6. Mais opções ([PlayerOptionsFragment]): os modos de reprodução e as ações da mídia atual.
 */
class NowPlayingFragment : Fragment(R.layout.fragment_now_playing), Titled {
    private var _binding: FragmentNowPlayingBinding? = null
    private val binding get() = _binding!!
    private val main: MainActivity get() = requireActivity() as MainActivity
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private val handler = Handler(Looper.getMainLooper())
    private var userSeeking = false
    private var descriptionRequest = 0
    /** Com o foco do TalkBack na barra, ela não anda sozinha: senão ele leria o tempo a cada segundo. */
    private var seekFocused = false
    /** De que mídia a barra está falando. Se a mídia ou a duração mudam, a barra muda mesmo com o foco nela. */
    private var barContent: BarContent? = null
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
        binding.nowYouTubeLike.setOnClickListener {
            withCurrentYouTube { item, _ ->
                KeyTubeAccountActions.rateCurrent(main, item, YouTubeMusicAccount.Like.LIKE)
            }
        }
        binding.nowYouTubeComments.setOnClickListener {
            withCurrentYouTube { item, videoId ->
                val title = MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }
                CommentsFragment.openVideo(main, videoId, title)
            }
        }
        binding.nowYouTubeDescription.setOnClickListener {
            withCurrentYouTube { _, videoId ->
                val request = ++descriptionRequest
                YouTubeVideoActions.showDescription(main, videoId) {
                    _binding != null && request == descriptionRequest && isResumed && !isHidden &&
                        main.visibleFragment() === this &&
                        main.hub.controller?.currentMediaItem?.let(KeyTubeAccountActions::videoIdOf) == videoId
                }
            }
        }
        binding.nowYouTubeShare.setOnClickListener {
            withCurrentYouTube { item, _ -> TrackActions.shareLink(main, item) }
        }
        binding.queue.setOnClickListener { main.push(QueueFragment()) }
        // Um toque duplo rápido não abre a tela duas vezes, uma por cima da outra.
        binding.moreOptions.setOnClickListener {
            withMedia { if (main.visibleFragment() !is PlayerOptionsFragment) main.push(PlayerOptionsFragment()) }
        }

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
            // A tela pode fechar antes deste aviso: sem a vista, não há o que medir.
            if (right - left != oldRight - oldLeft) _binding?.video?.post { sizeVideo() }
        }

        main.hub.addPlayerListener(playerListener)
        main.hub.addConnectionListener(connectionListener)
        if (main.hub.controller == null) showEmpty()
    }

    override fun onDestroyView() {
        descriptionRequest++
        handler.removeCallbacks(ticker)
        unbindVideo()
        main.hub.removePlayerListener(playerListener)
        main.hub.removeConnectionListener(connectionListener)
        // Uma barra nova começa sem foco e sem saber de que mídia falava a antiga.
        seekFocused = false
        barContent = null
        _binding = null
        super.onDestroyView()
    }

    override fun onResume() {
        super.onResume()
        if (!isHidden) {
            main.hub.controller?.let(::update)
            startTicker()
        }
    }

    override fun onPause() {
        handler.removeCallbacks(ticker)
        super.onPause()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (hidden) {
            descriptionRequest++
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

    private fun withCurrentYouTube(block: (MediaItem, String) -> Unit) {
        if (main.visibleFragment() !== this) return
        withMedia { player ->
            val item = player.currentMediaItem ?: return@withMedia
            val videoId = KeyTubeAccountActions.videoIdOf(item) ?: return@withMedia
            block(item, videoId)
        }
    }

    private fun showEmpty() {
        unbindVideo()
        binding.nowTitle.text = getString(R.string.nothing_playing)
        binding.nowDetail.isVisible = false
        binding.nowQueuePlace.isVisible = false
        binding.nowPosition.text = ""
        barContent = null
        setControlsEnabled(false)
        binding.updateYouTubeShortcuts(null, signedIn = false)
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
        binding.updateYouTubeShortcuts(player.currentMediaItem, app.keyTubeAccount.isSignedIn)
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

    /** Mostra ou esconde a imagem na hora, depois que o `Ctrl+Alt+V` trocou o "Mostrar o vídeo". */
    fun refreshVideo() {
        if (_binding == null) return
        val player = main.hub.controller ?: return
        if (player.mediaItemCount > 0) updateVideo(player)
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
        val content = BarContent(
            index = player.currentMediaItemIndex,
            mediaId = player.currentMediaItem?.mediaId,
            durationMs = if (live) C.TIME_UNSET else duration,
            live = live,
        )
        // Com o foco na barra, só o tempo da mesma mídia fica parado. Outra mídia (ou a
        // duração que só agora ficou conhecida) atualiza a barra: senão ela seguiria com a
        // duração e a posição da anterior.
        if (seekFocused && content == barContent) return
        barContent = content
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
        val step = app.settings.seekStepSeconds
        add(if (step == 1) getString(R.string.rewind_one_second) else getString(R.string.rewind_step_description, step)) { seekBy(it, -seekStepMs()) }
        add(if (step == 1) getString(R.string.forward_one_second) else getString(R.string.forward_step_description, step)) { seekBy(it, seekStepMs()) }
        add(getString(R.string.bookmark_new_here)) { PlayerBookmarks.add(main, it) }
    }

    private fun seekBy(player: Player, deltaMs: Long) {
        val duration = player.duration
        var target = (player.currentPosition + deltaMs).coerceAtLeast(0)
        if (duration != C.TIME_UNSET) target = target.coerceAtMost((duration - 1).coerceAtLeast(0))
        player.seekTo(target)
        announce(PositionText.format(target))
    }

    private fun announce(text: String) = main.announce(text)

    /** O que a barra mostra: a mídia da fila, a duração dela e se é ao vivo. */
    private data class BarContent(val index: Int, val mediaId: String?, val durationMs: Long, val live: Boolean)

    private companion object {
        const val TICK_MS = 1_000L
        const val DEFAULT_VIDEO_RATIO = 16f / 9f
    }
}

/** Mostra as ações públicas sem login e deixa a curtida só para uma conta conectada. */
internal fun FragmentNowPlayingBinding.updateYouTubeShortcuts(item: MediaItem?, signedIn: Boolean) {
    val isYouTube = item?.let(KeyTubeAccountActions::videoIdOf) != null
    nowYouTubeLike.isVisible = isYouTube && signedIn
    youTubeShortcuts.isVisible = isYouTube
}
