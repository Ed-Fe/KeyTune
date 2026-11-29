package io.github.edfe.keytune.ui

import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.PopupMenu
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.core.view.isVisible
import androidx.recyclerview.widget.RecyclerView
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.ItemRowBinding

/** Uma ação secundária de uma linha: aparece nas ações do TalkBack e no menu do toque longo. */
data class RowAction(val label: String, val run: () -> Unit)

/**
 * Uma linha de lista. O TalkBack lê o título e o detalhe juntos, como um item só; o
 * toque duplo faz [clickLabel], e as outras ações ficam nas ações do TalkBack (e no
 * toque longo, para quem não usa leitor de tela).
 */
data class Row(
    val id: String,
    val title: String,
    val detail: String = "",
    val clickLabel: String? = null,
    val onClick: (() -> Unit)? = null,
    val actions: List<RowAction> = emptyList(),
)

class RowAdapter : RecyclerView.Adapter<RowAdapter.Holder>() {
    var rows: List<Row> = emptyList()
        private set

    class Holder(val binding: ItemRowBinding) : RecyclerView.ViewHolder(binding.root) {
        var actionIds: List<Int> = emptyList()
    }

    fun submit(newRows: List<Row>) {
        rows = newRows
        @Suppress("NotifyDataSetChanged")
        notifyDataSetChanged()
    }

    override fun getItemCount(): Int = rows.size

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder =
        Holder(ItemRowBinding.inflate(LayoutInflater.from(parent.context), parent, false))

    override fun onBindViewHolder(holder: Holder, position: Int) {
        val row = rows[position]
        val view = holder.binding.root
        holder.binding.title.text = row.title
        holder.binding.detail.text = row.detail
        holder.binding.detail.isVisible = row.detail.isNotEmpty()

        view.setOnClickListener(row.onClick?.let { action -> View.OnClickListener { action() } })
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

        val clickLabel = row.clickLabel
        ViewCompat.setAccessibilityDelegate(
            view,
            object : AccessibilityDelegateCompat() {
                override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                    super.onInitializeAccessibilityNodeInfo(host, info)
                    if (clickLabel != null && row.onClick != null) {
                        info.addAction(
                            AccessibilityNodeInfoCompat.AccessibilityActionCompat(
                                AccessibilityNodeInfoCompat.ACTION_CLICK,
                                clickLabel,
                            ),
                        )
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
                }
            },
        )
    }
}
