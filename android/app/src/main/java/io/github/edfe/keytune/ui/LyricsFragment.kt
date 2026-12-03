package io.github.edfe.keytune.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.View
import androidx.core.content.getSystemService
import androidx.media3.common.C
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Lrc
import io.github.edfe.keytune.core.LyricsMatch
import io.github.edfe.keytune.lyrics.LyricsService
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job

/**
 * A letra do que está tocando, como o painel de letras do Windows. Abre pelo Mais opções
 * do player. Cada linha da letra é uma linha da lista, que o TalkBack lê uma por vez.
 *
 * Com a letra sincronizada, a linha que está sendo cantada diz "Tocando agora", um toque
 * duplo numa linha vai para aquele trecho, e com **Ler a linha atual** ligado o TalkBack
 * fala cada linha quando ela começa. A letra acompanha a troca de faixa sozinha.
 */
class LyricsFragment : ListScreen() {
    private val handler = Handler(Looper.getMainLooper())
    private var trackKey: Pair<String, String>? = null
    private var lookup: Job? = null
    private var result: LyricsService.Result? = null
    private var lineRows: List<Row> = emptyList()
    private var currentIndex: Int? = null
    /** Depois de uma falha sem internet, a mesma faixa só é buscada de novo sozinha depois disto. */
    private var retryNotBefore = 0L

    override val screenTitle: String get() = getString(R.string.lyrics_title)

    private val ticker = object : Runnable {
        override fun run() {
            follow(announceLine = true)
            handler.postDelayed(this, SYNC_INTERVAL_MS)
        }
    }

