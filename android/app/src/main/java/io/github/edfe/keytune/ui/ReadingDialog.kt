package io.github.edfe.keytune.ui

import android.content.Context
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ClickableSpan
import android.view.View
import android.view.ViewGroup
import androidx.appcompat.widget.AppCompatTextView
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import androidx.recyclerview.widget.SimpleItemAnimator
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AboutDocs
import io.github.edfe.keytune.core.LinkText

/**
 * A caixa de leitura, como o campo de leitura do Windows (`reading_dialog.py`): cada parágrafo
 * é uma linha própria, que o TalkBack lê sozinha ao deslizar, e não um bloco só da esquerda
 * para a direita. Um título ([Line.heading]) é um cabeçalho do TalkBack. Os links do texto
 * ficam sublinhados e aparecem nos links do TalkBack; tocar duas vezes no parágrafo abre o
 * link dele no navegador, ou pergunta qual, quando há mais de um.
 */
object ReadingDialog {
    /** Uma linha da caixa: um parágrafo, ou um título com [heading]. */
    data class Line(
        val text: String,
        val heading: Boolean = false,
        val id: Int = -1,
        val depth: Int = 0,
        val expanded: Boolean? = null,
    )

    /** Um botão a mais na caixa, ao lado do Fechar (o "Ir para o canal" de um vídeo, por exemplo). */
    data class Extra(val label: String, val action: () -> Unit)

    /** [text] com um parágrafo por linha (as linhas vazias ficam de fora). */
    fun show(context: Context, title: String, text: String, extra: Extra? = null) =
        show(context, title, LinkText.paragraphs(text).map { Line(it) }, extra)

    fun show(context: Context, title: String, lines: List<Line>, extra: Extra? = null) {
        showLines(context, title, lines, extra)
    }

    /** O mesmo leitor por tópicos nas notas da atualização e no histórico instalado. */
    fun showChangelog(context: Context, title: String, markdown: String, emptyMessage: String) {
        val topics = AboutDocs.changelogTopics(markdown, keepLinks = true)
        val open = mutableSetOf<Int>()
        fun rows() = AboutDocs.visibleTopics(topics, open).map {
            Line(it.line.text, it.line.heading, it.id, it.depth, it.expanded)
        }
        showLines(context, title, rows().ifEmpty { listOf(Line(emptyMessage)) }, onToggle = { id ->
            if (!open.add(id)) open.remove(id)
            rows()
        })
    }

    private fun showLines(
        context: Context,
        title: String,
        lines: List<Line>,
        extra: Extra? = null,
        onToggle: ((Int) -> List<Line>)? = null,
    ) {
        val builder = MaterialAlertDialogBuilder(context)
        builder.setTitle(title)
            .setView(readingList(builder.context, lines, onToggle, opener = context))
            .setPositiveButton(R.string.close, null)
        if (extra != null) builder.setNeutralButton(extra.label) { _, _ -> extra.action() }
        builder.show()
    }

    /** O mesmo leitor em caixas que têm botões próprios; texto de terceiros não vira link. */
    internal fun setPlainText(builder: MaterialAlertDialogBuilder, text: String): MaterialAlertDialogBuilder =
        builder.setView(readingList(builder.context, LinkText.paragraphs(text).map { Line(it) }, linkify = false))

    private fun readingList(
        context: Context,
        lines: List<Line>,
        onToggle: ((Int) -> List<Line>)? = null,
        linkify: Boolean = true,
        opener: Context = context,
    ): RecyclerView {
        val padding = (context.resources.displayMetrics.density * 24).toInt()
        // Sem texto nenhum, a caixa diz isso, em vez de abrir vazia.
        val shown = lines.ifEmpty { listOf(Line(context.getString(R.string.reading_empty))) }
        // Uma lista que recicla as linhas: uma transcrição do YouTube tem milhares delas.
        return RecyclerView(context).apply {
            layoutManager = LinearLayoutManager(context)
            adapter = LineAdapter(opener, shown, padding / 3, onToggle, linkify)
            (itemAnimator as? SimpleItemAnimator)?.supportsChangeAnimations = false
            setPadding(padding, padding / 3, padding, 0)
            clipToPadding = false
        }
    }

    /**
     * A linha da caixa. O rótulo do toque duplo ([clickLabel]) fica nela, e o TalkBack só o
     * ouve em linhas com ação: um tópico ou parágrafo com link. Uma linha reciclada
     * sem ação não conserva o rótulo da anterior.
     */
    private class LineView(context: Context) : AppCompatTextView(context) {
        var clickLabel: String? = null

