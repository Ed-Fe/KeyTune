package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R

/**
 * Preferências, Biblioteca, como a aba Biblioteca do Windows: retomar de onde parou, o
 * histórico de reprodução (ligar, tamanho, apagar) e os favoritos e avaliações.
 */
class LibraryPreferencesFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.prefs_library)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    private fun refresh() {
        if (!isViewReady) return
        val settings = app.settings
        val rows = listOf(
            Row(id = "resume_heading", title = getString(R.string.prefs_resume_heading), heading = true),
            resumeSwitch(settings.resumeLongMedia),
            Row(
                id = "resume_minutes",
                title = getString(R.string.prefs_resume_minutes),
                detail = getString(R.string.prefs_resume_minutes_value, settings.resumeMinimumMinutes),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseResumeMinutes,
            ),
            Row(
                id = "resume_edge",
                title = getString(R.string.prefs_resume_edge),
                detail = getString(R.string.seconds, settings.resumeEdgeSeconds),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseResumeEdge,
            ),
            Row(
                id = "clear_resume",
                title = getString(R.string.settings_clear_resume),
                clickLabel = getString(R.string.settings_clear_resume),
                onClick = ::clearResume,
            ),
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
        showRows(rows, "")
    }

    private fun resumeSwitch(checked: Boolean): Row = Row(
        id = "resume",
        title = getString(R.string.settings_resume),
        detail = getString(R.string.settings_resume_help),
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            app.settings.resumeLongMedia = !checked
            replaceRow(resumeSwitch(!checked))
        },
    )

    private fun chooseResumeMinutes() {
        val settings = app.settings
        val options = (RESUME_MINUTES + settings.resumeMinimumMinutes).distinct().sorted()
        Dialogs.choose(requireContext(), getString(R.string.prefs_resume_minutes), options.map { getString(R.string.prefs_resume_minutes_value, it) }, options.indexOf(settings.resumeMinimumMinutes)) { which ->
            settings.resumeMinimumMinutes = options[which]
            refresh()
        }
    }

    private fun chooseResumeEdge() {
        val settings = app.settings
        val options = (RESUME_EDGES + settings.resumeEdgeSeconds).distinct().sorted()
        Dialogs.choose(requireContext(), getString(R.string.prefs_resume_edge), options.map { getString(R.string.seconds, it) }, options.indexOf(settings.resumeEdgeSeconds)) { which ->
            settings.resumeEdgeSeconds = options[which]
            refresh()
        }
    }

    private fun clearResume() {
        Dialogs.confirm(
            requireContext(),
            getString(R.string.settings_clear_resume),
            getString(R.string.settings_clear_resume_message),
            getString(R.string.settings_clear_resume_confirm),
        ) {
            app.resume.clear()
            announce(getString(R.string.settings_resume_cleared))
        }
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
            refresh()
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
        val RESUME_MINUTES = listOf(1, 5, 10, 15, 30, 60, 120, 240)
        val RESUME_EDGES = listOf(5, 10, 15, 30, 60, 120, 300)
    }
}