    private val playerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_MEDIA_METADATA_CHANGED, Player.EVENT_TIMELINE_CHANGED)) {
                loadForCurrent(force = false)
            }
        }
    }

    private val connectionListener: (androidx.media3.session.MediaController) -> Unit = { loadForCurrent(force = false) }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setActions(
            listOf(
                ScreenAction(getString(R.string.lyrics_copy_all)) { copyAll() },
                ScreenAction(getString(R.string.lyrics_search_again)) { loadForCurrent(force = true) },
            ),
        )
        main.hub.addPlayerListener(playerListener)
        main.hub.addConnectionListener(connectionListener)
        loadForCurrent(force = false)
    }

    override fun onDestroyView() {
        handler.removeCallbacks(ticker)
        main.hub.removePlayerListener(playerListener)
        main.hub.removeConnectionListener(connectionListener)
        super.onDestroyView()
    }

    override fun onResume() {
        super.onResume()
        startTicker()
    }

    override fun onPause() {
        handler.removeCallbacks(ticker)
        super.onPause()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (hidden) handler.removeCallbacks(ticker) else startTicker()
    }

    private fun startTicker() {
        handler.removeCallbacks(ticker)
        if (!isHidden && result?.synced == true) handler.post(ticker)
    }

    // --- Busca -----------------------------------------------------------------

    /** O artista e o título do que toca, com as tags que o player leu do arquivo. */
    private fun currentTrack(): Pair<String, String>? {
        val player = main.hub.controller ?: return null
        if (player.mediaItemCount == 0) return null
        val metadata = player.mediaMetadata
        val title = MediaItems.label(metadata)
        // Uma rádio sem o nome da música só traz o nome da própria rádio.
        if (metadata.mediaType == MediaMetadata.MEDIA_TYPE_RADIO_STATION && metadata.title?.toString() == metadata.station?.toString()) {
            return "" to ""
        }
        return LyricsMatch.artistAndTitle(metadata.artist?.toString(), title)
    }

    private fun loadForCurrent(force: Boolean) {
        if (!isViewReady) return
        val track = currentTrack()
        if (track == null) {
            trackKey = null
            show(getString(R.string.nothing_playing))
            return
        }
        val key = track.first.lowercase() to track.second.lowercase()
        if (!force && key == trackKey) return
        if (!force && key == failedKey && SystemClock.elapsedRealtime() < retryNotBefore) return
        trackKey = key
        val (artist, title) = track
        setHeading(heading(artist, title))
        if (artist.isEmpty() && title.isEmpty()) {
            show(getString(R.string.lyrics_incomplete_info))
            return
        }
        if (!force) cache[key]?.let { cached ->
            apply(cached, artist, title)
            return
        }
        show(getString(R.string.lyrics_searching))
        val duration = main.hub.controller?.duration?.takeIf { it != C.TIME_UNSET && it > 0 }
        lookup?.cancel()
        lookup = background(
            work = {
                LyricsService.fetch(artist, title, duration) {
                    handler.post { if (isViewReady && trackKey == key) show(getString(R.string.lyrics_searching_youtube)) }
                }
            },
        ) { found ->
            if (trackKey != key) return@background
            if (found.status != LyricsService.Status.NETWORK_ERROR) cache[key] = found
            apply(found, artist, title)
        }
    }

    private fun apply(found: LyricsService.Result, artist: String, title: String) {
        val query = "$artist $title".trim()
        when (found.status) {
            LyricsService.Status.FOUND -> showLyrics(found)
            LyricsService.Status.INSTRUMENTAL -> show(getString(R.string.lyrics_instrumental))
            LyricsService.Status.NETWORK_ERROR -> {
                failedKey = trackKey
                trackKey = null
                retryNotBefore = SystemClock.elapsedRealtime() + NETWORK_RETRY_MS
                show(getString(R.string.lyrics_network_error, query))
            }
            LyricsService.Status.NOT_FOUND -> show(getString(R.string.lyrics_not_found, query))
        }
    }

    private fun heading(artist: String, title: String): String = when {
        title.isNotEmpty() && artist.isNotEmpty() -> getString(R.string.lyrics_heading, "$title, $artist")
        title.isNotEmpty() -> getString(R.string.lyrics_heading, title)
        else -> getString(R.string.lyrics_title)
    }

    /** Uma mensagem no lugar da letra (buscando, não achou, sem internet). */
    private fun show(message: String) {
        result = null
        lineRows = emptyList()
        currentIndex = null
        handler.removeCallbacks(ticker)
        showRows(emptyList(), message)
        announce(message)
    }

    // --- A letra ---------------------------------------------------------------

    private fun showLyrics(found: LyricsService.Result) {
        result = found
        currentIndex = null
        val source = when (found.source) {
            LyricsService.Source.YOUTUBE_MUSIC -> getString(R.string.lyrics_source_youtube)
            else -> getString(if (found.synced) R.string.lyrics_source_lrclib_synced else R.string.lyrics_source_lrclib)
        }
        val unknown = getString(R.string.lyrics_unknown)
        val sourceLine = getString(
            R.string.lyrics_source_line,
            source,
            found.foundTitle.ifEmpty { unknown },
            found.foundArtist.ifEmpty { unknown },
        )
        // A letra simples mantém a ordem dos versos; as linhas em branco entre estrofes saem.
        val lines = if (found.synced) found.lines else found.lines.filter { it.text.isNotEmpty() }
        lineRows = lines.mapIndexed { index, line -> lineRow(index, line, current = false) }
        val header = buildList {
            if (found.synced) add(readLineRow())
            add(Row(id = "source", title = sourceLine, heading = true))
        }
        val focus = if (found.synced) lyricIndexNow()?.takeIf { it >= 0 } else null
        showRows(header + lineRows, getString(R.string.lyrics_not_found_short), focus?.let { header.size + it })
        follow(announceLine = false)
        startTicker()
        announce(getString(if (found.synced) R.string.lyrics_found_synced else R.string.lyrics_found, lines.size))
    }

    private fun readLineRow(): Row {
        val enabled = app.settings.lyricsReadCurrentLine
        return Row(
            id = "read_line",
            title = getString(R.string.lyrics_read_line),
            detail = getString(R.string.lyrics_read_line_help),
            clickLabel = getString(R.string.prefs_switch),
            checked = enabled,
            onClick = {
                app.settings.lyricsReadCurrentLine = !enabled
                replaceRow(readLineRow())
            },
        )
    }

    private fun lineRow(index: Int, line: Lrc.Line, current: Boolean): Row {
        val synced = result?.synced == true
        val text = line.text.ifEmpty { getString(R.string.lyrics_no_words) }
        return Row(
            id = "line_$index",
            title = text,
            detail = if (current) getString(R.string.lyrics_now) else "",
            clickLabel = if (synced) getString(R.string.lyrics_go_to_line) else null,
            onClick = if (synced) ({ seekTo(line.timeMs) }) else null,
        )
    }

    private fun seekTo(timeMs: Long) {
        main.hub.run { player -> player.seekTo(timeMs) }
    }

    /** O índice da linha cantada agora, um pouco antes do tempo dela, como no Windows. */
    private fun lyricIndexNow(): Int? {
        val found = result?.takeIf { it.synced } ?: return null
        val player = main.hub.controller ?: return null
        if (player.mediaItemCount == 0) return null
        return Lrc.lineIndexAt(found.lines, player.currentPosition + SYNC_LEAD_MS)
    }

    /** Marca a linha cantada agora e, se for o caso, fala o texto dela. O foco não muda. */
    private fun follow(announceLine: Boolean) {
        if (!isViewReady) return
        val found = result?.takeIf { it.synced } ?: return
        val index = lyricIndexNow() ?: return
        if (index == currentIndex) return
        val previous = currentIndex
        currentIndex = index
        previous?.takeIf { it >= 0 }?.let { old -> found.lines.getOrNull(old)?.let { replaceRow(lineRow(old, it, current = false)) } }
        if (index >= 0) {
            val line = found.lines[index]
            replaceRow(lineRow(index, line, current = true))
            if (announceLine && app.settings.lyricsReadCurrentLine && line.text.isNotEmpty()) announce(line.text)
        }
    }

    private fun copyAll() {
        val found = result
        if (found == null || found.lines.isEmpty()) {
            announce(getString(R.string.lyrics_nothing_to_copy))
            return
        }
        val text = found.lines.joinToString("\n") { it.text }
        val clipboard = requireContext().getSystemService<ClipboardManager>() ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText(getString(R.string.lyrics_title), text))
        announce(getString(R.string.lyrics_copied), AnnounceKind.CONFIRMATIONS)
    }

    companion object {
        private const val SYNC_INTERVAL_MS = 250L
        private const val SYNC_LEAD_MS = 200L
        private const val NETWORK_RETRY_MS = 30_000L

        /** As letras já achadas, para reabrir a tela sem buscar de novo. */
        private val cache = object : LinkedHashMap<Pair<String, String>, LyricsService.Result>(16, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Pair<String, String>, LyricsService.Result>?) = size > 30
        }
        private var failedKey: Pair<String, String>? = null
    }
}
