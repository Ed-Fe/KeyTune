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
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.R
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
    data class Line(val text: String, val heading: Boolean = false)

    /** Um botão a mais na caixa, ao lado do Fechar (o "Ir para o canal" de um vídeo, por exemplo). */
    data class Extra(val label: String, val action: () -> Unit)

    /** [text] com um parágrafo por linha (as linhas vazias ficam de fora). */
    fun show(context: Context, title: String, text: String, extra: Extra? = null) =
        show(context, title, LinkText.paragraphs(text).map { Line(it) }, extra)

    fun show(context: Context, title: String, lines: List<Line>, extra: Extra? = null) {
        val builder = MaterialAlertDialogBuilder(context)
        val themed = builder.context
        val padding = (themed.resources.displayMetrics.density * 24).toInt()
        // Sem texto nenhum, a caixa diz isso, em vez de abrir vazia.
        val shown = lines.ifEmpty { listOf(Line(context.getString(R.string.reading_empty))) }
        // Uma lista que recicla as linhas: uma transcrição do YouTube tem milhares delas.
        val list = RecyclerView(themed).apply {
            layoutManager = LinearLayoutManager(themed)
            adapter = LineAdapter(context, shown, padding / 3)
            setPadding(padding, padding / 3, padding, 0)
            clipToPadding = false
        }
        builder.setTitle(title)
            .setView(list)
            .setPositiveButton(R.string.close, null)
        if (extra != null) builder.setNeutralButton(extra.label) { _, _ -> extra.action() }
        builder.show()
    }

    /**
     * A linha da caixa. O rótulo do toque duplo ([clickLabel]) fica nela, e o TalkBack só o
     * ouve quando a linha tem link: uma linha reciclada sem link não fala "abrir o link".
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
        private val lines: List<Line>,
        private val gap: Int,
    ) : RecyclerView.Adapter<RecyclerView.ViewHolder>() {
        override fun getItemCount() = lines.size

        override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder =
            object : RecyclerView.ViewHolder(LineView(parent.context)) {}

        override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
            bind(holder.itemView as LineView, lines[position])
        }

        private fun bind(view: LineView, line: Line) {
            val segments = LinkText.segments(line.text)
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
            view.setPadding(0, if (line.heading) gap * 2 else gap / 2, 0, gap / 2)
            ViewCompat.setAccessibilityHeading(view, line.heading)
            if (links.isEmpty()) {
                view.setOnClickListener(null)
                view.isClickable = false
                view.clickLabel = null
            } else {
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
