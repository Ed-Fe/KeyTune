package io.github.edfe.keytune.ui

import android.os.Bundle
import android.text.TextWatcher
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.widget.PopupMenu
import android.widget.SeekBar
import androidx.core.widget.doAfterTextChanged
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.RecyclerView
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.databinding.ItemRowBinding
import io.github.edfe.keytune.databinding.ItemRowEditorBinding
import io.github.edfe.keytune.playback.Cues
import kotlin.math.roundToInt

/** Uma ação secundária de uma linha: aparece nas ações do TalkBack e no menu do toque longo. */
data class RowAction(val label: String, val run: () -> Unit)

/**
 * Uma linha de ajuste: uma barra de 0 a [steps], que anda um passo por gesto do TalkBack
 * (deslizar para cima ou para baixo) e diz [state] (por exemplo, "+2 dB").
 */
data class RowSlider(
    val steps: Int,
    val value: Int,
    val state: String,
    val enabled: Boolean = true,
    val onChange: (Int) -> Unit,
)

/** Um campo de edição embutido, com a opção de remover o valor ao salvar. */
data class RowEditor(
    val value: String,
    val inputType: Int,
    val clearLabel: String,
    val clear: Boolean,
    val enabled: Boolean,
    val onText: (String) -> Unit,
    val onClear: (Boolean) -> Unit,
)

/**
 * Uma linha de lista, a mesma em todas as telas. O TalkBack lê o título e o detalhe juntos,
 * como um item só; o toque duplo faz [clickLabel], e as outras ações ficam nas ações do
 * TalkBack (e no toque longo, para quem não usa leitor de tela).
 *
 * Com [checked], a linha é uma chave (Ligado ou Desligado) e o toque a alterna. Com
 * [slider], é uma barra de ajuste. Com [heading], é o título de um grupo de linhas, que o
 * TalkBack anuncia como cabeçalho e que não faz nada ao tocar.
 */
data class Row(
    val id: String,
    val title: String,
    val detail: String = "",
    val clickLabel: String? = null,
    val onClick: (() -> Unit)? = null,
    val actions: List<RowAction> = emptyList(),
    val checked: Boolean? = null,
    val slider: RowSlider? = null,
    val heading: Boolean = false,
    val editor: RowEditor? = null,
)

class RowAdapter : RecyclerView.Adapter<RowAdapter.Holder>() {
    var rows: List<Row> = emptyList()
        private set

    /**
     * A última linha em que o foco esteve (o do TalkBack ou o do teclado): é dela que o
     * Localizar parte, como a seleção do Windows. Fica guardada quando o foco sai da lista.
     */
    var focusedRowId: String? = null

    class Holder(val binding: ItemRowBinding) : RecyclerView.ViewHolder(binding.root) {
        var actionIds: List<Int> = emptyList()
        var editorBinding: ItemRowEditorBinding? = null
        var editorWatcher: TextWatcher? = null

        /**
         * O estado da chave que o TalkBack ouve. Muda logo depois do toque, quando a tela já
         * trocou a linha, sem esperar a lista revincular a vista no próximo quadro.
         */
        var checked: Boolean? = null
    }

    /**
     * Mostra [newRows]. Quando é a mesma tela atualizada (um valor mudou, uma linha entrou ou
     * saiu), as linhas que ficam são as mesmas vistas: o foco do TalkBack não pula para o
     * topo depois de escolher um valor. Uma lista nova (outra pasta, outra busca) é refeita.
     */
    fun submit(newRows: List<Row>) {
        val old = rows
        rows = newRows
        when {
            old.size == newRows.size && old.indices.all { old[it].id == newRows[it].id && typeOf(old[it]) == typeOf(newRows[it]) } ->
                notifyItemRangeChanged(0, newRows.size, SAME_VIEW)
            isSameScreen(old, newRows) -> DiffUtil.calculateDiff(RowDiff(old, newRows), false).dispatchUpdatesTo(this)
            else -> {
                @Suppress("NotifyDataSetChanged")
                notifyDataSetChanged()
            }
        }
    }

    /** Listas curtas que dividem a maior parte das linhas: a mesma tela com uma parte a mais ou a menos. */
    private fun isSameScreen(old: List<Row>, new: List<Row>): Boolean {
        if (old.isEmpty() || new.isEmpty() || old.size > DIFF_LIMIT || new.size > DIFF_LIMIT) return false
        val oldIds = old.mapTo(HashSet()) { it.id }
        val kept = new.count { it.id in oldIds }
        // Só entraram ou só saíram linhas (uma chave mostrou ou escondeu as que dependem dela,
        // como o AutoDJ ligado e desligado): é a mesma tela, por menor que seja a parte que fica.
        if (kept == new.size || kept == old.size) return true
        return kept * 2 >= maxOf(old.size, new.size)
    }

