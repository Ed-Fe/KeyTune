package io.github.edfe.keytune.ui

import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.playback.NewListModes
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.PlaybackService

/**
 * A ligação das telas com o serviço de mídia. As telas registram ouvintes aqui, e
 * o hub os liga ao controlador quando a conexão fica pronta (e de novo depois de
 * cada reconexão). Usado só na thread principal.
 */
class PlayerHub(private val context: Context) {
    private var future: ListenableFuture<MediaController>? = null
    var controller: MediaController? = null
        private set

    private val playerListeners = mutableListOf<Player.Listener>()
    private val stateListeners = mutableListOf<(Bundle) -> Unit>()
    private val connectionListeners = mutableListOf<(MediaController) -> Unit>()
    private val pending = mutableListOf<(MediaController) -> Unit>()
    private var lastNoticeSequence = 0

    /** Avisos do serviço (por exemplo, "Retomado em 12:30"), para anunciar. */
    var onNotice: ((String, AnnounceKind) -> Unit)? = null

    val state: Bundle get() = controller?.sessionExtras ?: Bundle.EMPTY

    fun connect() {
        if (future != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val request = MediaController.Builder(context, token)
            .setListener(object : MediaController.Listener {
                override fun onExtrasChanged(controller: MediaController, extras: Bundle) {
                    handleState(extras)
                }
            })
            .buildAsync()
        future = request
        request.addListener({
            if (future !== request) return@addListener
            val connected = try {
                request.get()
            } catch (exc: Exception) {
                Log.e(TAG, "Could not connect to the player", exc)
                future = null
                pending.clear()
                return@addListener
            }
            controller = connected
            playerListeners.forEach(connected::addListener)
            lastNoticeSequence = connected.sessionExtras.getInt(PlaybackCommands.EXTRA_NOTICE_SEQUENCE, 0)
            stateListeners.toList().forEach { it(connected.sessionExtras) }
            connectionListeners.toList().forEach { it(connected) }
            val queued = pending.toList()
            pending.clear()
            queued.forEach { it(connected) }
        }, ContextCompat.getMainExecutor(context))
    }

    fun release() {
        future?.let(MediaController::releaseFuture)
        future = null
        controller = null
        pending.clear()
    }

    private fun handleState(extras: Bundle) {
        val sequence = extras.getInt(PlaybackCommands.EXTRA_NOTICE_SEQUENCE, 0)
        if (sequence != lastNoticeSequence) {
            lastNoticeSequence = sequence
            val kind = AnnounceKind.fromKey(extras.getString(PlaybackCommands.EXTRA_NOTICE_KIND))
            extras.getString(PlaybackCommands.EXTRA_NOTICE)?.takeIf { it.isNotEmpty() }?.let { onNotice?.invoke(it, kind) }
        }
        stateListeners.toList().forEach { it(extras) }
    }

    fun addPlayerListener(listener: Player.Listener) {
        playerListeners += listener
        controller?.addListener(listener)
    }

    fun removePlayerListener(listener: Player.Listener) {
        playerListeners -= listener
        controller?.removeListener(listener)
    }

    fun addStateListener(listener: (Bundle) -> Unit) {
        stateListeners += listener
        controller?.let { listener(it.sessionExtras) }
    }

    fun removeStateListener(listener: (Bundle) -> Unit) {
        stateListeners -= listener
    }

    /** Chamado agora, se já houver conexão, e a cada conexão nova. */
    fun addConnectionListener(listener: (MediaController) -> Unit) {
        connectionListeners += listener
        controller?.let(listener)
    }

    fun removeConnectionListener(listener: (MediaController) -> Unit) {
        connectionListeners -= listener
    }

    /** Roda [block] com o controlador; se a conexão ainda não está pronta, roda quando ficar. */
    fun run(block: (MediaController) -> Unit) {
        val current = controller
        if (current != null) {
            block(current)
        } else {
            pending += block
            connect()
        }
    }

    /**
     * Troca a fila por [items] e toca. Uma lista que não é playlist salva começa com a ordem
     * aleatória e a repetição de "Listas novas" nas Preferências ([NewListModes]).
     */
    fun play(items: List<MediaItem>, startIndex: Int = 0, startPositionMs: Long = androidx.media3.common.C.TIME_UNSET) {
        if (items.isEmpty()) return
        val modes = NewListModes.request(items, (context.applicationContext as KeyTuneApp).settings)
        run { player ->
            // Antes dos itens: o serviço guarda o pedido e o aplica quando a fila nova entrar.
            modes?.let { player.sendCustomCommand(PlaybackCommands.command(PlaybackCommands.NEW_LIST_MODES), it) }
            player.setMediaItems(items, startIndex.coerceIn(0, items.lastIndex), startPositionMs)
            player.prepare()
            player.play()
        }
    }

    fun enqueue(items: List<MediaItem>) {
        if (items.isEmpty()) return
        run { player ->
            val wasEmpty = player.mediaItemCount == 0
            player.addMediaItems(items)
            if (wasEmpty) player.prepare()
        }
    }

    fun playNext(items: List<MediaItem>) {
        if (items.isEmpty()) return
        run { player ->
            if (player.mediaItemCount == 0) {
                player.setMediaItems(items)
                player.prepare()
            } else {
                player.addMediaItems(player.currentMediaItemIndex + 1, items)
            }
        }
    }

    /** Manda um comando do KeyTune e entrega a frase da resposta. */
    fun send(action: String, args: Bundle = Bundle.EMPTY, onMessage: (String) -> Unit) {
        run { player ->
            val result = player.sendCustomCommand(PlaybackCommands.command(action), args)
            result.addListener({
                val message = try {
                    result.get().extras.getString(PlaybackCommands.RESULT_MESSAGE)
                } catch (exc: Exception) {
                    Log.e(TAG, "Command $action failed", exc)
                    null
                }
                message?.let(onMessage)
            }, ContextCompat.getMainExecutor(context))
        }
    }

    private companion object {
        const val TAG = "KeyTuneHub"
    }
}
