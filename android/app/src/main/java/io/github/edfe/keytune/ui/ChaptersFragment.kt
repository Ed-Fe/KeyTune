package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.playback.MediaItems
import io.github.edfe.keytune.playback.PlaybackCommands

/**
 * Os capítulos da mídia que está tocando, como a lista do `Ctrl+Alt+P` no Windows: o nome e
 * o início de cada um, já no que está tocando. Tocar num capítulo vai direto para ele e
 * fecha a lista. No alto, o anterior e o próximo, para andar sem abrir a lista inteira.
 */
class ChaptersFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.chapters_title)

    private var shownKey: String? = null

    private val stateListener: (Bundle) -> Unit = { main.hub.controller?.let(::refresh) }
    private val playerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION)) refresh(player)
        }
    }
    private val connectionListener: (MediaController) -> Unit = { refresh(it) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        main.hub.addPlayerListener(playerListener)
        main.hub.addStateListener(stateListener)
        main.hub.addConnectionListener(connectionListener)
        // Os capítulos de um vídeo do YouTube só vêm quando pedidos.
        sendCommand(PlaybackCommands.CHAPTERS_REQUEST) { message -> if (message.isNotEmpty()) announce(message) }
    }

    override fun onDestroyView() {
        main.hub.removePlayerListener(playerListener)
        main.hub.removeStateListener(stateListener)
        main.hub.removeConnectionListener(connectionListener)
        super.onDestroyView()
    }

    private fun refresh(player: Player) {
        if (!isViewReady) return
        val state = main.hub.state
        val mediaId = player.currentMediaItem?.mediaId
        val forThis = state.getString(PlaybackCommands.EXTRA_CHAPTERS_MEDIA) == mediaId
        val titles = if (forThis) state.getStringArray(PlaybackCommands.EXTRA_CHAPTER_TITLES).orEmpty() else emptyArray()
        val starts = if (forThis) state.getLongArray(PlaybackCommands.EXTRA_CHAPTER_STARTS) ?: LongArray(0) else LongArray(0)
        val loading = forThis && state.getBoolean(PlaybackCommands.EXTRA_CHAPTERS_LOADING, false)
        val key = "$mediaId|${titles.size}|$loading"
        // A lista só é refeita quando muda; o estado chega a cada aviso do player.
        if (key == shownKey) return
        shownKey = key
        setHeading(MediaItems.label(player.mediaMetadata).ifEmpty { getString(R.string.nothing_playing) })
        if (titles.isEmpty()) {
            showRows(emptyList(), getString(if (loading) R.string.chapters_loading else R.string.chapters_none))
            return
        }
        val current = starts.indexOfLast { it <= player.currentPosition }.coerceAtLeast(0)
        // O TalkBack diz o que o toque duplo faz, como nas linhas dos capítulos.
        val go = getString(R.string.chapter_go)
        val rows = mutableListOf(
            Row(id = "previous", title = getString(R.string.chapter_previous), clickLabel = go, onClick = { send(PlaybackCommands.CHAPTER_PREVIOUS) }),
            Row(id = "next", title = getString(R.string.chapter_next), clickLabel = go, onClick = { send(PlaybackCommands.CHAPTER_NEXT) }),
            Row(id = "list", title = getString(R.string.chapters_count, titles.size), heading = true),
        )
        titles.forEachIndexed { index, title ->
            rows += Row(
                id = "chapter_$index",
                title = title,
                detail = PositionText.format(starts.getOrElse(index) { 0L }) +
                    if (index == current) ", " + getString(R.string.chapter_current) else "",
                clickLabel = getString(R.string.chapter_go),
                onClick = {
                    // A lista fecha na hora; o aviso do capítulo chega depois, na janela.
                    val window = main
                    window.hub.send(PlaybackCommands.CHAPTER_GO, bundleOf(PlaybackCommands.ARG_INDEX to index), window::announce)
                    parentFragmentManager.popBackStack()
                },
            )
        }
        showRows(rows, "", focusIndex = HEADER_ROWS + current)
    }

    private fun send(action: String) = sendCommand(action) { message -> announce(message) }

    private companion object {
        /** O anterior, o próximo e o cabeçalho, antes do primeiro capítulo. */
        const val HEADER_ROWS = 3
    }
}
