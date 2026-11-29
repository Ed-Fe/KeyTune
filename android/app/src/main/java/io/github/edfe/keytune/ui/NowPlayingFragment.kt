package io.github.edfe.keytune.ui

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.InputType
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.widget.CompoundButton
import android.widget.SeekBar
import androidx.core.os.bundleOf
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import androidx.media3.common.C
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Bookmarks
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.databinding.FragmentNowPlayingBinding
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer
import java.text.NumberFormat

/**
 * A tela do que está tocando, em grupos, na ordem em que o TalkBack passa por eles:
 *
 * 1. o que está tocando (título, artista, álbum e lugar na fila), num bloco só, que é o
 *    título da tela e tem as ações de tocar, pausar e trocar de faixa no menu do TalkBack;
 * 2. a barra de posição;
 * 3. tocar ou pausar, faixa anterior e próxima, voltar e avançar, e a fila;
 * 4. os ajustes da reprodução: velocidade, repetição, aleatório, pular silêncio,
 *    temporizador e equalizador;
 * 5. os marcadores e a repetição A-B.
 */
class NowPlayingFragment : Fragment(R.layout.fragment_now_playing), Titled {
    private var _binding: FragmentNowPlayingBinding? = null
    private val binding get() = _binding!!
    private val main: MainActivity get() = requireActivity() as MainActivity
    private val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp
    private val handler = Handler(Looper.getMainLooper())
    private var userSeeking = false
    private var syncing = false
    /** Com o foco do TalkBack na barra, ela não anda sozinha: senão ele leria o tempo a cada segundo. */
    private var seekFocused = false
    /** As ações do bloco do título no menu do TalkBack, e se foram montadas com "Pausar". */
    private val infoActionIds = mutableListOf<Int>()
    private var infoActionsPlaying: Boolean? = null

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

    private val stateListener: (Bundle) -> Unit = { updateLoopState(it) }
    private val bookmarksListener: () -> Unit = { main.hub.controller?.let(::updateBookmarks) }
    private val connectionListener: (androidx.media3.session.MediaController) -> Unit = { update(it) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentNowPlayingBinding.bind(view)
        ViewCompat.setScreenReaderFocusable(binding.nowInfo, true)
        ViewCompat.setAccessibilityHeading(binding.nowInfo, true)
        ViewCompat.setAccessibilityHeading(binding.playbackHeading, true)
        ViewCompat.setAccessibilityHeading(binding.bookmarksHeading, true)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)

        binding.playPause.setOnClickListener { withMedia(::togglePlayPause) }
        binding.previous.setOnClickListener { withMedia { it.seekToPrevious() } }
        binding.next.setOnClickListener { withMedia { if (it.hasNextMediaItem()) it.seekToNext() else announce(getString(R.string.no_next_item)) } }
        binding.rewind.setOnClickListener { withMedia { seekBy(it, -seekStepMs()) } }
        binding.forward.setOnClickListener { withMedia { seekBy(it, seekStepMs()) } }
        binding.speed.setOnClickListener { withMedia(::chooseSpeed) }
        binding.repeat.setOnClickListener { withMedia(::cycleRepeat) }
        binding.queue.setOnClickListener { main.push(QueueFragment()) }
        binding.sleepTimer.setOnClickListener { chooseSleepTimer() }
        binding.equalizer.setOnClickListener { main.push(EqualizerFragment()) }

        binding.addBookmark.setOnClickListener { withMedia(::addBookmark) }
        binding.previousBookmark.setOnClickListener { withMedia { jumpToBookmark(it, forward = false) } }
        binding.nextBookmark.setOnClickListener { withMedia { jumpToBookmark(it, forward = true) } }
        binding.bookmarksList.setOnClickListener { main.push(BookmarksFragment()) }
        binding.abRepeat.setOnClickListener { sendCommand(PlaybackCommands.AB_PRESS, onMessage = ::announce) }
        binding.abBookmarks.setOnClickListener { sendCommand(PlaybackCommands.AB_BOOKMARKS, onMessage = ::announce) }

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