    private class RowDiff(private val old: List<Row>, private val new: List<Row>) : DiffUtil.Callback() {
        override fun getOldListSize() = old.size
        override fun getNewListSize() = new.size
        override fun areItemsTheSame(oldItemPosition: Int, newItemPosition: Int) =
            old[oldItemPosition].id == new[newItemPosition].id && typeOf(old[oldItemPosition]) == typeOf(new[newItemPosition])
        // As linhas guardam ações (lambdas), que nunca são iguais: toda linha que fica é revinculada na mesma vista.
        override fun areContentsTheSame(oldItemPosition: Int, newItemPosition: Int) = false
        override fun getChangePayload(oldItemPosition: Int, newItemPosition: Int): Any = SAME_VIEW
    }

    /**
     * Troca uma linha só, na mesma vista: o foco do TalkBack fica nela e ele lê o valor novo
     * (é o que uma barra de ajuste precisa), e um arrasto em andamento não é interrompido.
     */
    fun replace(row: Row) {
        val index = rows.indexOfFirst { it.id == row.id }
        if (index < 0) return
        rows = rows.toMutableList().also { it[index] = row }
        notifyItemChanged(index, SAME_VIEW)
    }

    /**
     * Põe [more] no fim e tira [dropCount] linhas a partir de [dropFrom], sem refazer a
     * lista: as linhas que ficam são as mesmas vistas, e o foco do TalkBack não sai de onde
     * está (é o que o chat ao vivo precisa quando chegam mensagens).
     */
    fun appendAndDrop(more: List<Row>, dropFrom: Int = 0, dropCount: Int = 0) {
        val list = rows.toMutableList()
        if (dropCount > 0 && dropFrom in list.indices) {
            val count = dropCount.coerceAtMost(list.size - dropFrom)
            repeat(count) { list.removeAt(dropFrom) }
            rows = list.toList()
            notifyItemRangeRemoved(dropFrom, count)
        }
        if (more.isNotEmpty()) {
            val start = rows.size
            rows = rows + more
            notifyItemRangeInserted(start, more.size)
        }
    }

    override fun getItemCount(): Int = rows.size

