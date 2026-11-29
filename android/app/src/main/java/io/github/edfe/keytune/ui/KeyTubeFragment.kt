package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind

/**
 * O KeyTube: busca no YouTube Music (músicas, vídeos, álbuns e playlists), sem precisar
 * de conta. Com a conta, traz também as recomendações, as playlists da biblioteca, as
 * músicas curtidas e o histórico. Tudo toca pelo player do app, com fila, marcadores,
 * temporizador e equalizador.
 */
class KeyTubeFragment : KeyTubeScreen() {
    override val screenTitle: String get() = getString(R.string.keytube_title)

    private enum class Mode { START, SEARCH, HOME, PLAYLISTS, LIKED, HISTORY }

    private var mode = Mode.START
    private var query = ""
    /** Se a conta estava aberta da última vez que a tela foi montada. */
    private var shownSignedIn: Boolean? = null

    override val playsWholeList: Boolean get() = mode != Mode.SEARCH

    private val searchKind: SearchKind
        get() = runCatching { SearchKind.valueOf(app.settings.keyTubeSearchKind) }.getOrDefault(SearchKind.SONGS)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        enableSearch(getString(R.string.keytube_search_hint)) { text -> search(text) }
        refreshAccount()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        // Volta da tela de login ou de uma lista: a conta pode ter mudado.
        if (!hidden && isViewReady && shownSignedIn != app.keyTubeAccount.isSignedIn) refreshAccount()
    }

    private fun refreshAccount() {
        val signedIn = app.keyTubeAccount.isSignedIn
        val changed = shownSignedIn != null && shownSignedIn != signedIn
        shownSignedIn = signedIn
        updateActions()
        // Acabou de entrar: o aviso sai junto com o resultado do que a tela carrega.
        val notice = if (signedIn && changed) getString(R.string.keytube_signed_in) else null
        when {
            mode == Mode.SEARCH && query.isNotEmpty() -> search(query, notice)
            signedIn && (mode == Mode.START || changed) -> show(Mode.HOME, notice)
            !signedIn && mode != Mode.START && mode != Mode.SEARCH -> show(Mode.START)
            else -> show(mode)
        }
    }

    private fun updateActions() {
        val actions = mutableListOf(
            ScreenAction(getString(R.string.keytube_search_kind_button, kindLabel(searchKind))) { chooseKind() },
        )
        if (app.keyTubeAccount.isSignedIn) {
            actions += ScreenAction(getString(R.string.keytube_home)) { show(Mode.HOME) }
            actions += ScreenAction(getString(R.string.keytube_playlists)) { show(Mode.PLAYLISTS) }
            actions += ScreenAction(getString(R.string.keytube_liked)) { show(Mode.LIKED) }
            actions += ScreenAction(getString(R.string.keytube_history)) { show(Mode.HISTORY) }
            actions += ScreenAction(getString(R.string.keytube_sign_out)) { confirmSignOut() }
        } else {
            actions += ScreenAction(getString(R.string.keytube_sign_in)) { main.push(KeyTubeLoginFragment()) }
        }
        setActions(actions)
    }

    private fun show(target: Mode, notice: String? = null) {
        mode = target
        val account = app.keyTubeAccount
        when (target) {
            Mode.START, Mode.SEARCH -> {
                mode = Mode.START
                setHeading("")
                showMessage(getString(if (account.isSignedIn) R.string.keytube_start_signed_in else R.string.keytube_start))
            }
            Mode.HOME -> {
                setHeading(getString(R.string.keytube_home))
                load(getString(R.string.keytube_empty_list), account::home, notice)
            }
            Mode.PLAYLISTS -> {
                setHeading(getString(R.string.keytube_playlists))
                load(getString(R.string.keytube_empty_list), account::libraryPlaylists)
            }
            Mode.LIKED -> {
                setHeading(getString(R.string.keytube_liked))
                load(getString(R.string.keytube_empty_list), account::likedSongs)
            }
            Mode.HISTORY -> {
                setHeading(getString(R.string.keytube_history))
                load(getString(R.string.keytube_empty_list), account::history)
            }
        }
    }

    private fun search(text: String, notice: String? = null) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        mode = Mode.SEARCH
        query = trimmed
        val kind = searchKind
        setHeading(getString(R.string.keytube_results_for, kindLabel(kind), trimmed))
        load(getString(R.string.search_nothing_found), { KeyTubeExtractor.search(trimmed, kind) }, notice)
    }

    override fun onLoadError(exc: Exception) {
        if (KeyTubeException.reasonOf(exc) == KeyTubeException.Reason.SIGNED_OUT) updateActions()
    }

    private fun chooseKind() {
        val kinds = SearchKind.entries
        Dialogs.choose(
            requireContext(),
            getString(R.string.keytube_search_kind),
            kinds.map(::kindLabel),
            checked = kinds.indexOf(searchKind),
        ) { which ->
            app.settings.keyTubeSearchKind = kinds[which].name
            updateActions()
            if (mode == Mode.SEARCH && query.isNotEmpty()) search(query)
        }
    }

    private fun kindLabel(kind: SearchKind): String = getString(
        when (kind) {
            SearchKind.SONGS -> R.string.keytube_search_songs
            SearchKind.VIDEOS -> R.string.keytube_search_videos
            SearchKind.ALBUMS -> R.string.keytube_search_albums
            SearchKind.PLAYLISTS -> R.string.keytube_search_playlists
        },
    )

    private fun confirmSignOut() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.keytube_sign_out),
            getString(R.string.keytube_sign_out_message),
            getString(R.string.keytube_sign_out),
        ) {
            app.keyTubeAccount.signOut()
            KeyTubeLoginFragment.clearBrowserSession()
            announce(getString(R.string.keytube_signed_out))
            refreshAccount()
        }
    }
}
