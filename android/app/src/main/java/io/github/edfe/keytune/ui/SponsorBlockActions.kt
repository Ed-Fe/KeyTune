package io.github.edfe.keytune.ui

import android.os.Bundle
import androidx.core.os.bundleOf
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.PositionText
import io.github.edfe.keytune.keytube.SponsorBlockSegments
import io.github.edfe.keytune.playback.PlaybackCommands
import io.github.edfe.keytune.playback.SponsorBlockLabels

/**
 * Os comandos do SponsorBlock, os mesmos do menu SponsorBlock do Windows: pular o trecho
 * avisado, voltar ao último trecho pulado e, com "Ajudar o SponsorBlock" ligado, marcar o
 * início de um trecho, marcar o fim e enviar, e votar no último trecho. Valem no "Mais
 * opções" do player e no teclado físico.
 */
object SponsorBlockActions {
    private fun app(window: MainActivity): KeyTuneApp = window.applicationContext as KeyTuneApp

    /** Se o player mostra a linha SponsorBlock: um vídeo do YouTube, com o SponsorBlock ou a ajuda ligados. */
    fun available(window: MainActivity, state: Bundle): Boolean {
        val settings = app(window).settings
        return state.getBoolean(PlaybackCommands.EXTRA_SB_VIDEO, false) && (settings.sponsorBlockEnabled || settings.sponsorBlockContribute)
    }

    /** A lista do SponsorBlock, aberta pelo "Mais opções" do player. */
    fun showMenu(window: MainActivity) {
        val settings = app(window).settings
        val options = mutableListOf<Pair<String, () -> Unit>>()
        if (settings.sponsorBlockEnabled) {
            options += window.getString(R.string.sb_skip_pending) to { skipPending(window) }
            options += window.getString(R.string.sb_undo) to { undo(window) }
        }
        if (settings.sponsorBlockContribute) {
            options += window.getString(R.string.sb_mark_start) to { markStart(window) }
            options += window.getString(R.string.sb_submit) to { submit(window) }
            options += window.getString(R.string.sb_vote_up) to { vote(window, up = true) }
            options += window.getString(R.string.sb_vote_down) to { vote(window, up = false) }
        }
        Dialogs.choose(window, window.getString(R.string.sb_title), options.map { it.first }) { which ->
            options.getOrNull(which)?.second?.invoke()
        }
    }

    fun skipPending(window: MainActivity) = send(window, PlaybackCommands.SB_SKIP)

    fun undo(window: MainActivity) = send(window, PlaybackCommands.SB_UNDO)

    fun markStart(window: MainActivity) = send(window, PlaybackCommands.SB_MARK_START)

    fun vote(window: MainActivity, up: Boolean) = send(window, PlaybackCommands.SB_VOTE, bundleOf(PlaybackCommands.ARG_ENABLED to up))

    /**
     * Marcar o fim e enviar: pergunta a categoria do trecho, como no Windows ("Trecho de 1:02
     * a 1:40. Categoria:"); o fim é onde o player está agora.
     */
    fun submit(window: MainActivity) {
        val settings = app(window).settings
        val state = window.hub.state
        if (!settings.sponsorBlockContribute) {
            window.announce(window.getString(R.string.sb_contribute_off))
            return
        }
        if (!state.getBoolean(PlaybackCommands.EXTRA_SB_VIDEO, false)) {
            window.announce(window.getString(R.string.sb_not_youtube))
            return
        }
        val start = state.getLong(PlaybackCommands.EXTRA_SB_MARK_START, -1L)
        if (start < 0) {
            window.announce(window.getString(R.string.sb_mark_first))
            return
        }
        window.hub.run { player ->
            val end = player.currentPosition
            val categories = SponsorBlockSegments.CATEGORIES
            Dialogs.choose(
                window,
                window.getString(R.string.sb_submit_title, PositionText.format(start), PositionText.format(end)),
                categories.map { SponsorBlockLabels.category(window, it) },
            ) { which ->
                send(window, PlaybackCommands.SB_SUBMIT, bundleOf(PlaybackCommands.ARG_CATEGORY to categories[which], PlaybackCommands.ARG_END_MS to end))
            }
        }
    }

    private fun send(window: MainActivity, action: String, args: Bundle = Bundle.EMPTY) =
        window.hub.send(action, args) { message -> if (message.isNotEmpty()) window.announce(message) }
}
