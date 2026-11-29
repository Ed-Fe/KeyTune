package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityManager
import android.view.inputmethod.EditorInfo
import androidx.core.content.getSystemService
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import androidx.recyclerview.widget.LinearLayoutManager
import com.google.android.material.chip.Chip
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.FragmentListBinding

/** Um botão no alto de uma tela de lista. */
data class ScreenAction(val label: String, val run: () -> Unit)

/**
 * A base das telas de lista: um título que é cabeçalho para o TalkBack, botões de
 * ação, uma busca opcional e a lista. Cada tela só monta as linhas.
 */
abstract class ListScreen : Fragment(R.layout.fragment_list), Titled {
    private var _binding: FragmentListBinding? = null
    protected val binding: FragmentListBinding get() = _binding!!
    protected val isViewReady: Boolean get() = _binding != null
    protected val adapter = RowAdapter()

    protected val main: MainActivity get() = requireActivity() as MainActivity
    protected val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentListBinding.bind(view)
        binding.list.layoutManager = LinearLayoutManager(requireContext())
        binding.list.adapter = adapter
        ViewCompat.setAccessibilityHeading(binding.heading, true)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
    }

    override fun onDestroyView() {
        _binding = null
        super.onDestroyView()
    }

    protected fun setHeading(text: String) {
        binding.heading.text = text
        binding.heading.isVisible = text.isNotEmpty()
    }

    protected fun setActions(actions: List<ScreenAction>) {
        val group = binding.actions
        // Com o mesmo número de botões, eles só mudam de texto: assim o foco do TalkBack
        // fica no botão que acabou de ser tocado (por exemplo, Assinar vira Cancelar assinatura).
        if (group.childCount != actions.size) {
            group.removeAllViews()
            repeat(actions.size) {
                val chip = Chip(requireContext())
                chip.isCheckable = false
                group.addView(chip)
            }
        }
        actions.forEachIndexed { index, action ->
            val chip = group.getChildAt(index) as Chip
            chip.text = action.label
            chip.setOnClickListener { action.run() }
        }
        group.isVisible = actions.isNotEmpty()
    }

    /** Liga a caixa de busca; [onSearch] recebe o texto ao tocar em Buscar ou na tecla de busca. */
    protected fun enableSearch(hint: String, onSearch: (String) -> Unit) {
        binding.searchRow.isVisible = true
        binding.searchLayout.hint = hint
        binding.searchButton.setOnClickListener { onSearch(binding.searchInput.text?.toString().orEmpty()) }
        binding.searchInput.setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_SEARCH) {
                onSearch(binding.searchInput.text?.toString().orEmpty())
                true
            } else {
                false
            }
        }
    }

    protected fun clearSearchText() {
        binding.searchInput.setText("")
    }

    /**
     * Mostra as linhas. [emptyText] aparece no lugar da lista vazia. Com [focusIndex],
     * o foco do TalkBack vai para aquela linha; é o que se faz ao entrar numa pasta ou
     * voltar dela, para o usuário não ficar perdido no topo da tela.
     */
    protected fun showRows(rows: List<Row>, emptyText: String, focusIndex: Int? = null) {
        adapter.submit(rows)
        binding.empty.text = emptyText
        binding.empty.isVisible = rows.isEmpty()
        binding.list.isVisible = rows.isNotEmpty()
        if (focusIndex != null && rows.isNotEmpty()) focusRow(focusIndex.coerceIn(0, rows.lastIndex))
    }

    private fun focusRow(index: Int) {
        val manager = requireContext().getSystemService<AccessibilityManager>()
        if (manager?.isTouchExplorationEnabled != true) return
        val list = binding.list
        list.scrollToPosition(index)
        list.post {
            if (!isViewReady) return@post
            list.findViewHolderForAdapterPosition(index)?.itemView
                ?.performAccessibilityAction(AccessibilityNodeInfoCompat.ACTION_ACCESSIBILITY_FOCUS, null)
        }
    }

    protected fun announce(text: String) = main.announce(text)
}

/** Uma tela que tem nome: vai na barra do alto e é o que o TalkBack anuncia ao abri-la. */
interface Titled {
    val screenTitle: String
}
