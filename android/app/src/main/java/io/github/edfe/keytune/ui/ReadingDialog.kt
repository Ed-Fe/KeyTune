package io.github.edfe.keytune.ui

import android.content.Context
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ClickableSpan
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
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

    /** [text] com um parágrafo por linha (as linhas vazias ficam de fora). */
    fun show(context: Context, title: String, text: String) =
        show(context, title, LinkText.paragraphs(text).map { Line(it) })

    fun show(context: Context, title: String, lines: List<Line>) {
        val builder = MaterialAlertDialogBuilder(context)
        val themed = builder.context
        val padding = (themed.resources.displayMetrics.density * 24).toInt()
        // Uma lista que recicla as linhas: uma transcrição do YouTube tem milhares delas.
        val list = RecyclerView(themed).apply {
            layoutManager = LinearLayoutManager(themed)
            adapter = LineAdapter(context, lines, padding / 3)
            setPadding(padding, padding / 3, padding, 0)
            clipToPadding = false
        }
        builder.setTitle(title)
            .setView(list)
            .setPositiveButton(R.string.close, null)
            .show()
    }

    private class LineAdapter(
        private val opener: Context,
        private val lines: List<Line>,
        private val gap: Int,
    ) : RecyclerView.Adapter<RecyclerView.ViewHolder>() {
        override fun getItemCount() = lines.size

        override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RecyclerView.ViewHolder =
            object : RecyclerView.ViewHolder(
                TextView(parent.context).apply {
                    layoutParams = RecyclerView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
                },
            ) {}

        override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
            bind(holder.itemView as TextView, lines[position])
        }

        private fun bind(view: TextView, line: Line) {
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
                ViewCompat.setAccessibilityDelegate(view, null)
                return
            }
            view.setOnClickListener { openLinks(opener, links) }
            // "Toque duas vezes para abrir o link", e não só "para ativar".
            val label = opener.getString(if (links.size == 1) R.string.reading_open_link else R.string.reading_choose_link)
            ViewCompat.setAccessibilityDelegate(
                view,
                object : AccessibilityDelegateCompat() {
                    override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                        super.onInitializeAccessibilityNodeInfo(host, info)
                        info.addAction(AccessibilityNodeInfoCompat.AccessibilityActionCompat(AccessibilityNodeInfoCompat.ACTION_CLICK, label))
                    }
                },
            )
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
