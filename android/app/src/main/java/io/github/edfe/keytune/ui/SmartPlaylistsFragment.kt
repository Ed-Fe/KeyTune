package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists

/**
 * As playlists inteligentes salvas, como **Biblioteca > Playlists inteligentes** no
 * Windows: tocar numa abre a lista montada pela regra; o menu da linha edita e exclui, e
 * as ações da tela criam uma nova.
 */
class SmartPlaylistsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.smart_playlists_title)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val rules = app.smartPlaylists.all()
        setHeading(getString(R.string.items_count, rules.size))
        setActions(listOf(ScreenAction(getString(R.string.smart_playlist_new)) { main.push(SmartPlaylistEditorFragment.create(null)) }))
        val rows = rules.map { rule -> row(rule) }
        showRows(rows, getString(R.string.smart_playlists_empty), focusIndex)
    }

    private fun row(rule: SmartPlaylists.Rule): Row = Row(
        id = "rule_${rule.name}",
        title = rule.name,
        detail = SmartPlaylistText.describe(requireContext(), rule),
        clickLabel = getString(R.string.open),
        onClick = { main.push(SmartPlaylistFragment.create(rule.name)) },
        actions = listOf(
            RowAction(getString(R.string.open)) { main.push(SmartPlaylistFragment.create(rule.name)) },
            RowAction(getString(R.string.smart_playlist_edit)) { main.push(SmartPlaylistEditorFragment.create(rule.name)) },
            RowAction(getString(R.string.smart_playlist_delete)) { delete(rule) },
        ),
    )

    private fun delete(rule: SmartPlaylists.Rule) {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.smart_playlist_delete),
            getString(R.string.smart_playlist_delete_message, rule.name),
            getString(R.string.smart_playlist_delete),
        ) {
            app.smartPlaylists.delete(rule.name)
            announce(getString(R.string.smart_playlist_deleted, rule.name))
            refresh(focusIndex = 0)
        }
    }
}
