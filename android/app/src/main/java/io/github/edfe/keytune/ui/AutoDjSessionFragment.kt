package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDjFallbackReason
import io.github.edfe.keytune.core.AutoDjSessionMark
import io.github.edfe.keytune.core.AutoDjSessionView
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands
import java.util.Locale

/**
 * A sessão AutoDJ que está tocando, como a aba da sessão no KeyTune para Windows: no alto,
 * o que o AutoDJ está fazendo, de qual playlist a sessão veio, quantas faixas estão
 * preparadas e como vai ser a próxima transição; depois, cada faixa da fila, marcada como
 * tocada, tocando, próxima ou preparada. As ações trocam a próxima, recalculam a sequência,
 * pausam ou retomam a preparação e encerram a sessão (a fila fica como está).
 */
class AutoDjSessionFragment : ListScreen() {
    override val screenTitle: String
        get() = sessionState()?.getString(PlaybackCommands.SESSION_SOURCE)?.let { getString(R.string.autodj_session_title, it) }
            ?: getString(R.string.autodj_session_open)

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_MEDIA_METADATA_CHANGED)) {
                refresh()
            }
        }
    }
    private val stateListener: (Bundle) -> Unit = { refresh() }
    private val connectionListener: (MediaController) -> Unit = { refresh() }

    /** O que a tela mostrou por último: o estado do serviço muda por muitos motivos, e a lista só é refeita quando o texto dela muda. */
    private var shown: List<String>? = null

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        main.hub.addPlayerListener(listener)
        main.hub.addStateListener(stateListener)
        main.hub.addConnectionListener(connectionListener)
        if (main.hub.controller == null) showRows(emptyList(), getString(R.string.loading))
    }

    override fun onDestroyView() {
        shown = null
        main.hub.removePlayerListener(listener)
        main.hub.removeStateListener(stateListener)
        main.hub.removeConnectionListener(connectionListener)
        super.onDestroyView()
    }

    private fun sessionState(): Bundle? = main.hub.state.getBundle(PlaybackCommands.EXTRA_AUTODJ_SESSION)

    private fun refresh() {
        if (!isViewReady) return
        val player = main.hub.controller ?: return
        val state = sessionState()
        if (state == null) {
            if (shown == emptyList<String>()) return
            shown = emptyList()
            setHeading(getString(R.string.autodj_session_open))
            setActions(emptyList())
            showRows(emptyList(), getString(R.string.autodj_session_none))
            return
        }
        val paused = state.getBoolean(PlaybackCommands.SESSION_PAUSED)
        val count = player.mediaItemCount
        val current = player.currentMediaItemIndex
        val prepared = (count - current - 1).coerceAtLeast(0)
        val status = Row(
            id = "status",
            title = getString(
                R.string.autodj_session_summary,
                activityText(state),
                state.getString(PlaybackCommands.SESSION_SOURCE).orEmpty(),
                prepared,
                state.getInt(PlaybackCommands.SESSION_REMAINING),
            ),
            detail = nextTransitionText(state, hasNext = current + 1 < count),
        )
        val analyzed = state.getStringArrayList(PlaybackCommands.SESSION_ANALYZED).orEmpty().toSet()
        val rows = (0 until count).map { index ->
            val item = player.getMediaItemAt(index)
            val title = MediaItems.label(item.mediaMetadata).ifEmpty { getString(R.string.untitled) }
            Row(
                id = "item_$index",
                title = title,
                detail = markText(AutoDjSessionView.mark(index, current), state, item.mediaId in analyzed),
                clickLabel = getString(R.string.play),
                onClick = { playAt(index) },
                actions = TrackActions.base(this, item, play = { playAt(index) }, inQueue = true),
            )
        }
        val all = listOf(status) + rows
        val text = listOf(screenTitle, paused.toString()) + all.map { "${it.title}\n${it.detail}" }
        if (text == shown) return
        shown = text
        setHeading(screenTitle)
        setActions(
            listOf(
                ScreenAction(getString(R.string.autodj_session_replace_next)) { command(PlaybackCommands.AUTODJ_SESSION_NEXT) },
                ScreenAction(getString(R.string.autodj_session_recalculate)) { command(PlaybackCommands.AUTODJ_SESSION_RECALCULATE) },
                ScreenAction(getString(if (paused) R.string.autodj_session_resume else R.string.autodj_session_pause)) {
                    command(PlaybackCommands.AUTODJ_SESSION_PREPARATION)
                },
                ScreenAction(getString(R.string.autodj_session_end)) { command(PlaybackCommands.AUTODJ_SESSION_END) },
            ),
        )
        showRows(all, getString(R.string.queue_empty))
    }

    private fun command(action: String) = sendCommand(action, onMessage = ::announce)

    private fun playAt(index: Int) {
        withPlayer {
            if (index !in 0 until it.mediaItemCount) return@withPlayer
            it.seekToDefaultPosition(index)
            if (it.playbackState == Player.STATE_IDLE) it.prepare()
            it.play()
        }
    }

    private fun activityText(state: Bundle): String = getString(
        when (state.getString(PlaybackCommands.SESSION_ACTIVITY)) {
            "PAUSED" -> R.string.autodj_session_activity_paused
            "ANALYZING" -> R.string.autodj_session_activity_analyzing
            else -> if (state.getBoolean(PlaybackCommands.SESSION_PAUSED)) R.string.autodj_session_activity_paused else R.string.autodj_session_activity_active
        },
    )

    /** A próxima transição como o Windows diz: as batidas, o ajuste de tempo, os vocais e o volume, ou o motivo de ser comum. */
    private fun nextTransitionText(state: Bundle, hasNext: Boolean): String {
        if (!hasNext) return getString(R.string.autodj_next_waiting)
        if (state.getString(PlaybackCommands.SESSION_NEXT_ID) == null) {
            return when {
                state.getString(PlaybackCommands.SESSION_ACTIVITY) == "ANALYZING" -> getString(R.string.autodj_next_analyzing)
                state.getBoolean(PlaybackCommands.SESSION_PAUSED) -> getString(R.string.autodj_next_plain, getString(R.string.autodj_reason_paused))
                else -> getString(R.string.autodj_next_plain, getString(R.string.autodj_reason_no_analysis))
            }
        }
        if (state.getBoolean(PlaybackCommands.SESSION_FALLBACK)) {
            return getString(R.string.autodj_next_plain, reasonText(state.getString(PlaybackCommands.SESSION_REASON).orEmpty()))
        }
        val parts = mutableListOf(getString(R.string.autodj_next_beats, state.getInt(PlaybackCommands.SESSION_BEATS)))
        val outgoing = state.getDouble(PlaybackCommands.SESSION_OUT_BPM)
        val incoming = state.getDouble(PlaybackCommands.SESSION_IN_BPM)
        if (outgoing > 0 && incoming > 0) parts += getString(R.string.autodj_next_bpm, decimal(outgoing), decimal(incoming))
        val tempo = AutoDjSessionView.tempoPercent(state.getDouble(PlaybackCommands.SESSION_TEMPO, 1.0))
        if (tempo != 0.0) parts += getString(R.string.autodj_next_tempo, String.format(Locale.getDefault(), "%+.1f%%", tempo))
        if (state.getBoolean(PlaybackCommands.SESSION_VOCALS)) parts += getString(R.string.autodj_next_vocals)
        val gain = state.getDouble(PlaybackCommands.SESSION_GAIN)
        if (gain != 0.0) parts += getString(R.string.autodj_next_gain, decimal(gain))
        return parts.joinToString(" ")
    }

    private fun reasonText(reason: String): String = getString(
        when (AutoDjSessionView.fallbackReason(reason)) {
            AutoDjFallbackReason.LOW_CONFIDENCE -> R.string.autodj_reason_confidence
            AutoDjFallbackReason.TEMPO -> R.string.autodj_reason_tempo
            AutoDjFallbackReason.SHORT_BEAT_GRID -> R.string.autodj_reason_beats
            AutoDjFallbackReason.NO_ENTRY -> R.string.autodj_reason_entry
            AutoDjFallbackReason.TRUNCATED -> R.string.autodj_reason_truncated
            AutoDjFallbackReason.INCOMPATIBLE -> R.string.autodj_reason_incompatible
        },
    )

    private fun markText(mark: AutoDjSessionMark, state: Bundle, analyzed: Boolean): String = when (mark) {
        AutoDjSessionMark.PLAYED -> getString(R.string.autodj_mark_played)
        AutoDjSessionMark.PLAYING -> getString(R.string.autodj_mark_playing)
        AutoDjSessionMark.NEXT -> when {
            state.getString(PlaybackCommands.SESSION_NEXT_ID) == null ->
                getString(if (state.getString(PlaybackCommands.SESSION_ACTIVITY) == "ANALYZING") R.string.autodj_mark_next_analyzing else R.string.autodj_mark_next_plain)
            state.getBoolean(PlaybackCommands.SESSION_FALLBACK) -> getString(R.string.autodj_mark_next_plain)
            else -> getString(R.string.autodj_mark_next_beats, state.getInt(PlaybackCommands.SESSION_BEATS))
        }
        AutoDjSessionMark.PREPARED -> getString(if (analyzed) R.string.autodj_mark_prepared_analyzed else R.string.autodj_mark_prepared_pending)
    }

    private fun decimal(value: Double): String = String.format(Locale.getDefault(), "%.1f", value)
}