        init {
            layoutParams = RecyclerView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            ViewCompat.setAccessibilityDelegate(
                this,
                object : AccessibilityDelegateCompat() {
                    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                        super.onInitializeAccessibilityNodeInfo(host, info)
                        val label = clickLabel ?: return
                        // "Toque duas vezes para abrir o link", e não só "para ativar".
                        info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat(AccessibilityNodeInfoCompat.ACTION_CLICK, label))
                    }
                },
            )
        }
    }

    private class LineAdapter(
        private val opener: Context,
        private var lines: List<Line>,
        private val gap: Int,
        private val onToggle: ((Int) -> List<Line>)?,
        private val linkify: Boolean,
    ) : RecyclerView.Adapter<RecyclerView.ViewHolder>() {
        private fun toggle(id: Int) {
            val old = lines
            val new = onToggle?.invoke(id) ?: return
            lines = new
            // A linha acionada não sai nem muda de id: o foco fica nela.
            DiffUtil.calculateDiff(object : DiffUtil.Callback() {
                override fun getOldListSize() = old.size
                override fun getNewListSize() = new.size
                override fun areItemsTheSame(oldItemPosition: Int, newItemPosition: Int) =
                    old[oldItemPosition].id == new[newItemPosition].id
                override fun areContentsTheSame(oldItemPosition: Int, newItemPosition: Int) =
                    old[oldItemPosition] == new[newItemPosition]
            }, false).dispatchUpdatesTo(this)
        }
        override fun getItemCount() = lines.size

        override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder =
            object : RecyclerView.ViewHolder(LineView(parent.context)) {}

        override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
            bind(holder.itemView as LineView, lines[position])
        }

        private fun bind(view: LineView, line: Line) {
            val segments = if (linkify) LinkText.segments(line.text) else listOf(LinkText.Segment(line.text))
            val links = segments.filter { it.url != null }
            val text = SpannableStringBuilder()
            for (segment in segments) {
                val start = text.length
                text.append(segment.text)
                val url = segment.url ?: continue
                text.setSpan(LinkSpan(opener, url, segment.text), start, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
            view.setTextAppearance(
                if (line.heading) com.google.android.material.R.style.TextAppearance_Material3_TitleMedium else com.google.android.material.R.style.TextAppearance_Material3_BodyLarge,
            )
            view.text = text
            view.setPaddingRelative(line.depth * gap, if (line.heading) gap * 2 else gap / 2, 0, gap / 2)
            ViewCompat.setAccessibilityHeading(view, line.heading)
            val state = line.expanded?.let { opener.getString(if (it) R.string.changelog_expanded else R.string.changelog_collapsed) }
            ViewCompat.setStateDescription(view, state)
            if (line.expanded != null) {
                view.setOnClickListener { toggle(line.id) }
                view.clickLabel = opener.getString(if (line.expanded) R.string.changelog_collapse else R.string.changelog_expand)
                view.isFocusable = true
                val indicator = if (line.expanded) "▾ " else "▸ "
                view.text = SpannableStringBuilder(indicator).append(text)
                view.contentDescription = text.toString()
            } else if (links.isEmpty()) {
                view.contentDescription = null
                view.isFocusable = false
                view.setOnClickListener(null)
                view.isClickable = false
                view.clickLabel = null
            } else {
                view.contentDescription = null
                view.isFocusable = true
                view.setOnClickListener { openLinks(opener, links) }
                view.clickLabel = opener.getString(if (links.size == 1) R.string.reading_open_link else R.string.reading_choose_link)
            }
        }
    }

    /** Um link abre direto; dois ou mais viram uma lista com o nome de cada um. */
    private fun openLinks(opener: Context, links: List<LinkText.Segment>) {
        val single = links.singleOrNull()
        if (single != null) {
            ExternalLinks.open(opener, single.url.orEmpty(), single.text)
            return
        }
        Dialogs.choose(opener, opener.getString(R.string.reading_links_title), links.map { it.text }) { index ->
            val link = links[index]
            ExternalLinks.open(opener, link.url.orEmpty(), link.text)
        }
    }

    /** O link sublinhado, que o TalkBack lista nos links do parágrafo e abre por aqui. */
    private class LinkSpan(private val opener: Context, private val url: String, private val name: String) : ClickableSpan() {
        override fun onClick(widget: View) {
            ExternalLinks.open(opener, url, name)
        }
    }
}
