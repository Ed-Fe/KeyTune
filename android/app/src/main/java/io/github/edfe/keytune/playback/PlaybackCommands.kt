package io.github.edfe.keytune.playback

import android.os.Bundle
import androidx.media3.session.SessionCommand

/**
 * Os comandos do KeyTune que não fazem parte do player padrão. Só as telas do próprio
 * app recebem esses comandos; outros controles (relógio, carro, fones) ficam com os comuns.
 */
object PlaybackCommands {
    const val AB_PRESS = "io.github.edfe.keytune.AB_PRESS"
    const val AB_BOOKMARKS = "io.github.edfe.keytune.AB_BOOKMARKS"
    const val AB_CLEAR = "io.github.edfe.keytune.AB_CLEAR"
    const val SET_SKIP_SILENCE = "io.github.edfe.keytune.SET_SKIP_SILENCE"

    const val ARG_ENABLED = "enabled"

    /** Na resposta de um comando: a frase que a tela anuncia. */
    const val RESULT_MESSAGE = "message"

    // O estado que o serviço publica nos extras da sessão.
    const val EXTRA_AB_START = "ab_start_ms"
    const val EXTRA_AB_END = "ab_end_ms"
    const val EXTRA_AB_PENDING = "ab_pending_ms"
    const val EXTRA_SKIP_SILENCE = "skip_silence"
    const val EXTRA_NOTICE = "notice"
    const val EXTRA_NOTICE_SEQUENCE = "notice_sequence"

    val ALL = listOf(AB_PRESS, AB_BOOKMARKS, AB_CLEAR, SET_SKIP_SILENCE)

    fun command(action: String) = SessionCommand(action, Bundle.EMPTY)
}