        main.hub.addPlayerListener(playerListener)
        main.hub.addStateListener(stateListener)
        main.hub.addConnectionListener(connectionListener)
        app.bookmarks.addListener(bookmarksListener)
        bindSwitches()
        updateStepLabels()
        updateSleepTimer(main.hub.state)
        updateEqualizerButton()
        if (main.hub.controller == null) showEmpty()
    }

    override fun onDestroyView() {
        handler.removeCallbacks(ticker)
        main.hub.removePlayerListener(playerListener)
        main.hub.removeStateListener(stateListener)
        main.hub.removeConnectionListener(connectionListener)
        app.bookmarks.removeListener(bookmarksListener)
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
            // O passo e o equalizador podem ter mudado nos ajustes ou na tela do equalizador.
            updateStepLabels()
            updateEqualizerButton()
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

    private fun bindSwitches() {
        binding.shuffle.setOnCheckedChangeListener { _, checked ->
            if (!syncing) withPlayer { it.shuffleModeEnabled = checked }
        }
        binding.skipSilence.setOnCheckedChangeListener { _, checked ->
            if (!syncing) sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to checked))
        }
    }

    /** Mostra o estado do player na chave sem mandar o comando de volta para ele. */
    private fun setChecked(view: CompoundButton, value: Boolean) {
        if (view.isChecked == value) return
        syncing = true
        view.isChecked = value
        syncing = false
    }

    private fun showEmpty() {
        binding.nowTitle.text = getString(R.string.nothing_playing)
        binding.nowDetail.isVisible = false
        binding.nowQueuePlace.isVisible = false
        binding.nowPosition.text = ""
        setControlsEnabled(false)
        setInfoActions(null)
    }

    private fun setControlsEnabled(enabled: Boolean) {
        listOf(
            binding.seek, binding.previous, binding.playPause, binding.next, binding.rewind, binding.forward,
            binding.speed, binding.repeat, binding.addBookmark, binding.previousBookmark, binding.nextBookmark,
            binding.abRepeat, binding.abBookmarks, binding.bookmarksList, binding.queue,
        ).forEach { it.isEnabled = enabled }
    }

    private fun update(player: Player) {
        if (_binding == null) return
        if (player.mediaItemCount == 0) {
            showEmpty()
            updateModes(player)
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
        binding.rewind.isEnabled = !live
        binding.forward.isEnabled = !live
        binding.abRepeat.isEnabled = !live
        binding.abBookmarks.isEnabled = !live
        binding.queue.text = getString(R.string.queue_button, player.currentMediaItemIndex + 1, player.mediaItemCount)
        updateModes(player)
        updatePosition(player)
        updateBookmarks(player)
        updateLoopState(main.hub.state)
    }

    private fun updateModes(player: Player) {
        binding.speed.text = getString(R.string.speed_button, speedText(player.playbackParameters.speed))
        binding.repeat.text = getString(R.string.repeat_button, repeatText(player.repeatMode))
        setChecked(binding.shuffle, player.shuffleModeEnabled)
        setChecked(binding.skipSilence, main.hub.state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence))
        binding.seek.keyProgressIncrement = app.settings.seekStepSeconds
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
        updateSleepTimer(main.hub.state)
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

    /** Voltar e avançar dizem de quanto é o passo, que muda nos ajustes. */
    private fun updateStepLabels() {
        if (_binding == null) return
        val step = app.settings.seekStepSeconds
        binding.rewind.text = getString(R.string.rewind_step, step)
        binding.rewind.contentDescription = getString(R.string.rewind_step_description, step)
        binding.forward.text = getString(R.string.forward_step, step)
        binding.forward.contentDescription = getString(R.string.forward_step_description, step)
    }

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
            withPlayer { it.playbackParameters = PlaybackParameters(speed) }
            announce(getString(R.string.speed_button, speedText(speed)))
        }
    }

    private fun repeatText(mode: Int): String = getString(
        when (mode) {
            Player.REPEAT_MODE_ONE -> R.string.repeat_one
            Player.REPEAT_MODE_ALL -> R.string.repeat_all
            else -> R.string.repeat_off
        },
    )

    private fun cycleRepeat(player: Player) {
        val next = when (player.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
        player.repeatMode = next
        announce(getString(R.string.repeat_button, repeatText(next)))
    }

    // --- Temporizador ---------------------------------------------------------

    private fun updateSleepTimer(state: Bundle) {
        if (_binding == null) return
        val endAt = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1)
        val endOfItem = state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        val value = when {
            endOfItem -> getString(R.string.sleep_button_end_of_item)
            endAt > 0 -> {
                // Arredonda para cima: com 4 minutos e meio, ainda "faltam 5 minutos".
                val leftMs = (endAt - SystemClock.elapsedRealtime()).coerceAtLeast(0)
                val minutes = ((leftMs + SleepTimer.ONE_MINUTE_MS - 1) / SleepTimer.ONE_MINUTE_MS).toInt().coerceAtLeast(1)
                if (minutes == 1) getString(R.string.sleep_button_left_one) else getString(R.string.sleep_button_left_many, minutes)
            }
            else -> getString(R.string.sleep_button_off)
        }
        val text = getString(R.string.sleep_button, value)
        if (binding.sleepTimer.text.toString() != text) binding.sleepTimer.text = text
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

    private fun updateEqualizerButton() {
        if (_binding == null) return
        val settings = app.settings
        val value = if (settings.equalizerEnabled) EqualizerFragment.presetLabel(requireContext(), settings.equalizerPreset)
        else getString(R.string.equalizer_button_off)
        binding.equalizer.text = getString(R.string.equalizer_button, value)
    }

    // --- Marcadores -----------------------------------------------------------

    private fun mediaKey(player: Player): String? = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }

    private fun updateBookmarks(player: Player) {
        if (_binding == null) return
        val count = app.bookmarks.bookmarksFor(mediaKey(player)).size
        binding.bookmarksList.text = getString(R.string.bookmarks_button, count)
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

    private fun updateLoopState(state: Bundle) {
        if (_binding == null) return
        updateSleepTimer(state)
        val start = state.getLong(PlaybackCommands.EXTRA_AB_START, -1)
        val end = state.getLong(PlaybackCommands.EXTRA_AB_END, -1)
        val pending = state.getLong(PlaybackCommands.EXTRA_AB_PENDING, -1)
        when {
            start >= 0 && end >= 0 -> {
                binding.abRepeat.text = getString(R.string.ab_button_off)
                binding.abState.text = getString(R.string.ab_looping, PositionText.format(start), PositionText.format(end))
            }
            pending >= 0 -> {
                binding.abRepeat.text = getString(R.string.ab_button_end)
                binding.abState.text = getString(R.string.ab_state_pending, PositionText.format(pending))
            }
            else -> {
                binding.abRepeat.text = getString(R.string.ab_button_start)
                binding.abState.text = getString(R.string.ab_state_off)
            }
        }
        // O estado vai junto do botão: o TalkBack lê "marcar o fim, início em 1:20".
        val looping = (start >= 0 && end >= 0) || pending >= 0
        ViewCompat.setStateDescription(binding.abRepeat, if (looping) binding.abState.text else null)
        val skip = state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence)
        setChecked(binding.skipSilence, skip)
    }

    private fun announce(text: String) = main.announce(text)

    private companion object {
        const val TICK_MS = 1_000L
        val SLEEP_MINUTES = listOf(5, 10, 15, 30, 45, 60, 90, 120)
        val SPEEDS = listOf(0.5f, 0.75f, 0.9f, 1f, 1.1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f)
    }
}
