package io.github.edfe.keytune.ui

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.download.MediaDownloads
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SleepTimer
import io.github.edfe.keytune.playback.repeatLabel

/**
 * Mais opções do player, em duas partes:
 *
 * - Reprodução: os modos, que valem para tudo o que toca (velocidade, tom, repetição,
 *   aleatório, reprodução automática, pular silêncio, temporizador, equalizador e AutoDJ),
 *   e, logo abaixo do tom, salvar uma cópia do arquivo com os efeitos atuais;
 * - Mídia atual: o que se faz com o que está tocando (marcadores, repetição A-B, capítulos,
 *   playlist, favorito e avaliação, rádio e conta do YouTube Music, baixar, copiar e
 *   compartilhar o link, comentários, letra, tags e informações).
 *
 * Cada linha tem o nome no título e o valor de agora no detalhe. As chaves alternam com um
 * toque, e o tom anda um semitom por gesto do TalkBack, de -12 a +12, como no Windows. Com o
 * temporizador contando, a linha dele se atualiza a cada minuto, no lugar, sem mexer no foco.
 */
class PlayerOptionsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.more_options)

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) = refresh()
    }
    private val stateListener: (Bundle) -> Unit = { refresh() }
    private val connectionListener: (MediaController) -> Unit = { refresh() }
    /** O andamento da cópia com os efeitos atuais, no detalhe da linha dela. */
    private val effectCopyListener: () -> Unit = { refresh() }

    /** O que a tela mostrou por último: os eventos do player são muitos, e a lista só é refeita quando ela muda. */
    private var shown: List<String>? = null

    private val handler = Handler(Looper.getMainLooper())
    /** Refaz a tela quando o temporizador passa para o minuto seguinte. */
    private val sleepTick = Runnable { refresh() }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        // Os dois grupos têm o seu cabeçalho; a lista em si não precisa de outro.
        setHeading("")
        main.hub.addPlayerListener(listener)
        main.hub.addStateListener(stateListener)
        main.hub.addConnectionListener(connectionListener)
        EffectCopyRun.addListener(effectCopyListener)
        if (main.hub.controller == null) showRows(emptyList(), getString(R.string.loading))
    }

    override fun onResume() {
        super.onResume()
        refresh()
    }

    override fun onPause() {
        handler.removeCallbacks(sleepTick)
        super.onPause()
    }

    override fun onDestroyView() {
        handler.removeCallbacks(sleepTick)
        shown = null
        main.hub.removePlayerListener(listener)
        main.hub.removeStateListener(stateListener)
        main.hub.removeConnectionListener(connectionListener)
        EffectCopyRun.removeListener(effectCopyListener)
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // O equalizador ou as Preferências podem ter mudado algo enquanto estavam por cima.
        if (!hidden) {
            shown = null
            refresh()
        } else {
            handler.removeCallbacks(sleepTick)
        }
    }

    private fun refresh() {
        if (!isViewReady) return
        val player = main.hub.controller ?: return
        val state = main.hub.state
        scheduleSleepTick(state)
        val rows = modeRows(player, state) + mediaRows(player, state)
        // O item entra na conta: duas faixas podem ter as mesmas linhas, e as ações são da que toca.
        val text = listOf(player.currentMediaItem?.mediaId.orEmpty()) +
            rows.map { "${it.id}\n${it.title}\n${it.detail}\n${it.checked}\n${it.slider?.value}" }
        if (text == shown) return
        shown = text
        showRows(rows, getString(R.string.nothing_playing))
    }

    // --- Reprodução --------------------------------------------------------------

    private fun modeRows(player: Player, state: Bundle): List<Row> {
        val settings = app.settings
        val skip = state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, settings.skipSilence)
        val autoplay = state.getBoolean(PlaybackCommands.EXTRA_AUTOPLAY_NEXT, settings.autoplayNext)
        val rows = mutableListOf(
            Row(id = "modes_heading", title = getString(R.string.settings_playback), heading = true),
            Row(
                id = "speed",
                title = getString(R.string.speed_title),
                detail = PlayerStateText.speedText(player.playbackParameters.speed),
                clickLabel = getString(R.string.prefs_change),
                onClick = { withPlayer(::chooseSpeed) },
            ),
            pitchRow(Shortcuts.semitones(player.playbackParameters.pitch)),
            saveCopyRow(),
            Row(
                id = "repeat",
                title = getString(R.string.repeat_title),
                detail = getString(repeatLabel(repeatMode(player))),
                clickLabel = getString(R.string.prefs_change),
                onClick = { withPlayer(::chooseRepeat) },
            ),
            switchRow("shuffle", getString(R.string.shuffle_title), player.shuffleModeEnabled) { enabled ->
                withPlayer { it.shuffleModeEnabled = enabled }
            },
            switchRow("autoplay_next", getString(R.string.autoplay_next_title), autoplay) { enabled ->
                sendCommand(PlaybackCommands.SET_AUTOPLAY_NEXT, bundleOf(PlaybackCommands.ARG_ENABLED to enabled))
            },
            switchRow("skip_silence", getString(R.string.skip_silence), skip) { enabled ->
                sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to enabled))
            },
            Row(
                id = "sleep",
                title = getString(R.string.sleep_title),
                detail = sleepText(state),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseSleepTimer,
            ),
            Row(
                id = "equalizer",
                title = getString(R.string.equalizer_title),
                detail = equalizerText(),
                clickLabel = getString(R.string.open),
                onClick = { main.openEqualizer() },
            ),
            // O AutoDJ das Preferências; a sessão AutoDJ de uma playlist liga o dela sozinha.
            switchRow("autodj", getString(R.string.autodj_enabled), settings.autoDjEnabled) { enabled ->
                settings.autoDjEnabled = enabled
                sendCommand(PlaybackCommands.AUTODJ_REFRESH)
            },
        )
        // A sessão AutoDJ ("Tocar com AutoDJ" numa playlist), enquanto ela está ativa.
        if (state.getBundle(PlaybackCommands.EXTRA_AUTODJ_SESSION) != null) {
            rows += Row(
                id = "autodj_session",
                title = getString(R.string.autodj_session_open),
                clickLabel = getString(R.string.open),
                onClick = { if (main.visibleFragment() !is AutoDjSessionFragment) main.push(AutoDjSessionFragment()) },
            )
        }
        // As preferências de reprodução (crossfade, passo de busca, retomada) a partir do player.
        rows += Row(
            id = "playback_prefs",
            title = getString(R.string.prefs_playback_open),
            clickLabel = getString(R.string.open),
            onClick = { main.push(PreferencesFragment.newInstance(PreferencesFragment.PLAYBACK)) },
        )
        return rows
    }

    /** Uma chave: o toque alterna, e a linha troca na hora para o TalkBack ler o estado novo. */
    private fun switchRow(id: String, title: String, checked: Boolean, onChange: (Boolean) -> Unit): Row = Row(
        id = id,
        title = title,
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            val now = !checked
            onChange(now)
            replaceRow(switchRow(id, title, now, onChange))
        },
    )

    private fun repeatMode(player: Player): Int =
        RepeatModes.of(player.repeatMode, main.hub.state.getBoolean(PlaybackCommands.EXTRA_REPEAT_STOP))

    private fun chooseRepeat(player: Player) {
        val labels = RepeatModes.ORDER.map { getString(repeatLabel(it)) }
        val checked = RepeatModes.ORDER.indexOf(repeatMode(player))
        Dialogs.choose(requireContext(), getString(R.string.repeat_title), labels, checked) { which ->
            sendCommand(PlaybackCommands.SET_REPEAT, bundleOf(PlaybackCommands.ARG_MODE to RepeatModes.ORDER[which])) { message ->
                if (message.isNotEmpty()) announce(message, AnnounceKind.MODES)
            }
        }
    }

    /** De 0,25x a 3x, de 0,25 em 0,25, como no Windows; uma velocidade fora da lista não marca nenhuma. */
    private fun chooseSpeed(player: Player) {
        val labels = Shortcuts.SPEED_CHOICES.map(PlayerStateText::speedText)
        val checked = Shortcuts.speedChoiceIndex(player.playbackParameters.speed)
        Dialogs.choose(requireContext(), getString(R.string.speed_title), labels, checked) { which ->
            val speed = Shortcuts.SPEED_CHOICES[which]
            withPlayer { it.playbackParameters = it.playbackParameters.withSpeed(speed) }
            announce(getString(R.string.speed_button, PlayerStateText.speedText(speed)), AnnounceKind.SPEED)
        }
    }

    // --- Tom -----------------------------------------------------------------------

    /** A barra vai de -12 a +12 semitons; o meio é o tom original. */
    private fun pitchRow(semitones: Int): Row = Row(
        id = "pitch",
        title = getString(R.string.pitch_title),
        slider = RowSlider(
            steps = Shortcuts.PITCH_MAX - Shortcuts.PITCH_MIN,
            value = semitones.coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX) - Shortcuts.PITCH_MIN,
            state = PlayerStateText.pitchText(requireContext(), semitones),
        ) { progress -> setPitch(progress + Shortcuts.PITCH_MIN) },
        actions = listOf(RowAction(getString(R.string.shortcut_pitch_reset)) { setPitch(0) }),
    )

    private fun setPitch(semitones: Int) {
        val safe = semitones.coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX)
        withPlayer { it.playbackParameters = PlaybackParameters(it.playbackParameters.speed, Shortcuts.pitchScale(safe)) }
        replaceRow(pitchRow(safe))
    }

    // --- Salvar cópia com os efeitos atuais -----------------------------------------

    /** Enquanto a cópia anda, o detalhe diz quanto já foi, e tocar na linha oferece cancelar. */
    private fun saveCopyRow(): Row {
        val title = getString(R.string.effect_copy_title)
        val detail = EffectCopyRun.progress?.let { EffectCopyRun.progressText(requireContext(), it) }.orEmpty()
        return Row(
            id = "save_copy",
            title = title,
            detail = detail,
            clickLabel = title,
            onClick = { if (!EffectCopyFlow.reportRunning(main)) withCurrent { current -> EffectCopyFlow.open(main, current) } },
        )
    }

    // --- Temporizador ----------------------------------------------------------------

    private fun sleepText(state: Bundle): String {
        val endOfItem = state.getBoolean(PlaybackCommands.EXTRA_SLEEP_END_OF_ITEM, false)
        // Arredondados para cima: com 4 minutos e meio, ainda "faltam 5 minutos".
        val minutes = PlayerStateText.sleepMinutesLeft(state)
        return when {
            endOfItem -> getString(R.string.sleep_button_end_of_item)
            minutes != null -> if (minutes == 1) getString(R.string.sleep_button_left_one) else getString(R.string.sleep_button_left_many, minutes)
            else -> getString(R.string.sleep_button_off)
        }
    }

    /** Marca a próxima atualização para quando os minutos que faltam mudarem (eles são arredondados para cima). */
    private fun scheduleSleepTick(state: Bundle) {
        handler.removeCallbacks(sleepTick)
        if (isHidden || !isResumed) return
        val endAt = state.getLong(PlaybackCommands.EXTRA_SLEEP_AT, -1)
        if (endAt <= 0) return
        val leftMs = endAt - SystemClock.elapsedRealtime()
        if (leftMs <= 0) return
        handler.postDelayed(sleepTick, (leftMs - 1) % SleepTimer.ONE_MINUTE_MS + 1 + SLEEP_TICK_MARGIN_MS)
    }

    private fun chooseSleepTimer() {
        SleepTimerFlow.choose(
            requireContext(),
            main.hub.state,
            ::announce,
            cancel = { sendCommand(PlaybackCommands.SLEEP_CANCEL, onMessage = ::announce) },
            set = ::setSleepTimer,
        )
    }

    /** [minutes] igual a 0 pausa ao fim da faixa atual. */
    private fun setSleepTimer(minutes: Int) {
        sendCommand(PlaybackCommands.SLEEP_SET, bundleOf(PlaybackCommands.ARG_MINUTES to minutes), onMessage = ::announce)
    }

    /** O equalizador que vale agora: o próprio da playlist que toca, se ela tem um, ou o geral. */
    private fun equalizerText(): String {
        val choice = app.settings.effectiveEqualizer(main.hub.state.getString(PlaybackCommands.EXTRA_EQ_PLAYLIST))
        return if (choice.enabled) EqualizerLabels.presetName(requireContext(), app.equalizerPresets.resolve(choice.presetId))
        else getString(R.string.equalizer_button_off)
    }

    // --- Mídia atual -------------------------------------------------------------------

    private fun mediaRows(player: Player, state: Bundle): List<Row> {
        val item = player.currentMediaItem ?: return emptyList()
        val live = PlayerStateText.isLive(player)
        val rows = mutableListOf(Row(id = "media_heading", title = getString(R.string.player_options_media), heading = true))
        fun action(id: String, title: String, detail: String = "", open: Boolean = false, run: () -> Unit) {
            rows += Row(id = id, title = title, detail = detail, clickLabel = if (open) getString(R.string.open) else null, onClick = run)
        }
        if (!live) {
            val count = app.bookmarks.bookmarksFor(PlayerBookmarks.key(player)).size
            val bookmarks = if (count == 0) getString(R.string.bookmarks_detail_none) else count.toString()
            action("bookmarks", getString(R.string.bookmarks_title), bookmarks) { withMedia(::bookmarkOptions) }
            action("ab", getString(R.string.ab_title), abDetail(state)) { abOptions(main.hub.state) }
            if (hasChapters(item, state)) {
                action("chapters", getString(R.string.chapters_title), open = true) { main.push(ChaptersFragment()) }
            }
            // O menu SponsorBlock do Windows, nos vídeos do YouTube.
            if (SponsorBlockActions.available(main, state)) action("sponsorblock", getString(R.string.sb_title)) { SponsorBlockActions.showMenu(main) }
        }
        val audioLabels = state.getStringArray(PlaybackCommands.EXTRA_AUDIO_TRACK_LABELS).orEmpty()
        if (audioLabels.size > 1 && state.getString(PlaybackCommands.EXTRA_AUDIO_TRACK_MEDIA) == item.mediaId) {
            val current = audioLabels.getOrNull(state.getInt(PlaybackCommands.EXTRA_AUDIO_TRACK_SELECTED, -1)).orEmpty()
            action("local_audio_track", getString(R.string.audio_track_title), current, open = true) {
                chooseAudioTrack()
            }
        }
        // Os detalhes e a transcrição de um vídeo do YouTube, como no Windows.
        YouTubeVideoActions.playerOptions(main, item).forEachIndexed { index, (label, run) -> action("youtube_$index", label, run = run) }
        TrackActions.entryOf(item)?.let { entry ->
            action("add_to_playlist", getString(R.string.add_to_playlist)) { PlaylistPicker.add(this, listOf(entry)) }
        }
        rows += currentItemRows(item)
        // Os comentários e, numa live, o chat ao vivo do vídeo que está tocando.
        KeyTubeAccountActions.videoIdOf(item)?.let { videoId ->
            val name = MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }
            action("comments", getString(R.string.comments_open), open = true) { CommentsFragment.openVideo(main, videoId, name) }
            if (player.isCurrentMediaItemLive || MediaItems.isLiveStream(item)) {
                action("live_chat", getString(R.string.live_chat_open), open = true) { LiveChatFragment.open(main, videoId, name) }
            }
        }
        // A letra (sincronizada, quando há) e as tags do arquivo, como no Windows; uma rádio ou live não tem letra.
        if (!live) {
            action("lyrics", getString(R.string.lyrics_title), open = true) { if (main.visibleFragment() !is LyricsFragment) main.push(LyricsFragment()) }
        }
        TagEditorFragment.targetOf(item)?.let { target ->
            action("tags", getString(R.string.tags_edit), open = true) { TagEditorFragment.open(main, listOf(target)) }
        }
        action("info", getString(R.string.track_info)) {
            withPlayer { current ->
                val now = current.currentMediaItem ?: return@withPlayer
                TrackActions.showInfo(this, now, current.duration.takeIf { it != C.TIME_UNSET })
            }
        }
        return rows
    }

    /**
     * As ações da faixa que valem para o que está tocando, como o menu Reprodução do Windows:
     * favorito e avaliação; na mídia do YouTube, a rádio e, com a conta, curtir e a playlist do
     * YouTube Music; baixar; e copiar e compartilhar o link. Cada uma age no que toca na hora.
     */
    private fun currentItemRows(item: MediaItem): List<Row> = buildList {
        if (LibraryMarkActions.applies(item)) {
            val marks = app.libraryMarks.marks
            // O estado vem das marcas depois da troca (não de virar a chave), e a mensagem é falada como no Ctrl+D.
            add(
                Row(
                    id = "favorite",
                    title = getString(R.string.info_favorite),
                    clickLabel = getString(R.string.prefs_switch),
                    checked = marks.isFavorite(item.mediaId),
                    onClick = {
                        withCurrent { current ->
                            announce(LibraryMarkActions.toggleFavorite(requireContext(), current))
                            shown = null
                            refresh()
                        }
                    },
                ),
            )
            add(
                Row(
                    id = "rating",
                    title = getString(R.string.marks_rating_title),
                    detail = LibraryMarkActions.ratingText(requireContext(), marks.rating(item.mediaId)),
                    clickLabel = getString(R.string.prefs_change),
                    onClick = {
                        withCurrent { current ->
                            LibraryMarkActions.chooseRating(requireContext(), current) { message ->
                                announce(message)
                                refresh()
                            }
                        }
                    },
                ),
            )
        }
        if (KeyTubeAccountActions.videoIdOf(item) != null) {
            add(actionRow("yt_radio", getString(R.string.yt_radio_start)) { withCurrent { KeyTubeAccountActions.startRadio(main, it) } })
            if (app.keyTubeAccount.isSignedIn) {
                add(actionRow("yt_like", getString(R.string.yt_like)) {
                    withCurrent { KeyTubeAccountActions.rateCurrent(main, it, YouTubeMusicAccount.Like.LIKE) }
                })
                add(actionRow("yt_rate", getString(R.string.yt_rate)) {
                    withCurrent { KeyTubeAccountActions.chooseOtherRating(main, it, current = true) }
                })
                add(actionRow("yt_add_to_playlist", getString(R.string.yt_add_to_playlist)) { withCurrent { KeyTubeAccountActions.addCurrentToPlaylist(main, it) } })
            }
        }
        if (MediaDownloads.requestOf(item) != null) {
            add(
                actionRow("download", getString(R.string.media_download)) {
                    withCurrent { current -> MediaDownloads.requestOf(current)?.let { DownloadActions.request(main, it) } }
                },
            )
        }
        if (ConversionInput.addressOf(item) != null) {
            add(actionRow("convert", getString(R.string.conversion_title)) {
                withCurrent { current -> ConversionFragment.open(main, current) }
            })
        }
        if (TrackActions.webLinkOf(item) != null) {
            add(actionRow("copy_link", getString(R.string.link_copy)) { withCurrent { TrackActions.copyLink(main, it, current = true) } })
            add(actionRow("share_link", getString(R.string.link_share)) { withCurrent { TrackActions.shareLink(main, it) } })
        }
    }

    /** Uma linha cujo título já é a ação: o toque duplo do TalkBack diz o mesmo nome. */
    private fun actionRow(id: String, title: String, run: () -> Unit): Row = Row(id = id, title = title, clickLabel = title, onClick = run)

    /** Roda [block] com o item que está tocando agora; sem nada, avisa. */
    private fun withCurrent(block: (MediaItem) -> Unit) {
        withMedia { player -> player.currentMediaItem?.let(block) }
    }

    /** Como [withPlayer], mas avisa quando não há nada na fila. */
    private fun withMedia(block: (Player) -> Unit) {
        withPlayer { player ->
            if (player.mediaItemCount == 0) announce(getString(R.string.nothing_playing)) else block(player)
        }
    }

    private fun chooseAudioTrack() {
        val state = main.hub.state
        val labels = state.getStringArray(PlaybackCommands.EXTRA_AUDIO_TRACK_LABELS).orEmpty()
        val current = main.hub.controller?.currentMediaItem ?: return
        if (labels.size < 2 || state.getString(PlaybackCommands.EXTRA_AUDIO_TRACK_MEDIA) != current.mediaId) {
            announce(getString(R.string.audio_track_unavailable))
            return
        }
        val revision = state.getInt(PlaybackCommands.EXTRA_AUDIO_TRACK_REVISION, -1)
        val selected = state.getInt(PlaybackCommands.EXTRA_AUDIO_TRACK_SELECTED, -1)
        Dialogs.choose(requireContext(), getString(R.string.audio_track_title), labels.toList(), selected) { index ->
            sendCommand(
                PlaybackCommands.SET_LOCAL_AUDIO_TRACK,
                bundleOf(PlaybackCommands.ARG_AUDIO_TRACK_REVISION to revision, PlaybackCommands.ARG_INDEX to index),
                onMessage = ::announce,
            )
        }
    }

    private fun bookmarkOptions(player: Player) {
        val count = app.bookmarks.bookmarksFor(PlayerBookmarks.key(player)).size
        val labels = listOf(
            getString(R.string.bookmark_new_here),
            getString(R.string.bookmark_previous),
            getString(R.string.bookmark_next),
            getString(R.string.bookmarks_button, count),
        )
        Dialogs.choose(requireContext(), getString(R.string.bookmarks_title), labels) { which ->
            when (which) {
                0 -> withMedia { PlayerBookmarks.add(main, it) }
                1 -> withMedia { PlayerBookmarks.jump(main, it, forward = false) }
                2 -> withMedia { PlayerBookmarks.jump(main, it, forward = true) }
                else -> main.push(BookmarksFragment())
            }
        }
    }

    /**
     * Se a mídia tem capítulos: os de um arquivo são lidos quando ela começa e chegam no
     * estado. Os de um vídeo do YouTube só são buscados quando pedidos, então ali a linha fica.
     */
    private fun hasChapters(item: MediaItem, state: Bundle): Boolean {
        if (KeyTubeAccountActions.videoIdOf(item) != null) return true
        if (state.getString(PlaybackCommands.EXTRA_CHAPTERS_MEDIA) != item.mediaId) return false
        return state.getStringArray(PlaybackCommands.EXTRA_CHAPTER_TITLES).orEmpty().isNotEmpty() ||
            state.getBoolean(PlaybackCommands.EXTRA_CHAPTERS_LOADING, false)
    }

    /** O estado da repetição A-B no detalhe da linha, sem repetir o nome dela. */
    private fun abDetail(state: Bundle): String {
        val start = state.getLong(PlaybackCommands.EXTRA_AB_START, -1)
        val end = state.getLong(PlaybackCommands.EXTRA_AB_END, -1)
        val pending = state.getLong(PlaybackCommands.EXTRA_AB_PENDING, -1)
        return when {
            start >= 0 && end >= 0 -> getString(R.string.ab_detail_looping, PositionText.format(start), PositionText.format(end))
            pending >= 0 -> getString(R.string.ab_detail_pending, PositionText.format(pending))
            else -> getString(R.string.ab_detail_off)
        }
    }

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

    private companion object {
        /** Um pouco depois da virada do minuto, para o número já ter mudado. */
        const val SLEEP_TICK_MARGIN_MS = 200L
    }
}
