package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R

/**
 * Preferências, Biblioteca: o histórico de reprodução (ligar, tamanho, limpar) e os
 * favoritos e avaliações, como a página Biblioteca do Windows.
 */
class LibraryPreferencesFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.prefs_library)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val settings = app.settings
        val rows = listOf(
            Row(id = "history_heading", title = getString(R.string.smart_history), heading = true),
            switchRow(settings.historyEnabled),
            Row(
                id = "history_limit",
                title = getString(R.string.prefs_history_limit),
                detail = getString(R.string.prefs_history_limit_value, settings.historyLimit),
                clickLabel = getString(R.string.prefs_change),
                onClick = { chooseLimit() },
            ),
            Row(
                id = "history_open",
                title = getString(R.string.smart_history),
                clickLabel = getString(R.string.open),
                onClick = { main.push(SmartListFragment.create(SmartListFragment.HISTORY)) },
            ),
            Row(
                id = "retrospective",
                title = getString(R.string.retrospective_title),
                clickLabel = getString(R.string.open),
                onClick = { SmartListFragment.showRetrospective(requireContext(), app, ::announce) },
            ),
            Row(
                id = "history_clear",
                title = getString(R.string.history_clear),
                clickLabel = getString(R.string.history_clear),
                onClick = { clearHistory() },
            ),
            Row(id = "marks_heading", title = getString(R.string.prefs_marks_heading), heading = true),
            Row(
                id = "marks_clear",
                title = getString(R.string.prefs_marks_clear),
                clickLabel = getString(R.string.prefs_marks_clear),
                onClick = { clearMarks() },
            ),
        )
        showRows(rows, "", focusIndex)
    }

    private fun switchRow(checked: Boolean): Row = Row(
        id = "history_enabled",
        title = getString(R.string.prefs_history_enabled),
        detail = getString(R.string.prefs_history_enabled_help),
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            app.settings.historyEnabled = !checked
            replaceRow(switchRow(!checked))
        },
    )

    private fun chooseLimit() {
        val current = app.settings.historyLimit
        val options = (LIMITS + current).distinct().sorted()
        Dialogs.choose(
            requireContext(),
            getString(R.string.prefs_history_limit),
            options.map { getString(R.string.prefs_history_limit_value, it) },
            options.indexOf(current),
        ) { index ->
            val limit = options[index]
            app.settings.historyLimit = limit
            app.libraryMarks.change { it.trim(limit) }
            refresh(focusIndex = 2)
        }
    }

    private fun clearHistory() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.history_clear),
            getString(R.string.history_clear_message),
            getString(R.string.history_clear),
        ) {
            app.libraryMarks.change { it.clearHistory() }
            announce(getString(R.string.history_cleared))
        }
    }

    private fun clearMarks() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.prefs_marks_clear),
            getString(R.string.prefs_marks_clear_message),
            getString(R.string.prefs_marks_clear_confirm),
        ) {
            app.libraryMarks.change { it.clearMarks() }
            announce(getString(R.string.prefs_marks_cleared))
        }
    }

    private companion object {
        val LIMITS = listOf(100, 250, 500, 1000, 2000, 5000)
    }
}
