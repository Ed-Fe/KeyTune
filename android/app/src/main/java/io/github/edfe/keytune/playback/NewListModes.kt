package io.github.edfe.keytune.playback

import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.data.Settings

/**
 * A ordem aleatória e a repetição com que começa uma lista nova que não é playlist salva (uma
 * pasta, um álbum, uma busca, um podcast, um arquivo aberto), como "Playlists novas" nas
 * Preferências do Windows: ela começa com os padrões das Preferências, e não com os modos da
 * última lista. As playlists salvas têm os seus e ficam de fora.
 *
 * A tela pede com [request] e manda [PlaybackCommands.NEW_LIST_MODES] logo antes dos itens. O
 * serviço guarda o pedido com [expect] e o aplica com [applyOnQueueChange] quando a fila troca
 * (`Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED`). Um pedido vale só para a troca seguinte.
 */
class NewListModes {
    private data class Pending(val shuffle: Boolean, val repeatMode: Int)

    private var pending: Pending? = null

    /** O serviço recebeu [PlaybackCommands.NEW_LIST_MODES]: guarda o pedido até a fila trocar. Não há frase a anunciar. */
    fun expect(args: Bundle): String {
        val mode = args.getInt(ARG_REPEAT, RepeatModes.OFF)
        pending = Pending(args.getBoolean(ARG_SHUFFLE, false), mode.takeIf { it in RepeatModes.ORDER } ?: RepeatModes.OFF)
        return ""
    }

    /**
     * A fila trocou: aplica o pedido guardado, se a mídia atual não vem de uma playlist salva,
     * e o esquece de qualquer jeito. Com [enabled] falso (a sessão AutoDJ), só esquece.
     * Devolve se aplicou, para o serviço publicar o estado ("Tocar apenas esta faixa").
     */
    fun applyOnQueueChange(player: Player, settings: Settings, enabled: Boolean): Boolean {
        val wanted = pending ?: return false
        pending = null
        if (!enabled) return false
        val item = player.currentMediaItem ?: return false
        if (MediaItems.playlistId(item) != null) return false
        val playerMode = if (wanted.repeatMode == RepeatModes.STOP) Player.REPEAT_MODE_OFF else wanted.repeatMode
        // Os modos de fora das playlists ficam gravados antes de mudar o player: quando a faixa
        // nova chega ao serviço, ele já encontra estes, e não os da lista anterior.
        settings.shuffle = wanted.shuffle
        settings.repeatMode = playerMode
        settings.repeatStop = wanted.repeatMode == RepeatModes.STOP
        if (player.shuffleModeEnabled != wanted.shuffle) player.shuffleModeEnabled = wanted.shuffle
        if (player.repeatMode != playerMode) player.repeatMode = playerMode
        return true
    }

    companion object {
        const val ARG_SHUFFLE = "new_list_shuffle"
        const val ARG_REPEAT = "new_list_repeat"

        /**
         * Os argumentos de [PlaybackCommands.NEW_LIST_MODES] para tocar [items], com os padrões
         * das Preferências; `null` quando algum item vem de uma playlist salva, que tem os seus.
         */
        fun request(items: List<MediaItem>, settings: Settings): Bundle? {
            if (items.isEmpty() || items.any { MediaItems.playlistId(it) != null }) return null
            return Bundle().apply {
                putBoolean(ARG_SHUFFLE, settings.shuffleNewLists)
                putInt(ARG_REPEAT, settings.repeatNewLists)
            }
        }
    }
}
