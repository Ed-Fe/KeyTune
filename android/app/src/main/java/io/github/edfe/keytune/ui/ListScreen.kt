package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityManager
import android.view.inputmethod.EditorInfo
import android.widget.PopupMenu
import androidx.activity.OnBackPressedCallback
import androidx.core.content.getSystemService
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.fragment.app.Fragment
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.SimpleItemAnimator
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.databinding.FragmentListBinding

/** Uma ação da tela: com uma só, ela vira o botão ao lado do nome da lista; com mais, o menu Ações. */
data class ScreenAction(val label: String, val run: () -> Unit)

/**
 * A base das telas de lista, na ordem do KeyTune para Windows: a busca opcional, o nome
 * da lista atual (cabeçalho para o TalkBack) com o botão de ações da tela, e a lista.
 * Cada tela só monta as linhas. Quando a tela abre uma lista dentro de outra (uma pasta,
 * os resultados da busca), [setCanGoBack] faz o Voltar voltar à lista anterior com [onBack].
 */
abstract class ListScreen : Fragment(R.layout.fragment_list), Titled {
    private var _binding: FragmentListBinding? = null
    protected val binding: FragmentListBinding get() = _binding!!
    protected val isViewReady: Boolean get() = _binding != null
    protected val adapter = RowAdapter()
    private var actions: List<ScreenAction> = emptyList()
    private var canGoBack = false

    private val backCallback = object : OnBackPressedCallback(false) {
        override fun handleOnBackPressed() = onBack()
    }

    protected val main: MainActivity get() = requireActivity() as MainActivity
    protected val app: KeyTuneApp get() = requireContext().applicationContext as KeyTuneApp

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        _binding = FragmentListBinding.bind(view)
        binding.list.layoutManager = LinearLayoutManager(requireContext())
        binding.list.adapter = adapter
        // Uma linha trocada fica na mesma vista, sem piscar: o foco do TalkBack não sai dela.
        (binding.list.itemAnimator as? SimpleItemAnimator)?.supportsChangeAnimations = false
        ViewCompat.setAccessibilityHeading(binding.heading, true)
        ViewCompat.setAccessibilityPaneTitle(view, screenTitle)
        binding.actionsButton.setOnClickListener { button -> runActions(button) }
        requireActivity().onBackPressedDispatcher.addCallback(viewLifecycleOwner, backCallback)
        updateBack()
    }

    override fun onDestroyView() {
        _binding = null
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        updateBack()
    }

    /** Diz se o Voltar desta tela volta a uma lista anterior em vez de fechar a tela. */
    protected fun setCanGoBack(value: Boolean) {
        canGoBack = value
        updateBack()
    }

    /** O que o Voltar faz quando [setCanGoBack] está ligado. */
    protected open fun onBack() {}

    private fun updateBack() {
        backCallback.isEnabled = canGoBack && !isHidden
    }

    protected fun setHeading(text: String) {
        binding.heading.text = text
        binding.heading.isVisible = text.isNotEmpty()
        updateHeadingRow()
    }

    private fun updateHeadingRow() {
        binding.headingRow.isVisible = binding.heading.isVisible || binding.actionsButton.isVisible
    }

    /**
     * As ações da tela. Uma só aparece como botão com o próprio nome; mais de uma ficam
     * no botão Ações, que abre um menu. O botão é sempre o mesmo, então o foco do TalkBack
     * fica nele quando o texto muda (por exemplo, Assinar vira Cancelar assinatura).
     */
    protected fun setActions(actions: List<ScreenAction>) {
        this.actions = actions
        val button = binding.actionsButton
        button.text = actions.singleOrNull()?.label ?: getString(R.string.screen_actions)
        button.isVisible = actions.isNotEmpty()
        updateHeadingRow()
    }

    private fun runActions(anchor: View) {
        actions.singleOrNull()?.let { it.run(); return }
        val popup = PopupMenu(requireContext(), anchor)
        actions.forEachIndexed { index, action -> popup.menu.add(0, index, index, action.label) }
        popup.setOnMenuItemClickListener { item ->
            actions.getOrNull(item.itemId)?.run?.invoke()
            true
        }
        popup.show()
    }

    /**
     * Mostra a opção da busca (o Tipo do KeyTube, por exemplo) num botão entre a caixa e o
     * Buscar, como no Windows. Texto vazio esconde o botão.
     */
    protected fun setSearchOption(label: String, onClick: () -> Unit) = showOption(binding.searchOption, label, onClick)

    /** A primeira opção da busca, antes do Tipo: o "Onde buscar" do KeyTube. */
    protected fun setSearchSource(label: String, onClick: () -> Unit) = showOption(binding.searchSource, label, onClick)

    private fun showOption(button: android.widget.Button, label: String, onClick: () -> Unit) {
        button.text = label
        button.isVisible = label.isNotEmpty()
        button.setOnClickListener { onClick() }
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

    /**
     * Acrescenta linhas no fim (e tira [dropCount] a partir de [dropFrom]) sem refazer a
     * lista nem mexer no foco: as mensagens novas do chat ao vivo entram assim.
     */
    protected fun appendRows(more: List<Row>, emptyText: String, dropFrom: Int = 0, dropCount: Int = 0) {
        adapter.appendAndDrop(more, dropFrom, dropCount)
        val empty = adapter.rows.isEmpty()
        binding.empty.text = emptyText
        binding.empty.isVisible = empty
        binding.list.isVisible = !empty
    }

    /** Troca uma linha (pelo id) sem refazer a lista: é o que as chaves e as barras usam. */
    protected fun replaceRow(row: Row) = adapter.replace(row)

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

    /** Um aviso de uma categoria que a pessoa pode calar em Preferências, Acessibilidade. */
    protected fun announce(text: String, kind: AnnounceKind) = main.announce(text, kind)
}

/** Uma tela que tem nome: vai na barra do alto e é o que o TalkBack anuncia ao abri-la. */
interface Titled {
    val screenTitle: String
}
