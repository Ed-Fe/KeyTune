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
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.ListFind
import io.github.edfe.keytune.databinding.FragmentListBinding
import io.github.edfe.keytune.playback.Cues

/** Uma ação da tela: com uma só, ela vira o botão ao lado do nome da lista; com mais, o menu Ações. */
data class ScreenAction(
    val label: String,
    /** Para uma ação que só existe às vezes: as que valem agora, vistas de novo ao abrir o menu. */
    val expand: (() -> List<ScreenAction>)? = null,
    val run: () -> Unit,
)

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
    /** As ações como a tela as deu, com o lugar do Localizar ([findAction]) ainda marcado. */
    private var screenActions: List<ScreenAction> = emptyList()
    /** As ações à vista, com o Localizar no lugar marcado. */
    private var actions: List<ScreenAction> = emptyList()
    private var canGoBack = false
    /** O texto do último Localizar desta tela; com ele, o F3 e o Localizar o próximo repetem a busca. */
    private var findQuery = ""
    /** O lugar do Localizar nas ações da tela; [setActions] o troca pelas ações de verdade. */
    private val findSlot = ScreenAction("") {}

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
        stopWatchingRowState()
        _binding = null
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        updateBack()
        // De volta de uma lista aberta por cima: o foco vai à linha que a abriu.
        if (!hidden) {
            val returning = returnFocusId
            returnFocusId = null
            indexOfRow(adapter.rows, returning)?.let { focusRow(it, returning = true) }
        }
        // O que tocou ou o marcador que mudou enquanto a tela estava escondida aparece ao voltar a ela.
        if (!hidden && rowStateDirty) {
            rowStateDirty = false
            rowStateChanged?.invoke()
        }
    }

    /** Diz se o Voltar desta tela volta a uma lista anterior em vez de fechar a tela. */
    protected fun setCanGoBack(value: Boolean) {
        canGoBack = value
        updateBack()
    }

    /**
     * Se o Voltar desta tela volta a uma pasta em vez de fechar a tela. A barra do alto
     * pergunta aqui, e não ao despachante do Voltar: no meio de um popBackStack ele ainda
     * conta o Voltar do FragmentManager.
     */
    open val handlesBack: Boolean get() = canGoBack && !isHidden

    /** O botão da barra consulta a lista que está à vista, não um callback de outra tela. */
    fun goBackWithinScreen(): Boolean {
        if (!isViewReady || !handlesBack) return false
        onBack()
        return true
    }

    /** O que o Voltar faz quando [setCanGoBack] está ligado. */
    protected open fun onBack() {}

    private fun updateBack() {
        backCallback.isEnabled = canGoBack && !isHidden
        // O Voltar do alto da tela aparece enquanto há uma pasta para onde voltar.
        (activity as? MainActivity)?.refreshNavigation()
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
        screenActions = actions
        showActions()
    }

    /**
     * O "Baixar as que falharam", que só aparece enquanto há falhas: as da lista [listName], ou
     * todas sem ela. O nome é visto ao abrir o menu, porque a lista pode ter mudado de nome.
     */
    protected fun failedDownloadsAction(listName: () -> String? = { null }): ScreenAction =
        ScreenAction("", expand = { DownloadActions.failedActions(main, listName()) }) {}

    private fun showActions() {
        actions = screenActions.flatMap { if (it === findSlot) findActions() else it.expand?.invoke() ?: listOf(it) }
        val button = binding.actionsButton
        button.text = actions.singleOrNull()?.label ?: getString(R.string.screen_actions)
        button.isVisible = actions.isNotEmpty()
        updateHeadingRow()
    }

    private fun runActions(anchor: View) {
        showActions()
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
        if (rows.isEmpty() && binding.list.hasFocus()) keyboardWasInList = true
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

    // --- Pastas (a mesma forma em todas as telas, como na biblioteca) ---------------

    /**
     * A linha "Pasta acima", a primeira de uma pasta que está dentro de outra: o detalhe é o
     * nome da pasta de cima ([parentName]), e tocar nela volta para lá com [goUp].
     */
    protected fun upRow(parentName: String, goUp: () -> Unit) = Row(
        id = UP_ROW_ID,
        title = getString(R.string.library_up),
        detail = parentName,
        clickLabel = getString(R.string.library_up_action),
        onClick = goUp,
    )

    /**
     * A linha de uma pasta: o detalhe diz "Pasta" (e [detail], como o número de itens), e
     * tocar nela a abre ([open]).
     */
    protected fun folderRow(
        id: String,
        title: String,
        detail: String = "",
        actions: List<RowAction> = emptyList(),
        open: () -> Unit,
    ) = Row(
        id = id,
        title = title,
        detail = listOf(getString(R.string.library_kind_folder), detail).filter { it.isNotEmpty() }.joinToString(". "),
        clickLabel = getString(R.string.open),
        onClick = open,
        actions = actions,
    )

    /** Onde está a linha [id] em [rows], ou null sem ela. */
    protected fun indexOfRow(rows: List<Row>, id: String?): Int? =
        id?.let { wanted -> rows.indexOfFirst { it.id == wanted }.takeIf { it >= 0 } }

    // --- Listas abertas por cima de outra como pastas (um álbum, um podcast) ----------

    /** O nome da lista à vista: é o que a Pasta acima de uma lista aberta por cima dela mostra. */
    protected open val listName: String get() = screenTitle

    /** Esta lista como a de baixo de uma lista que ela abre por cima, como uma pasta. */
    protected fun asParent(): ParentList {
        val path = if (isViewReady) binding.heading.text.toString() else ""
        returnFocusId = adapter.focusedRowId
        return ParentList(listName, path.ifEmpty { listName })
    }

    /** A lista de baixo, quando esta foi aberta por cima de outra como uma pasta; null quando não. */
    protected val parentList: ParentList? get() = ParentList.from(arguments)

    /** O nome desta lista no alto: com o caminho até ela, quando foi aberta como uma pasta. */
    protected fun nestedHeading(name: String): String = parentList?.let { "${it.path} / $name" } ?: name

    /** A Pasta acima de uma lista aberta como pasta, que a fecha com [closeNested]; null nas outras. */
    protected fun nestedUpRow(): Row? = parentList?.let { parent -> upRow(parent.name) { closeNested() } }

    /** Fecha esta lista, aberta por cima de outra, com o som de volta, como ao sair de uma pasta. */
    protected fun closeNested() {
        val manager = parentFragmentManager
        // Um segundo Voltar antes de a tela sair fecharia também a de baixo.
        if (isRemoving || manager.isStateSaved) return
        Cues.play(Cue.BACK)
        manager.popBackStackImmediate()
    }

    /** A linha que abriu a lista de cima (com [asParent]), para o foco voltar a ela. */
    private var returnFocusId: String? = null

    /** Se o foco do teclado estava na lista quando ela se esvaziou para carregar. */
    private var keyboardWasInList = false

    private fun focusRow(index: Int, returning: Boolean = false) {
        val manager = requireContext().getSystemService<AccessibilityManager>()
        val talkBack = manager?.isTouchExplorationEnabled == true
        val list = binding.list
        // Com teclado e sem TalkBack, o foco também vai à linha: o próximo Tab ou seta parte dela.
        // (Ao voltar de outra tela, ou depois de a lista se esvaziar para carregar, ela perdeu o
        // foco; fora do modo de toque, o teclado continua sendo o caminho.)
        val keyboard = !talkBack && (list.hasFocus() || keyboardWasInList || (returning && !list.isInTouchMode))
        keyboardWasInList = false
        if (!talkBack && !keyboard) return
        list.scrollToPosition(index)
        list.post {
            if (!isViewReady) return@post
            val row = list.findViewHolderForAdapterPosition(index)?.itemView ?: return@post
            if (talkBack) {
                row.performAccessibilityAction(AccessibilityNodeInfoCompat.ACTION_ACCESSIBILITY_FOCUS, null)
            } else {
                row.requestFocus()
            }
        }
    }

    // --- Localizar (Ctrl+F, F3 e Shift+F3 do Windows) ----------------------------

    /**
     * O lugar do Localizar nas ações de uma tela de lista sem caixa de busca: a tela o põe
     * na lista do [setActions] onde as ferramentas gerais ficam (antes de Apagar ou Limpar),
     * e ele vira Localizar… e, depois da primeira busca, Localizar o próximo. Só as telas que
     * o põem atendem ao `Ctrl+F` e ao `F3`.
     */
    protected fun findAction(): ScreenAction = findSlot

    private fun findActions(): List<ScreenAction> = buildList {
        add(ScreenAction(getString(R.string.find_in_list)) { openFind() })
        if (findQuery.isNotEmpty()) add(ScreenAction(getString(R.string.find_next)) { findAgain(forward = true) })
    }

    /** Se esta tela tem o Localizar agora. */
    val canFind: Boolean get() = isViewReady && screenActions.any { it === findSlot }

    /** O `Ctrl+F`: pergunta o texto, com o último já escrito, e vai à primeira linha que o tem. */
    fun openFind() {
        if (!canFind) return
        if (adapter.rows.none { !it.heading }) {
            announce(getString(R.string.find_nothing_here), AnnounceKind.ERRORS)
            return
        }
        Dialogs.askText(requireContext(), getString(R.string.find_title), getString(R.string.find_label), initial = findQuery) { text ->
            if (!isViewReady) return@askText
            val first = findQuery.isEmpty()
            findQuery = text
            if (first) showActions()
            runFind(forward = true, includeStart = true)
        }
    }

    /** O `F3` (e o `Shift+F3`, sem [forward]): o próximo resultado; sem busca ainda, abre a caixa, como no Windows. */
    fun findAgain(forward: Boolean) {
        if (!canFind) return
        if (findQuery.isEmpty()) {
            openFind()
            return
        }
        runFind(forward, includeStart = false)
    }

    /**
     * Vai à linha achada. O resultado não é anunciado: o TalkBack lê a linha quando o foco
     * chega nela, e um aviso por cima atropelaria essa leitura, como no Windows.
     */
    private fun runFind(forward: Boolean, includeStart: Boolean) {
        val rows = adapter.rows
        val start = adapter.focusedRowId?.let { id -> rows.indexOfFirst { it.id == id } }?.takeIf { it >= 0 }
        val target = ListFind.next(rows.size, start, forward, includeStart) { index ->
            val row = rows[index]
            !row.heading && ListFind.matches(listOf(row.title, row.detail), findQuery)
        }
        if (target == null) {
            announce(getString(R.string.find_no_match, findQuery), AnnounceKind.ERRORS)
            return
        }
        adapter.focusedRowId = rows[target].id
        focusFound(target)
    }

    /**
     * O foco na linha achada: o do TalkBack, ou o do teclado sem ele. Espera a caixa do
     * Localizar fechar, para o TalkBack não devolver o foco ao botão Ações por cima.
     */
    private fun focusFound(index: Int) {
        val list = binding.list
        list.scrollToPosition(index)
        list.postDelayed({
            if (!isViewReady) return@postDelayed
            val view = list.findViewHolderForAdapterPosition(index)?.itemView ?: return@postDelayed
            val manager = requireContext().getSystemService<AccessibilityManager>()
            if (manager?.isTouchExplorationEnabled == true) {
                view.performAccessibilityAction(AccessibilityNodeInfoCompat.ACTION_ACCESSIBILITY_FOCUS, null)
            } else {
                view.requestFocus()
            }
        }, FIND_FOCUS_DELAY_MS)
    }

    // --- O que está tocando e os marcadores, nas linhas -----------------------------

    private var rowStateChanged: (() -> Unit)? = null
    private var rowStateDirty = false
    private val rowStatePlayerListener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.contains(Player.EVENT_MEDIA_ITEM_TRANSITION)) onRowStateChanged()
        }
    }
    private val rowStateConnection: (MediaController) -> Unit = { onRowStateChanged() }
    private val rowStateMarks: () -> Unit = { onRowStateChanged() }

    /**
     * Refaz as linhas com [onChange] quando a mídia que toca muda ou quando um favorito ou
     * uma avaliação muda, como o `▶` e os marcadores da lista do Windows. [onChange] deve
     * refazer as linhas no lugar (as mesmas, sem foco), para o foco do TalkBack não sair de onde está.
     * Com a tela escondida, espera ela voltar.
     */
    protected fun watchRowState(onChange: () -> Unit) {
        stopWatchingRowState()
        watchingRowState = true
        main.hub.addPlayerListener(rowStatePlayerListener)
        // O ouvinte da conexão é chamado já, com o player conectado; as linhas acabaram de ser feitas.
        main.hub.addConnectionListener(rowStateConnection)
        app.libraryMarks.addListener(rowStateMarks)
        rowStateChanged = onChange
    }

    private var watchingRowState = false

    private fun stopWatchingRowState() {
        if (!watchingRowState) return
        watchingRowState = false
        rowStateChanged = null
        rowStateDirty = false
        main.hub.removePlayerListener(rowStatePlayerListener)
        main.hub.removeConnectionListener(rowStateConnection)
        app.libraryMarks.removeListener(rowStateMarks)
    }

    private fun onRowStateChanged() {
        val change = rowStateChanged ?: return
        if (!isViewReady) return
        if (isHidden) rowStateDirty = true else change()
    }

    /** O endereço (o mediaId) do que está tocando, ou null sem nada. */
    protected val currentMediaId: String?
        get() = main.hub.controller?.currentMediaItem?.mediaId?.takeIf { it.isNotEmpty() }

    /** Ctrl+Shift+K respeita o arquivo local com foco, quando a tela tem esta ação. */
    fun openFocusedConversion(): Boolean {
        if (!isViewReady || !binding.list.hasFocus()) return false
        val label = getString(R.string.conversion_title)
        val action = adapter.rows.firstOrNull { it.id == adapter.focusedRowId }?.actions?.firstOrNull { it.label == label }
        action?.run?.invoke()
        return action != null
    }

    /**
     * O detalhe de uma linha de mídia: "Tocando" quando é ela que toca, o favorito e as
     * estrelas dela, e depois o detalhe de sempre ([base]). Por exemplo, "Tocando. Favorito, 5 estrelas. MP3".
     */
    protected fun mediaDetail(mediaId: String, playing: Boolean, base: String, withMarks: Boolean = true): String {
        val marks = if (withMarks) LibraryMarkActions.marksText(requireContext(), mediaId) else ""
        return listOf(if (playing) getString(R.string.row_playing) else "", marks, base).filter { it.isNotEmpty() }.joinToString(". ")
    }

    protected fun announce(text: String) = main.announce(text)

    /** Um aviso de uma categoria que a pessoa pode calar em Preferências, Acessibilidade. */
    protected fun announce(text: String, kind: AnnounceKind) = main.announce(text, kind)
}

private const val FIND_FOCUS_DELAY_MS = 250L

/** O id da linha "Pasta acima" ([ListScreen.upRow]). */
const val UP_ROW_ID = "up"

/** Uma tela que tem nome: vai na barra do alto e é o que o TalkBack anuncia ao abri-la. */
interface Titled {
    val screenTitle: String
}