    override fun getItemViewType(position: Int): Int = typeOf(rows[position])

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
        val binding = ItemRowBinding.inflate(LayoutInflater.from(parent.context), parent, false)
        if (viewType == TYPE_HEADING) {
            // O título de um grupo: menor, na cor de destaque, sem fundo de toque.
            binding.root.background = null
            binding.root.isFocusable = false
            binding.root.minimumHeight = 0
            binding.root.setPaddingRelative(binding.root.paddingStart, dp(parent, 20), binding.root.paddingEnd, dp(parent, 4))
            binding.title.setTextAppearance(com.google.android.material.R.style.TextAppearance_Material3_TitleSmall)
            binding.title.setTextColor(
                com.google.android.material.color.MaterialColors.getColor(binding.title, androidx.appcompat.R.attr.colorPrimary),
            )
            ViewCompat.setAccessibilityHeading(binding.root, true)
        }
        val holder = Holder(binding)
        if (viewType == TYPE_EDITOR) {
            holder.editorBinding = ItemRowEditorBinding.bind(binding.rowEditorStub.inflate())
            binding.root.background = null
            binding.root.isFocusable = false
            binding.root.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            binding.title.isVisible = false
            binding.detail.isVisible = false
        } else if (viewType != TYPE_HEADING) {
            binding.root.setOnKeyListener(edgeKeys(holder, fromBar = false))
            binding.slider.setOnKeyListener(edgeKeys(holder, fromBar = true))
        }
        return holder
    }

    /**
     * O som da borda, como o `list_edge_sound` do Windows: a seta para cima na primeira linha
     * ou para baixo na última toca [Cue.LIST_EDGE] uma vez (segurar a tecla não repete). A
     * tecla segue o caminho dela: o foco anda como sempre.
     */
    private fun edgeKeys(holder: Holder, fromBar: Boolean) = View.OnKeyListener { view, keyCode, event ->
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0 && event.hasNoModifiers()) {
            val position = holder.bindingAdapterPosition
            if (position != RecyclerView.NO_POSITION && atEdge(position, keyCode, fromBar)) Cues.play(view.context, Cue.LIST_EDGE)
        }
        false
    }

    /**
     * Se [keyCode] pede para passar da primeira ou da última linha. Os títulos de grupo não
     * recebem o foco do teclado, então não contam. Numa linha de ajuste, a seta para baixo
     * vai do nome para a barra (não é a borda); da barra, a seta para cima volta ao nome.
     */
    private fun atEdge(position: Int, keyCode: Int, fromBar: Boolean): Boolean {
        val row = rows.getOrNull(position) ?: return false
        return when (keyCode) {
            KeyEvent.KEYCODE_DPAD_UP -> !fromBar && (0 until position).none { !rows[it].heading }
            KeyEvent.KEYCODE_DPAD_DOWN ->
                (fromBar || row.slider == null || !row.slider.enabled) && (position + 1 until rows.size).none { !rows[it].heading }
            else -> false
        }
    }

    override fun onBindViewHolder(holder: Holder, position: Int, payloads: MutableList<Any>) =
        onBindViewHolder(holder, position)

    override fun onBindViewHolder(holder: Holder, position: Int) {
        val row = rows[position]
        val binding = holder.binding
        val view = binding.root
        if (row.editor != null) {
            bindEditor(holder, row.title, row.detail, row.editor)
            return
        }
        binding.title.text = row.title
        binding.detail.text = row.detail
        binding.detail.isVisible = row.detail.isNotEmpty()
        if (row.heading) return

        binding.toggle.isVisible = row.checked != null
        binding.toggle.isChecked = row.checked == true
        holder.checked = row.checked
        bindSlider(binding.slider, row.title, row.slider)

        view.setOnFocusChangeListener { _, hasFocus -> if (hasFocus) focusedRowId = row.id }
        view.setOnClickListener(row.onClick?.let { action -> View.OnClickListener { click(holder, row, action) } })
        view.isClickable = row.onClick != null

        holder.actionIds.forEach { ViewCompat.removeAccessibilityAction(view, it) }
        holder.actionIds = row.actions.map { action ->
            ViewCompat.addAccessibilityAction(view, action.label) { _, _ ->
                action.run()
                true
            }
        }
        if (row.actions.isEmpty()) {
            view.setOnLongClickListener(null)
            view.isLongClickable = false
        } else {
            view.setOnLongClickListener { anchor ->
                val menu = PopupMenu(anchor.context, anchor)
                row.actions.forEachIndexed { index, action -> menu.menu.add(0, index, index, action.label) }
                menu.setOnMenuItemClickListener { item ->
                    row.actions.getOrNull(item.itemId)?.run?.invoke()
                    true
                }
                menu.show()
                true
            }
        }

        ViewCompat.setAccessibilityDelegate(view, RowDelegate(row, holder) { focusedRowId = row.id })
    }

    private fun bindEditor(holder: Holder, title: String, help: String, editor: RowEditor) {
        val binding = checkNotNull(holder.editorBinding)
        val input = binding.rowEditorInput
        holder.editorWatcher?.let(input::removeTextChangedListener)
        binding.rowEditorClear.setOnCheckedChangeListener(null)
        binding.rowEditorLayout.hint = title
        binding.rowEditorLayout.helperText = help
        if (input.inputType != editor.inputType) input.inputType = editor.inputType
        if (input.text?.toString() != editor.value) input.setText(editor.value)
        input.isEnabled = editor.enabled && !editor.clear
        binding.rowEditorClear.text = editor.clearLabel
        binding.rowEditorClear.isChecked = editor.clear
        binding.rowEditorClear.isEnabled = editor.enabled
        binding.rowEditorClear.setOnCheckedChangeListener { _, checked ->
            input.isEnabled = editor.enabled && !checked
            editor.onClear(checked)
        }
        holder.editorWatcher = input.doAfterTextChanged { editor.onText(it.toString()) }
    }

    /**
     * O toque numa linha. Numa chave, a tela troca a linha (e a lista dela) na hora, mas a
     * vista só é revinculada no próximo quadro, e o TalkBack, que lê a linha logo depois do
     * toque, diria o estado antigo. Então a chave da vista já mostra o estado da linha nova.
     * Se a tela recusou a mudança (a linha continua a mesma), o estado não muda.
     */
    private fun click(holder: Holder, row: Row, action: () -> Unit) {
        action()
        if (row.checked == null) return
        val now = rows.firstOrNull { it.id == row.id && !it.heading }?.checked ?: return
        holder.checked = now
        holder.binding.toggle.isChecked = now
    }

    /**
     * A barra de uma linha de ajuste é um controle à parte, depois do nome e da ajuda, como
     * no Windows: o TalkBack lê a linha ("Volume dos sons de aviso", e a explicação) e, no
     * próximo gesto, a barra, com o nome dela antes do valor que ele diz ao mexer.
     */
    private fun bindSlider(bar: SeekBar, title: String, slider: RowSlider?) {
        bar.setOnSeekBarChangeListener(null)
        bar.isVisible = slider != null
        if (slider == null) {
            ViewCompat.setAccessibilityDelegate(bar, null)
            return
        }
        bar.contentDescription = title
        ViewCompat.setStateDescription(bar, slider.state)
        ViewCompat.setAccessibilityDelegate(bar, SliderDelegate(slider))
        bar.max = slider.steps
        bar.keyProgressIncrement = 1
        if (bar.progress != slider.value) bar.progress = slider.value
        bar.isEnabled = slider.enabled
        bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                if (fromUser) slider.onChange(progress)
            }

            override fun onStartTrackingTouch(seekBar: SeekBar) = Unit

            override fun onStopTrackingTouch(seekBar: SeekBar) = Unit
        })
    }

    /** O que o TalkBack ouve de cada linha: o toque, "Mais ações", a chave ou a barra. */
    private class RowDelegate(
        private val row: Row,
        private val holder: Holder,
        private val onFocused: () -> Unit,
    ) : AccessibilityDelegateCompat() {
        override fun sendAccessibilityEvent(host: View, eventType: Int) {
            if (eventType == AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED) onFocused()
            super.sendAccessibilityEvent(host, eventType)
        }

        override fun onInitializeAccessibilityEvent(host: View, event: AccessibilityEvent) {
            super.onInitializeAccessibilityEvent(host, event)
            // O evento do toque leva o estado novo da chave.
            holder.checked?.let { event.isChecked = it }
        }

        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            val clickLabel = row.clickLabel
            if (clickLabel != null && row.onClick != null) {
                info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat(AccessibilityNodeInfoCompat.ACTION_CLICK, clickLabel))
            }
            if (row.actions.isNotEmpty()) {
                // O toque longo abre o mesmo menu das ações; para o TalkBack, ele é "Mais ações".
                info.addAction(
                    AccessibilityNodeInfoCompat.AccessibilityActionCompat(
                        AccessibilityNodeInfoCompat.ACTION_LONG_CLICK,
                        host.context.getString(R.string.row_more_actions),
                    ),
                )
            }
            holder.checked?.let { checked ->
                // Uma chave: o TalkBack diz "Ligado" ou "Desligado" e "chave".
                info.className = android.widget.Switch::class.java.name
                info.isCheckable = true
                info.isChecked = checked
            }
        }
    }

    /**
     * O que o TalkBack ouve da barra de uma linha de ajuste: o nome (a descrição da barra), o
     * valor ([RowSlider.state]) e "controle deslizante"; anda um passo por gesto.
     */
    internal class SliderDelegate(private val slider: RowSlider) : AccessibilityDelegateCompat() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = SeekBar::class.java.name
            info.rangeInfo = AccessibilityNodeInfoCompat.RangeInfoCompat.obtain(
                AccessibilityNodeInfoCompat.RangeInfoCompat.RANGE_TYPE_INT,
                0f,
                slider.steps.toFloat(),
                slider.value.toFloat(),
            )
            // Tira os passos da própria SeekBar (um vigésimo da barra); ficam só os de baixo.
            info.removeAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SCROLL_FORWARD)
            info.removeAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SCROLL_BACKWARD)
            info.removeAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SET_PROGRESS)
            // Uma barra travada (as bandas de um preset embutido) é lida como desativada.
            info.isEnabled = slider.enabled
            if (slider.enabled) {
                if (slider.value < slider.steps) info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SCROLL_FORWARD)
                if (slider.value > 0) info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SCROLL_BACKWARD)
                info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat.ACTION_SET_PROGRESS)
            }
        }

        override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
            if (!slider.enabled) return super.performAccessibilityAction(host, action, args)
            // Um passo por gesto: sem isso o TalkBack andaria um vigésimo da barra.
            val target = when (action) {
                AccessibilityNodeInfoCompat.ACTION_SCROLL_FORWARD -> slider.value + 1
                AccessibilityNodeInfoCompat.ACTION_SCROLL_BACKWARD -> slider.value - 1
                android.R.id.accessibilityActionSetProgress ->
                    args?.getFloat(AccessibilityNodeInfoCompat.ACTION_ARGUMENT_PROGRESS_VALUE)?.roundToInt() ?: return false
                else -> return super.performAccessibilityAction(host, action, args)
            }.coerceIn(0, slider.steps)
            if (target != slider.value) slider.onChange(target)
            return true
        }
    }

    private companion object {
        const val TYPE_ROW = 0
        const val TYPE_HEADING = 1
        const val TYPE_EDITOR = 2

        fun typeOf(row: Row) = when {
            row.editor != null -> TYPE_EDITOR
            row.heading -> TYPE_HEADING
            else -> TYPE_ROW
        }
        val SAME_VIEW = Any()
        const val DIFF_LIMIT = 400

        fun dp(parent: View, value: Int): Int = (value * parent.resources.displayMetrics.density).roundToInt()
    }
}
