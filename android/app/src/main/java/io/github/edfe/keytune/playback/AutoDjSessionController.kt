package io.github.edfe.keytune.playback

import android.content.Context
import android.os.Bundle
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDjSessionPool
import io.github.edfe.keytune.data.PlaylistStore

/**
 * A sessão AutoDJ de uma playlist, como o "Reproduzir playlist com AutoDJ" do KeyTune para
 * Windows: a playlist não muda; a fila recebe a faixa de onde começa e até cinco seguintes,
 * o [AutoDjEngine] escolhe entre elas a melhor próxima e prepara a transição, e a cada troca
 * a fila ganha mais da playlist. Vale com o AutoDJ desligado nas Preferências.
 *
 * Encerrar a sessão deixa a fila como está. Trocar a fila inteira (tocar outra coisa)
 * também encerra, em silêncio. Só a linha principal mexe aqui.
 */
internal class AutoDjSessionController(
    private val context: Context,
    private val player: Player,
    private val engine: AutoDjEngine,
    private val playlists: PlaylistStore,
    private val changed: () -> Unit,
    /** O que cada item ganha antes de entrar na fila (a legenda ao lado do vídeo, para "Ler legendas"). */
    private val prepare: (MediaItem) -> MediaItem = { it },
) {
    private var pool: AutoDjSessionPool<MediaItem>? = null
    private var sourceTitle = ""
    /** O que a sessão pôs na fila: quando nada disso sobra, a fila virou outra. */
    private val members = mutableSetOf<String>()

    val isActive: Boolean get() = pool != null

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            if (!isActive) return
            topUp()
            changed()
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            if (!isActive || reason != Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) return
            if ((0 until player.mediaItemCount).none { player.getMediaItemAt(it).mediaId in members }) finish()
            changed()
        }
    }

    init {
        player.addListener(listener)
        engine.onChanged = { if (isActive) changed() }
    }

    /** O aleatório e a repetição de antes da sessão, para voltarem ao fim dela. */
    private var savedModes: Pair<Boolean, Int>? = null

    /** O aleatório e a repetição (do player) que voltam quando a sessão acabar; null sem sessão. */
    val modesAfterSession: Pair<Boolean, Int>? get() = savedModes

    /**
     * A repetição escolhida durante a sessão: a sessão segue sem repetição, como no Windows,
     * e [playerRepeatMode] passa a ser o que volta ao fim dela. `false` sem sessão.
     */
    fun setRepeatAfterSession(playerRepeatMode: Int): Boolean {
        val saved = savedModes ?: return false
        savedModes = saved.first to playerRepeatMode
        return true
    }

    /** Começa a sessão com a playlist [playlistId], a partir da faixa [startIndex]. */
    fun start(playlistId: String, startIndex: Int): String {
        val playlist = playlists.get(playlistId) ?: return context.getString(R.string.playlist_missing_file)
        val items = playlist.entries.map { MediaItems.inPlaylist(MediaItems.fromLocation(it.location, it.title), playlistId) }
        if (items.size < 2) return context.getString(R.string.autodj_session_too_short)
        val newPool = AutoDjSessionPool(items, startIndex)
        pool = newPool
        sourceTitle = playlist.name
        engine.forceEnabled = true
        engine.preparationPaused = false
        val first = listOf(newPool.seed) + newPool.topUp(0)
        members.clear()
        first.forEach { members += it.mediaId }
        // Como no Windows, a sessão toca na ordem dela, sem aleatório nem repetição; os da
        // pessoa voltam quando a sessão acaba.
        if (savedModes == null) savedModes = player.shuffleModeEnabled to player.repeatMode
        player.shuffleModeEnabled = false
        player.repeatMode = Player.REPEAT_MODE_OFF
        player.setMediaItems(first.map(prepare), 0, C.TIME_UNSET)
        player.prepare()
        player.play()
        changed()
        return context.getString(R.string.autodj_session_started)
    }

    /** Trocar a próxima: ela volta para o fim da playlist e outra entra no lugar. */
    fun replaceNext(): String {
        val current = pool ?: return context.getString(R.string.autodj_session_none)
        val index = player.currentMediaItemIndex + 1
        if (index >= player.mediaItemCount) return context.getString(R.string.autodj_session_no_alternative)
        val next = player.getMediaItemAt(index)
        if (!current.replaceNext(next)) return context.getString(R.string.autodj_session_no_alternative)
        player.removeMediaItem(index)
        topUp()
        engine.refresh()
        return context.getString(R.string.autodj_session_replacing)
    }

    /** Recalcular a sequência: as preparadas voltam para a playlist e a fila é preparada de novo. */
    fun recalculate(): String {
        val current = pool ?: return context.getString(R.string.autodj_session_none)
        val start = player.currentMediaItemIndex + 1
        val count = player.mediaItemCount
        val prepared = (start until count).map { player.getMediaItemAt(it) }
        if (!current.recalculate(prepared)) return context.getString(R.string.autodj_session_nothing_to_recalculate)
        if (prepared.isNotEmpty()) player.removeMediaItems(start, count)
        topUp()
        engine.refresh()
        return context.getString(R.string.autodj_session_recalculating)
    }

    /** Pausa ou retoma a preparação: pausada, a fila não cresce e as próximas trocas não são analisadas. */
    fun togglePreparation(): String {
        val current = pool ?: return context.getString(R.string.autodj_session_none)
        current.paused = !current.paused
        engine.preparationPaused = current.paused
        if (!current.paused) {
            topUp()
            engine.refresh()
        }
        changed()
        return context.getString(if (current.paused) R.string.autodj_session_paused else R.string.autodj_session_resumed)
    }

    /** Encerra a sessão; o que está na fila continua lá. */
    fun end(): String {
        if (!isActive) return context.getString(R.string.autodj_session_none)
        finish()
        changed()
        return context.getString(R.string.autodj_session_ended)
    }

    fun release() {
        player.removeListener(listener)
        engine.onChanged = null
    }

    /** O estado da sessão para as telas, em [PlaybackCommands.EXTRA_AUTODJ_SESSION]; nada sem sessão. */
    fun putState(extras: Bundle) {
        val current = pool ?: return
        val state = Bundle().apply {
            putString(PlaybackCommands.SESSION_SOURCE, sourceTitle)
            putInt(PlaybackCommands.SESSION_REMAINING, current.remainingCount)
            putBoolean(PlaybackCommands.SESSION_PAUSED, current.paused)
            putString(PlaybackCommands.SESSION_ACTIVITY, engine.activity.name)
            val start = player.currentMediaItemIndex + 1
            val analyzed = ArrayList<String>()
            for (index in start until player.mediaItemCount) {
                val id = player.getMediaItemAt(index).mediaId
                if (engine.isAnalyzed(id)) analyzed += id
            }
            putStringArrayList(PlaybackCommands.SESSION_ANALYZED, analyzed)
            val next = if (start < player.mediaItemCount) player.getMediaItemAt(start) else null
            engine.transitionFor(player.currentMediaItem, next)?.let { ready ->
                val plan = ready.plan
                putString(PlaybackCommands.SESSION_NEXT_ID, ready.incomingId)
                putBoolean(PlaybackCommands.SESSION_FALLBACK, plan.fallbackCrossfade)
                putString(PlaybackCommands.SESSION_REASON, plan.reason)
                putInt(PlaybackCommands.SESSION_BEATS, plan.beatCount)
                putDouble(PlaybackCommands.SESSION_TEMPO, plan.tempoRatio)
                putDouble(PlaybackCommands.SESSION_GAIN, plan.incomingGainDb)
                putBoolean(PlaybackCommands.SESSION_VOCALS, plan.vocalOverlap >= VOCAL_PROTECTION)
                putDouble(PlaybackCommands.SESSION_OUT_BPM, ready.outgoingBpm)
                putDouble(PlaybackCommands.SESSION_IN_BPM, ready.incomingBpm)
            }
        }
        extras.putBundle(PlaybackCommands.EXTRA_AUTODJ_SESSION, state)
    }

    private fun finish() {
        savedModes?.let { (shuffle, repeat) ->
            player.shuffleModeEnabled = shuffle
            player.repeatMode = repeat
        }
        savedModes = null
        pool = null
        sourceTitle = ""
        members.clear()
        engine.forceEnabled = false
        engine.preparationPaused = false
        // Sem a sessão, vale de novo o AutoDJ das Preferências e da playlist.
        engine.refresh()
    }

    /** Completa a fila até ter cinco depois da atual, com as próximas da playlist. */
    private fun topUp() {
        val current = pool ?: return
        val ahead = (player.mediaItemCount - player.currentMediaItemIndex - 1).coerceAtLeast(0)
        val more = current.topUp(ahead)
        if (more.isEmpty()) return
        more.forEach { members += it.mediaId }
        player.addMediaItems(more.map(prepare))
    }

    private companion object {
        /** Como o planejador, que encurta para 8 batidas quando as vozes se encontrariam. */
        const val VOCAL_PROTECTION = 0.55
    }
}
