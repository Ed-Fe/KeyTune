package io.github.edfe.keytune.ui

import android.os.Bundle
import android.text.InputType
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.SmartPlaylists
import java.text.Collator

/**
 * A regra de uma playlist inteligente, com os campos da caixa do Windows: nome, os
 * critérios, a ordem, o limite e o **Resumo da regra**, que muda a cada ajuste. **Salvar**
 * fica nas ações da tela; voltar sem salvar descarta as mudanças.
 */
class SmartPlaylistEditorFragment : ListScreen() {
    /** O nome com que a regra estava salva; nulo numa regra nova. */
    private val originalName: String? get() = arguments?.getString(ARG_NAME)

    private var rule = SmartPlaylists.Rule()

    override val screenTitle: String
        get() = getString(if (originalName == null) R.string.smart_playlist_new_title else R.string.smart_playlist_edit_title)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        rule = originalName?.let { app.smartPlaylists.find(it) } ?: SmartPlaylists.Rule()
        setHeading(screenTitle)
        setActions(listOf(ScreenAction(getString(R.string.smart_playlist_save)) { save() }))
        refresh()
    }

    private fun refresh(focusIndex: Int? = null) {
        if (!isViewReady) return
        val context = requireContext()
        val rows = listOf(
            Row(
                id = "name",
                title = getString(R.string.smart_field_name),
                detail = rule.name.ifEmpty { getString(R.string.smart_field_name_empty) },
                clickLabel = getString(R.string.prefs_change),
                onClick = ::askName,
            ),
            Row(id = "criteria_heading", title = getString(R.string.smart_criteria), heading = true),
            switchRow("favorites", getString(R.string.smart_field_favorites), rule.favoritesOnly) { rule = rule.copy(favoritesOnly = it) },
            Row(
                id = "rating",
                title = getString(R.string.smart_field_rating),
                detail = ratingLabel(rule.minimumRating),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseRating,
            ),
            Row(
                id = "folder",
                title = getString(R.string.smart_field_folder),
                detail = rule.folder.ifEmpty { getString(R.string.smart_rule_whole_library) },
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseFolder,
            ),
            numberRow("days", getString(R.string.smart_field_days), rule.notPlayedForDays, SmartPlaylists.MAX_NOT_PLAYED_DAYS) {
                rule = rule.copy(notPlayedForDays = it)
            },
            switchRow("never_played", getString(R.string.smart_field_never_played), rule.includeNeverPlayed) { rule = rule.copy(includeNeverPlayed = it) },
            numberRow("plays", getString(R.string.smart_field_plays), rule.minimumPlayCount, SmartPlaylists.MAX_PLAY_COUNT) {
                rule = rule.copy(minimumPlayCount = it)
            },
            switchRow("remote", getString(R.string.smart_field_remote), !rule.excludeRemote) { rule = rule.copy(excludeRemote = !it) },
            Row(id = "result_heading", title = getString(R.string.smart_result), heading = true),
            Row(
                id = "sort",
                title = getString(R.string.smart_field_sort),
                detail = SmartPlaylistText.sortLabel(context, rule.sort),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseSort,
            ),
            numberRow("limit", getString(R.string.smart_field_limit), rule.limit, SmartPlaylists.MAX_LIMIT, minimum = SmartPlaylists.MIN_LIMIT) {
                rule = rule.copy(limit = it)
            },
            summaryRow(),
        )
        showRows(rows, "", focusIndex)
    }

    private fun summaryRow() = Row(
        id = "summary",
        title = getString(R.string.smart_summary),
        detail = getString(R.string.smart_summary_value, SmartPlaylistText.describe(requireContext(), rule.normalized())),
    )

    /** Uma chave; o resumo, no fim, muda junto. */
    private fun switchRow(id: String, title: String, checked: Boolean, onChange: (Boolean) -> Unit): Row = Row(
        id = id,
        title = title,
        clickLabel = getString(R.string.prefs_switch),
        checked = checked,
        onClick = {
            onChange(!checked)
            replaceRow(switchRow(id, title, !checked, onChange))
            replaceRow(summaryRow())
        },
    )

    private fun numberRow(id: String, title: String, value: Int, maximum: Int, minimum: Int = 0, onChange: (Int) -> Unit): Row = Row(
        id = id,
        title = title,
        detail = if (value == 0) getString(R.string.smart_value_ignored) else value.toString(),
        clickLabel = getString(R.string.prefs_change),
        onClick = {
            Dialogs.askText(
                requireContext(),
                title,
                getString(R.string.smart_number_hint, minimum, maximum),
                initial = value.toString(),
                inputType = InputType.TYPE_CLASS_NUMBER,
            ) { text ->
                val number = text.toIntOrNull()
                if (number == null) {
                    announce(getString(R.string.smart_number_invalid))
                } else {
                    onChange(number.coerceIn(minimum, maximum))
                    refresh()
                }
            }
        },
    )

    private fun ratingLabel(rating: Int): String = when (rating) {
        0 -> getString(R.string.smart_value_ignored)
        1 -> getString(R.string.marks_rating_one)
        else -> getString(R.string.marks_rating_many, rating)
    }

    private fun askName() {
        Dialogs.askText(requireContext(), getString(R.string.smart_field_name), getString(R.string.smart_field_name), initial = rule.name) { text ->
            rule = rule.copy(name = text)
            refresh()
        }
    }

    private fun chooseRating() {
        val values = (0..5).toList()
        Dialogs.choose(requireContext(), getString(R.string.smart_field_rating), values.map(::ratingLabel), rule.minimumRating) { which ->
            rule = rule.copy(minimumRating = values[which])
            refresh()
        }
    }

    private fun chooseSort() {
        val sorts = SmartPlaylists.Sort.entries
        Dialogs.choose(requireContext(), getString(R.string.smart_field_sort), sorts.map { SmartPlaylistText.sortLabel(requireContext(), it) }, sorts.indexOf(rule.sort)) { which ->
            rule = rule.copy(sort = sorts[which])
            refresh()
        }
    }

    /** As pastas da biblioteca, em ordem alfabética, com a biblioteca toda primeiro. */
    private fun chooseFolder() {
        val library = app.library
        if (!library.hasAccess()) {
            announce(getString(R.string.smart_folder_no_library))
            return
        }
        announce(getString(R.string.loading))
        background(
            work = {
                library.index().files.filter { it.isPlayable }
                    .map { it.relativePath.substringBeforeLast('/', "") }
                    .filter { it.isNotEmpty() }
                    .flatMap { path -> path.split('/').indices.map { path.split('/').take(it + 1).joinToString("/") } }
                    .distinct()
            },
            onError = { announce(getString(R.string.smart_playlist_failed)) },
        ) { folders ->
            val collator = Collator.getInstance()
            val options = listOf("") + folders.sortedWith { a, b -> collator.compare(a, b) }
            Dialogs.choose(
                requireContext(),
                getString(R.string.smart_field_folder),
                options.map { it.ifEmpty { getString(R.string.smart_rule_whole_library) } },
                options.indexOfFirst { it.equals(rule.folder, ignoreCase = true) },
            ) { which ->
                rule = rule.copy(folder = options[which])
                refresh()
            }
        }
    }

    private fun save() {
        val clean = rule.normalized()
        if (clean.name.isEmpty()) {
            announce(getString(R.string.smart_name_required))
            askName()
            return
        }
        val taken = app.smartPlaylists.find(clean.name)
        if (taken != null && !clean.name.equals(originalName.orEmpty(), ignoreCase = true)) {
            announce(getString(R.string.smart_name_taken, clean.name))
            return
        }
        app.smartPlaylists.save(clean, originalName)
        // A playlist aberta por baixo segue a regra pelo nome novo.
        originalName?.let { old -> parentFragmentManager.setFragmentResult(RESULT_RENAMED, bundleOf(RESULT_OLD to old, RESULT_NEW to clean.name)) }
        announce(getString(R.string.smart_playlist_saved, clean.name))
        parentFragmentManager.popBackStack()
    }

    companion object {
        private const val ARG_NAME = "name"
        const val RESULT_RENAMED = "smart_playlist_renamed"
        const val RESULT_OLD = "old"
        const val RESULT_NEW = "new"

        fun create(name: String?) = SmartPlaylistEditorFragment().apply { arguments = bundleOf(ARG_NAME to name) }
    }
}
