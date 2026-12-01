package io.github.edfe.keytune.ui

import android.media.AudioManager
import android.os.Bundle
import android.os.SystemClock
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.widget.EditText
import android.widget.SeekBar
import androidx.core.os.bundleOf
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.Bookmarks
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.core.Shortcuts.Action
import io.github.edfe.keytune.core.Shortcuts.Key
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer
import io.github.edfe.keytune.playback.repeatLabel
import java.text.NumberFormat
import kotlin.math.abs

/**
 * O teclado físico (Bluetooth, USB ou o da capa do tablet), com as teclas do KeyTune para
 * Windows. A tabela fica em [Shortcuts]; aqui a tecla vira a ação e a ação acontece.
 *
 * Num campo de texto nada é tomado, para as teclas continuarem escrevendo; o F1 é a exceção.
 * A tecla que vira atalho é guardada até soltar, para o soltar não apertar o botão com foco.
 */
class KeyboardShortcuts(private val window: MainActivity) {
    private val taken = mutableSetOf<Int>()
    private val app: KeyTuneApp get() = window.applicationContext as KeyTuneApp

    fun dispatch(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_UP) return taken.remove(event.keyCode)
        if (event.action != KeyEvent.ACTION_DOWN || event.isMetaPressed) return false
        val key = keyOf(event.keyCode) ?: return false
        if (key != Key.F1 && window.currentFocus is EditText) return false
        val chord = Shortcuts.Chord(key, ctrl = event.isCtrlPressed, alt = event.isAltPressed, shift = event.isShiftPressed)
        val action = Shortcuts.find(chord, onPlayer = window.visibleFragment() is NowPlayingFragment && !onOwnControl(key)) ?: return false
        taken += event.keyCode
        // Segurar a tecla repete só o que faz sentido repetir: andar na mídia e o volume.
        if (event.repeatCount == 0 || action in REPEATABLE) run(action)
        return true
    }

    /**
     * No player, as teclas simples (espaço, setas) são do player só com o foco no bloco do que
     * está tocando ou fora de tudo, como no Windows. Num botão, o espaço aperta o botão; na barra
     * de posição, as setas andam nela; e as setas para cima e para baixo trocam de controle.
     */
    private fun onOwnControl(key: Key): Boolean {
        val focus = window.currentFocus ?: return false
        if (focus.id == R.id.nowInfo) return false
        return when (key) {
            Key.SPACE -> focus.isClickable
            Key.LEFT, Key.RIGHT -> focus is SeekBar
            Key.UP, Key.DOWN -> true
            else -> false
        }
    }

    private fun keyOf(keyCode: Int): Key? = when (keyCode) {
        KeyEvent.KEYCODE_SPACE -> Key.SPACE
        KeyEvent.KEYCODE_DPAD_LEFT -> Key.LEFT
        KeyEvent.KEYCODE_DPAD_RIGHT -> Key.RIGHT
        KeyEvent.KEYCODE_DPAD_UP -> Key.UP
        KeyEvent.KEYCODE_DPAD_DOWN -> Key.DOWN
        KeyEvent.KEYCODE_MOVE_HOME -> Key.HOME
        KeyEvent.KEYCODE_MOVE_END -> Key.END
        KeyEvent.KEYCODE_PAGE_UP -> Key.PAGE_UP
        KeyEvent.KEYCODE_PAGE_DOWN -> Key.PAGE_DOWN
        KeyEvent.KEYCODE_PERIOD -> Key.PERIOD
        KeyEvent.KEYCODE_COMMA -> Key.COMMA
        KeyEvent.KEYCODE_LEFT_BRACKET -> Key.LEFT_BRACKET
        KeyEvent.KEYCODE_RIGHT_BRACKET -> Key.RIGHT_BRACKET
        KeyEvent.KEYCODE_BACKSLASH -> Key.BACKSLASH
        KeyEvent.KEYCODE_F1 -> Key.F1
        KeyEvent.KEYCODE_F3 -> Key.F3
        KeyEvent.KEYCODE_A -> Key.A
        KeyEvent.KEYCODE_D -> Key.D
        KeyEvent.KEYCODE_E -> Key.E
        KeyEvent.KEYCODE_F -> Key.F
        KeyEvent.KEYCODE_G -> Key.G
        KeyEvent.KEYCODE_H -> Key.H
        KeyEvent.KEYCODE_0, KeyEvent.KEYCODE_NUMPAD_0 -> Key.DIGIT_0
        KeyEvent.KEYCODE_1, KeyEvent.KEYCODE_NUMPAD_1 -> Key.DIGIT_1
        KeyEvent.KEYCODE_2, KeyEvent.KEYCODE_NUMPAD_2 -> Key.DIGIT_2
        KeyEvent.KEYCODE_3, KeyEvent.KEYCODE_NUMPAD_3 -> Key.DIGIT_3
        KeyEvent.KEYCODE_4, KeyEvent.KEYCODE_NUMPAD_4 -> Key.DIGIT_4
        KeyEvent.KEYCODE_5, KeyEvent.KEYCODE_NUMPAD_5 -> Key.DIGIT_5
        KeyEvent.KEYCODE_B -> Key.B
        KeyEvent.KEYCODE_C -> Key.C
        KeyEvent.KEYCODE_I -> Key.I
        KeyEvent.KEYCODE_J -> Key.J
        KeyEvent.KEYCODE_L -> Key.L
        KeyEvent.KEYCODE_M -> Key.M
        KeyEvent.KEYCODE_N -> Key.N
        KeyEvent.KEYCODE_P -> Key.P
        KeyEvent.KEYCODE_Q -> Key.Q
        KeyEvent.KEYCODE_R -> Key.R
        KeyEvent.KEYCODE_S -> Key.S
        KeyEvent.KEYCODE_T -> Key.T
        KeyEvent.KEYCODE_U -> Key.U
        KeyEvent.KEYCODE_V -> Key.V
        KeyEvent.KEYCODE_Y -> Key.Y
        else -> null
    }

    /** Faz a ação, como se a tecla tivesse sido apertada (a lista de atalhos usa isto também). */
    fun run(action: Action) {
        when (action) {
            Action.PLAY_PAUSE -> withMedia { player ->
                val wasPlaying = player.wantsToPlay
                togglePlayPause(player)
                say(if (wasPlaying) R.string.shortcut_paused else R.string.shortcut_resumed)
            }
            Action.SEEK_BACK -> withMedia { seekBy(it, -app.settings.seekStepSeconds * 1000L) }
            Action.SEEK_FORWARD -> withMedia { seekBy(it, app.settings.seekStepSeconds * 1000L) }
            Action.SEEK_BACK_MINUTE -> withMedia { seekBy(it, -ONE_MINUTE_MS) }
            Action.SEEK_FORWARD_MINUTE -> withMedia { seekBy(it, ONE_MINUTE_MS) }
            Action.VOLUME_UP -> changeVolume(AudioManager.ADJUST_RAISE)
            Action.VOLUME_DOWN -> changeVolume(AudioManager.ADJUST_LOWER)
            Action.GO_START -> withSeekable { player ->
                player.seekTo(0)
                say(R.string.shortcut_start)
            }
            Action.GO_END -> withSeekable { player ->
                val duration = player.duration
                if (duration == C.TIME_UNSET) return@withSeekable
                player.seekTo((duration - 1).coerceAtLeast(0))
                say(R.string.shortcut_end)
            }
            Action.CHAPTER_PREVIOUS -> command(PlaybackCommands.CHAPTER_PREVIOUS)
            Action.CHAPTER_NEXT -> command(PlaybackCommands.CHAPTER_NEXT)
            Action.CHAPTER_LIST -> withMedia { open<ChaptersFragment> { ChaptersFragment() } }
            Action.BOOKMARK_ADD -> withMedia(::addBookmark)
            Action.BOOKMARK_PREVIOUS -> withMedia { jumpToBookmark(it, forward = false) }
            Action.BOOKMARK_NEXT -> withMedia { jumpToBookmark(it, forward = true) }
            Action.BOOKMARK_LIST -> open<BookmarksFragment> { BookmarksFragment() }
            Action.AB_PRESS -> command(PlaybackCommands.AB_PRESS)
            Action.AB_BOOKMARKS -> command(PlaybackCommands.AB_BOOKMARKS)
            Action.STOP -> withMedia { player ->
                // A pausa tem um fade curto: a volta ao começo espera ele acabar, para não se ouvir o início.
                player.pause()
                window.window.decorView.postDelayed({ player.seekTo(0) }, CrossfadeCurve.SHORT_FADE_MS + STOP_SEEK_MARGIN_MS)
                say(R.string.shortcut_stopped)
            }
            Action.TRACK_PREVIOUS -> withMedia { player ->
                if (player.hasPreviousMediaItem()) player.seekToPreviousMediaItem() else say(R.string.shortcut_no_previous_item)
            }
            Action.TRACK_NEXT -> withMedia { player ->
                if (player.hasNextMediaItem()) player.seekToNextMediaItem() else say(R.string.no_next_item)
            }
            Action.SHUFFLE -> withPlayer { player ->
                player.shuffleModeEnabled = !player.shuffleModeEnabled
                say(if (player.shuffleModeEnabled) R.string.shuffle_option_on else R.string.shuffle_option_off)
            }
            // Os quatro modos do Windows, na mesma ordem; o serviço sabe o atual (o da playlist, ou o
            // que volta depois da sessão AutoDJ), passa ao seguinte, guarda e diz o nome do modo.
            Action.REPEAT -> withPlayer {
                window.hub.send(PlaybackCommands.CYCLE_REPEAT) { message ->
                    if (message.isNotEmpty()) announce(message, AnnounceKind.MODES)
                }
            }
            Action.SPEED_UP -> withPlayer { setSpeed(it, Shortcuts.stepSpeed(it.playbackParameters.speed, up = true)) }
            Action.SPEED_DOWN -> withPlayer { setSpeed(it, Shortcuts.stepSpeed(it.playbackParameters.speed, up = false)) }
            Action.SPEED_RESET -> withPlayer { setSpeed(it, 1f) }
            Action.PITCH_UP -> withPlayer { setPitch(it, Shortcuts.stepPitch(semitones(it), up = true)) }
            Action.PITCH_DOWN -> withPlayer { setPitch(it, Shortcuts.stepPitch(semitones(it), up = false)) }
            Action.PITCH_RESET -> withPlayer { setPitch(it, 0) }
            Action.ANNOUNCE_TIME -> withMedia { announce(timeText(it)) }
            Action.ANNOUNCE_VOLUME -> announce(volumeText())
            Action.ANNOUNCE_STATUS -> withPlayer { announce(statusText(it)) }
            Action.QUEUE -> open<QueueFragment> { QueueFragment() }
            Action.SLEEP_TIMER -> chooseSleepTimer()
            Action.EQUALIZER -> window.openEqualizer()
            Action.KEYTUBE -> open<KeyTubeFragment> { KeyTubeFragment() }
            Action.RADIOS -> window.showTab(R.id.tab_radios)
            Action.PODCASTS -> window.showTab(R.id.tab_podcasts)
            Action.PREFERENCES -> {
                val visible = window.visibleFragment()
                if (!(visible is PreferencesFragment && visible.arguments == null)) window.push(PreferencesFragment.newInstance())
            }
            Action.TRACK_INFO -> withMedia { player ->
                val screen = window.visibleFragment() ?: return@withMedia
                val item = player.currentMediaItem ?: return@withMedia
                TrackActions.showInfo(screen, item, player.duration.takeIf { it != C.TIME_UNSET })
            }
            Action.HELP -> open<ShortcutsFragment> { ShortcutsFragment() }
            Action.FAVORITE -> withMedia { player ->
                player.currentMediaItem?.let { announce(LibraryMarkActions.toggleFavorite(window, it)) }
            }
            Action.RATE_0, Action.RATE_1, Action.RATE_2, Action.RATE_3, Action.RATE_4, Action.RATE_5 -> withMedia { player ->
                val stars = Shortcuts.ratingOf(action) ?: 0
                player.currentMediaItem?.let { announce(LibraryMarkActions.rate(window, it, stars)) }
            }
            Action.HISTORY -> window.push(SmartListFragment.create(SmartListFragment.HISTORY))
            Action.CONTINUE_LISTENING -> window.push(SmartListFragment.create(SmartListFragment.CONTINUE))
            Action.KEYTUBE_RADIO -> withMedia { player ->
                player.currentMediaItem?.let { KeyTubeAccountActions.startRadio(window, it) }
            }
            Action.RELATED_AUTOPLAY -> {
                val settings = app.settings
                settings.keyTubeAutoplayRelated = !settings.keyTubeAutoplayRelated
                announce(window.getString(if (settings.keyTubeAutoplayRelated) R.string.yt_autoplay_on else R.string.yt_autoplay_off), AnnounceKind.MODES)
            }
            Action.READ_SUBTITLES -> {
                val settings = app.settings
                settings.readSubtitles = !settings.readSubtitles
                announce(window.getString(if (settings.readSubtitles) R.string.subtitles_reading_on else R.string.subtitles_reading_off), AnnounceKind.MODES)
            }
            Action.SPONSORBLOCK_SKIP -> withMedia { SponsorBlockActions.skipPending(window) }
            Action.SPONSORBLOCK_UNDO -> withMedia { SponsorBlockActions.undo(window) }
            Action.SPONSORBLOCK_MARK_START -> withMedia { SponsorBlockActions.markStart(window) }
            Action.SPONSORBLOCK_SUBMIT -> withMedia { SponsorBlockActions.submit(window) }
            Action.SPONSORBLOCK_VOTE_UP -> withMedia { SponsorBlockActions.vote(window, up = true) }
            Action.SPONSORBLOCK_VOTE_DOWN -> withMedia { SponsorBlockActions.vote(window, up = false) }
            Action.DOWNLOAD -> withMedia { player ->
                val request = player.currentMediaItem?.let(io.github.edfe.keytune.download.MediaDownloads::requestOf)
                if (request == null) say(R.string.download_not_available) else DownloadActions.request(window, request)
            }
            // A mídia atual, com as teclas do Windows.
            Action.YT_LIKE -> withCurrent { KeyTubeAccountActions.rateCurrent(window, it, YouTubeMusicAccount.Like.LIKE) }
            Action.YT_DISLIKE -> withCurrent { KeyTubeAccountActions.rateCurrent(window, it, YouTubeMusicAccount.Like.DISLIKE) }
            Action.YT_ADD_TO_PLAYLIST -> withCurrent { KeyTubeAccountActions.addCurrentToPlaylist(window, it) }
            Action.COMMENTS -> withCurrent(::openComments)
            Action.LYRICS -> toggleLyrics()
            Action.EDIT_TAGS -> withCurrent { item ->
                val target = TagEditorFragment.targetOf(item)
                if (target == null) announce(window.getString(R.string.tags_not_library), AnnounceKind.ERRORS)
                else TagEditorFragment.open(window, listOf(target))
            }
            Action.COPY_LINK -> withCurrent { TrackActions.copyLink(window, it, current = true) }
            Action.EQ_PRESET_NEXT -> turnEqualizerDial(1)
            Action.EQ_PRESET_PREVIOUS -> turnEqualizerDial(-1)
            Action.LIBRARY_SEARCH -> openLibrarySearch()
            Action.TOGGLE_VIDEO -> toggleVideo()
            Action.FIND -> withFind { it.openFind() }
            Action.FIND_NEXT -> withFind { it.findAgain(forward = true) }
            Action.FIND_PREVIOUS -> withFind { it.findAgain(forward = false) }
        }
    }

    // --- Ajudantes ---------------------------------------------------------------

    private fun announce(text: String) = window.announce(text)

    private fun announce(text: String, kind: AnnounceKind) = window.announce(text, kind)
    private fun say(id: Int) = announce(window.getString(id))

    private fun withPlayer(block: (Player) -> Unit) = window.hub.run(block)

    /** O Localizar vale na tela de lista à vista que o tem; nas outras, diz que não há o que localizar. */
    private fun withFind(block: (ListScreen) -> Unit) {
        val screen = window.visibleFragment() as? ListScreen
        if (screen == null || !screen.canFind) say(R.string.find_nothing_here) else block(screen)
    }

    /** Com algo carregado; sem nada, diz isso em vez de ficar calado. */
    private fun withMedia(block: (Player) -> Unit) = window.hub.run { player ->
        if (player.mediaItemCount == 0 || player.currentMediaItem == null) say(R.string.shortcut_no_media) else block(player)
    }

    /** Com algo em que dá para andar: uma transmissão ao vivo não tem começo nem fim. */
    private fun withSeekable(block: (Player) -> Unit) = withMedia { player ->
        if (isLive(player)) say(R.string.shortcut_seek_live) else block(player)
    }

    private fun isLive(player: Player): Boolean = player.isCurrentMediaItemLive || MediaItems.isLiveRadio(player.mediaMetadata)

    private inline fun <reified T> open(create: () -> androidx.fragment.app.Fragment) {
        if (window.visibleFragment() !is T) window.push(create())
    }

    private fun command(action: String) = window.hub.send(action) { message -> if (message.isNotEmpty()) announce(message) }

    private fun seekBy(player: Player, deltaMs: Long) {
        if (isLive(player)) {
            say(R.string.shortcut_seek_live)
            return
        }
        val duration = player.duration
        var target = (player.currentPosition + deltaMs).coerceAtLeast(0)
        if (duration != C.TIME_UNSET) target = target.coerceAtMost((duration - 1).coerceAtLeast(0))
        // Calado, como no Windows: o T fala o tempo.
        player.seekTo(target)
    }

    private fun audio(): AudioManager? = window.getSystemService(AudioManager::class.java)

    /** Calado, como no Windows: o V fala o volume. */
    private fun changeVolume(direction: Int) {
        val audio = audio() ?: return
        audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, direction, 0)
    }

    private fun volumeText(): String {
        val audio = audio() ?: return ""
        val max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
        val percent = audio.getStreamVolume(AudioManager.STREAM_MUSIC) * 100 / max
        return window.getString(R.string.shortcut_volume, percent)
    }

    private fun speedText(speed: Float): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 2
        return format.format(speed.toDouble()) + "x"
    }

    private fun setSpeed(player: Player, speed: Float) {
        player.playbackParameters = PlaybackParameters(speed, player.playbackParameters.pitch)
        announce(window.getString(R.string.speed_button, speedText(speed)), AnnounceKind.SPEED)
    }

    private fun semitones(player: Player): Int = Shortcuts.semitones(player.playbackParameters.pitch)

    private fun pitchText(semitones: Int): String =
        if (semitones == 0) window.getString(R.string.pitch_original)
        else window.getString(R.string.pitch_semitones, (if (semitones > 0) "+" else "") + semitones)

    private fun setPitch(player: Player, semitones: Int) {
        player.playbackParameters = PlaybackParameters(player.playbackParameters.speed, Shortcuts.pitchScale(semitones))
        // No tom original, a frase é só "Tom original."; com semitons, "Tom: +2 semitons."
        val text = if (semitones == 0) window.getString(R.string.pitch_original) + "." else window.getString(R.string.pitch_announcement, pitchText(semitones))
        announce(text, AnnounceKind.SPEED)
    }

    private fun timeText(player: Player): String {
        if (isLive(player)) return window.getString(R.string.live)
        val position = player.currentPosition
        val duration = player.duration
        if (duration == C.TIME_UNSET || duration <= 0) return PositionText.format(position)
        val percent = (position * 100 / duration).toInt().coerceIn(0, 100)
        return window.getString(R.string.shortcut_time, PositionText.format(position), PositionText.format(duration), percent)
    }

    /**
     * O anúncio de status (S), na ordem do Windows: o que toca, a música da rádio, onde está
     * (ou que é ao vivo), o item na fila, a repetição A-B, o volume, o que não está no padrão
     * (velocidade, tom, aleatório e repetição) e o temporizador.
     */
    private fun statusText(player: Player): String {
        val item = player.currentMediaItem ?: return window.getString(R.string.shortcut_status_nothing)
        val state = window.hub.state
        val name = MediaItems.label(player.mediaMetadata).ifEmpty { item.mediaId }
        val parts = mutableListOf(
            window.getString(if (player.wantsToPlay) R.string.shortcut_status_playing else R.string.shortcut_status_paused, name),
        )
        state.getString(PlaybackCommands.EXTRA_RADIO_TITLE)?.takeIf { it.isNotEmpty() }?.let {
            parts += window.getString(R.string.shortcut_status_radio, it)
        }
        parts += if (isLive(player)) {
            window.getString(R.string.shortcut_status_live)
        } else {
            timeText(player).let { if (it.endsWith(".")) it else "$it." }
        }
        if (player.mediaItemCount > 1) {
            parts += window.getString(R.string.shortcut_status_item, player.currentMediaItemIndex + 1, player.mediaItemCount)
        }
        abStatusText(state)?.let { parts += it }
        volumeText().takeIf { it.isNotEmpty() }?.let { parts += it }
        val speed = player.playbackParameters.speed
        if (abs(speed - 1f) > 0.01f) parts += window.getString(R.string.speed_button, speedText(speed)) + "."
        val pitch = semitones(player)
        if (pitch != 0) parts += window.getString(R.string.pitch_announcement, pitchText(pitch))
        if (player.shuffleModeEnabled) parts += window.getString(R.string.shuffle_option_on) + "."
        val repeat = RepeatModes.of(player.repeatMode, state.getBoolean(PlaybackCommands.EXTRA_REPEAT_STOP))
        if (repeat != RepeatModes.OFF) parts += window.getString(repeatLabel(repeat)) + "."
        sleepStatusText(state)?.let { parts += it }
        return parts.joinToString(" ")
    }

    /** A repetição A-B no status, como no Windows; null sem ela. */
    private fun abStatusText(state: Bundle): String? {
        val start = state.getLong(PlaybackCommands.EXTRA_AB_START, -1L)
        val end = state.getLong(PlaybackCommands.EXTRA_AB_END, -1L)
        if (start >= 0 && end > start) {
            return window.getString(R.string.ab_looping, PositionText.format(start), PositionText.format(end))
        }
        if (state.containsKey(PlaybackCommands.EXTRA_AB_PENDING)) {
            return window.getString(R.string.shortcut_status_ab_pending, PositionText.format(state.getLong(PlaybackCommands.EXTRA_AB_PENDING)))
        }
        return null
    }

    /** O temporizador no status; null desligado. */
    private fun sleepStatusText(state: Bundle): String? {
        if (state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)) {
            return window.getString(R.string.shortcut_status_sleep_end_of_item)
        }
        val endAt = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1L)
        if (endAt <= 0) return null
        // Arredonda para cima, como a tela do player: com 4 minutos e meio, ainda "faltam 5 minutos".
        val leftMs = (endAt - SystemClock.elapsedRealtime()).coerceAtLeast(0)
        val minutes = ((leftMs + SleepTimer.ONE_MINUTE_MS - 1) / SleepTimer.ONE_MINUTE_MS).toInt().coerceAtLeast(1)
        return if (minutes == 1) window.getString(R.string.sleep_left_one) else window.getString(R.string.sleep_left_many, minutes)
    }

    // --- Marcadores, como no player ---------------------------------------------

    private fun addBookmark(player: Player) {
        val key = player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() } ?: return
        if (isLive(player)) {
            say(R.string.bookmark_live)
            return
        }
        val (bookmark, created) = app.bookmarks.add(key, player.currentPosition, label = MediaItems.label(player.mediaMetadata))
        announce(window.getString(if (created) R.string.bookmark_created else R.string.bookmark_exists, PositionText.format(bookmark.positionMs)))
    }

    private fun jumpToBookmark(player: Player, forward: Boolean) {
        val bookmarks = app.bookmarks.bookmarksFor(player.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() })
        if (bookmarks.isEmpty()) {
            say(R.string.bookmarks_none)
            return
        }
        val position = player.currentPosition
        val target = if (forward) Bookmarks.next(bookmarks, position) else Bookmarks.previous(bookmarks, position)
        if (target == null) {
            say(if (forward) R.string.bookmark_none_after else R.string.bookmark_none_before)
            return
        }
        player.seekTo(target.positionMs)
        announce(BookmarksFragment.describe(window, bookmarks, target))
    }

    // --- A mídia atual, com as teclas do Windows -----------------------------------

    /** Com o item que está tocando; sem nada, diz isso. */
    private fun withCurrent(block: (MediaItem) -> Unit) = withMedia { player -> player.currentMediaItem?.let(block) }

    /** Os comentários do vídeo que está tocando (`Ctrl+Shift+M`). */
    private fun openComments(item: MediaItem) {
        val videoId = KeyTubeAccountActions.videoIdOf(item)
        if (videoId == null) {
            announce(window.getString(R.string.comments_not_youtube), AnnounceKind.ERRORS)
            return
        }
        val name = MediaItems.label(item.mediaMetadata).ifEmpty { window.getString(R.string.untitled) }
        CommentsFragment.openVideo(window, videoId, name)
    }

    /** Mostra ou esconde a letra (`Ctrl+Alt+L`): aberta, a tecla fecha como o Voltar. */
    private fun toggleLyrics() {
        if (window.visibleFragment() is LyricsFragment) {
            window.onBackPressedDispatcher.onBackPressed()
            return
        }
        withMedia { open<LyricsFragment> { LyricsFragment() } }
    }

    /**
     * O preset vizinho do equalizador que vale agora (o da playlist que toca, se ela tem um,
     * ou o geral), como girar o dial do Windows. Desligado, o primeiro giro só liga.
     */
    private fun turnEqualizerDial(step: Int) {
        val state = window.hub.state
        if (state.containsKey(PlaybackCommands.EXTRA_EQ_AVAILABLE) && !state.getBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE)) {
            announce(window.getString(R.string.equalizer_unavailable), AnnounceKind.ERRORS)
            return
        }
        val settings = app.settings
        val playlistId = state.getString(PlaybackCommands.EXTRA_EQ_PLAYLIST)
        val own = playlistId?.let(settings::playlistEqualizer)
        val choice = own ?: settings.globalEqualizer
        val presets = EqualizerCurves.BUILTIN + app.equalizerPresets.all()
        val index = Shortcuts.dialIndex(presets.map { it.id }, EqualizerCurves.normalizeId(choice.presetId), choice.enabled, step)
        if (index < 0) return
        val preset = presets[index]
        if (own != null && playlistId != null) {
            settings.setPlaylistEqualizer(playlistId, EqualizerChoice(enabled = true, presetId = preset.id))
        } else {
            settings.equalizerEnabled = true
            settings.equalizerPresetId = preset.id
        }
        window.hub.send(PlaybackCommands.EQ_APPLY) {}
        val name = EqualizerFragment.presetName(window, preset)
        announce(window.getString(R.string.equalizer_dial, name, index + 1, presets.size), AnnounceKind.MODES)
    }

    /** A aba Biblioteca com o foco na busca dela (`Ctrl+G`), como o Buscar na biblioteca do Windows. */
    private fun openLibrarySearch() {
        window.showTab(R.id.tab_library)
        val search = window.visibleFragment()?.view?.findViewById<View>(R.id.searchInput) ?: return
        if (search.isShown) search.requestFocus()
    }

    /** "Mostrar o vídeo" das Preferências, como o `Ctrl+Alt+V` do Windows. */
    private fun toggleVideo() {
        val settings = app.settings
        settings.showVideo = !settings.showVideo
        (window.visibleFragment() as? NowPlayingFragment)?.refreshVideo()
        announce(window.getString(if (settings.showVideo) R.string.video_output_on else R.string.video_output_off), AnnounceKind.MODES)
    }

    // --- Temporizador, como no player ------------------------------------------

    private fun chooseSleepTimer() {
        val state = window.hub.state
        val active = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1) > 0 ||
            state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        val labels = SLEEP_MINUTES.map { window.getString(R.string.sleep_minutes, it) }.toMutableList()
        labels += window.getString(R.string.sleep_option_end_of_item)
        labels += window.getString(R.string.sleep_option_custom)
        if (active) labels += window.getString(R.string.sleep_option_cancel)
        Dialogs.choose(window, window.getString(R.string.sleep_title), labels) { which ->
            when {
                which < SLEEP_MINUTES.size -> setSleepTimer(SLEEP_MINUTES[which])
                which == SLEEP_MINUTES.size -> setSleepTimer(0)
                which == SLEEP_MINUTES.size + 1 -> askSleepMinutes()
                else -> command(PlaybackCommands.SLEEP_CANCEL)
            }
        }
    }

    private fun askSleepMinutes() {
        Dialogs.askText(
            window,
            window.getString(R.string.sleep_title),
            window.getString(R.string.sleep_custom_label),
            inputType = InputType.TYPE_CLASS_NUMBER,
        ) { text ->
            val minutes = text.toIntOrNull()
            if (minutes == null || minutes !in 1..SleepTimer.MAX_MINUTES) say(R.string.sleep_custom_invalid) else setSleepTimer(minutes)
        }
    }

    private fun setSleepTimer(minutes: Int) =
        window.hub.send(PlaybackCommands.SLEEP_SET, bundleOf(PlaybackCommands.ARG_MINUTES to minutes)) { announce(it) }

    private companion object {
        const val STOP_SEEK_MARGIN_MS = 60L
        const val ONE_MINUTE_MS = 60_000L
        val SLEEP_MINUTES = listOf(5, 10, 15, 30, 45, 60, 90, 120)
        val REPEATABLE = setOf(
            Action.SEEK_BACK, Action.SEEK_FORWARD, Action.SEEK_BACK_MINUTE, Action.SEEK_FORWARD_MINUTE,
            Action.VOLUME_UP, Action.VOLUME_DOWN,
        )
    }
}
