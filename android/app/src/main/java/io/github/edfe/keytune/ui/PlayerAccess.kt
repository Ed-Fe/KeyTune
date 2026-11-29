package io.github.edfe.keytune.ui

import android.os.Bundle
import androidx.fragment.app.Fragment
import androidx.media3.common.Player
import androidx.media3.session.MediaController

/*
 * Atalhos das telas para o player. Um bloco pode esperar a conexão com o serviço,
 * e a resposta de um comando chega depois; nos dois casos a tela pode já ter
 * saído, então nada roda se ela não estiver mais na janela.
 */

private val Fragment.isOnScreen: Boolean get() = isAdded && view != null

/** Roda [block] com o player, agora ou quando a conexão ficar pronta, se a tela ainda estiver aberta. */
fun Fragment.withPlayer(block: (MediaController) -> Unit) {
    val main = activity as? MainActivity ?: return
    main.hub.run { player -> if (isOnScreen) block(player) }
}

/** Manda um comando do KeyTune; a frase da resposta só chega se a tela ainda estiver aberta. */
fun Fragment.sendCommand(action: String, args: Bundle = Bundle.EMPTY, onMessage: (String) -> Unit = {}) {
    val main = activity as? MainActivity ?: return
    main.hub.send(action, args) { message -> if (isOnScreen) onMessage(message) }
}

/** O player quer tocar: está tocando ou carregando para tocar. É o que decide entre Tocar e Pausar. */
val Player.wantsToPlay: Boolean get() = playWhenReady && playbackState != Player.STATE_ENDED

/** Tocar e pausar num botão só; depois do fim da fila ou de um erro, recomeça. */
fun togglePlayPause(player: Player) {
    if (player.wantsToPlay) {
        player.pause()
        return
    }
    if (player.playbackState == Player.STATE_ENDED) player.seekToDefaultPosition(0)
    if (player.playbackState == Player.STATE_IDLE) player.prepare()
    player.play()
}
