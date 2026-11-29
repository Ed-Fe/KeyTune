package io.github.edfe.keytune.core

import org.w3c.dom.Element
import java.io.ByteArrayInputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/**
 * Importar e exportar assinaturas em OPML, o formato que todo aplicativo de podcast
 * entende, como no KeyTune para Windows (src/player/podcasts/opml.py).
 */
object Opml {
    class OpmlException(message: String) : Exception(message)

    /**
     * Os podcasts de um OPML, na ordem do arquivo e sem repetir feed. Cada `outline` com
     * `xmlUrl` é um podcast, em qualquer nível (há aplicativos que agrupam em pastas).
     */
    @Throws(OpmlException::class)
    fun parse(content: ByteArray): List<PodcastShow> {
        // Um OPML não tem DOCTYPE nem entidades; recusá-los evita a expansão sem fim.
        if (declaresDoctype(content)) throw OpmlException("entities are not allowed")
        val document = try {
            PodcastFeedParser.newFactory().newDocumentBuilder().parse(ByteArrayInputStream(content))
        } catch (exc: Exception) {
            throw OpmlException(exc.message ?: "invalid OPML")
        }
        val root = document.documentElement ?: throw OpmlException("empty document")
        val rootName = (root.localName ?: root.tagName).lowercase(Locale.ROOT)
        if (rootName != "opml") throw OpmlException("not an OPML document")
        val shows = mutableListOf<PodcastShow>()
        val seen = HashSet<String>()
        val outlines = root.getElementsByTagName("outline")
        for (index in 0 until outlines.length) {
            val outline = outlines.item(index) as? Element ?: continue
            val feedUrl = listOf("xmlUrl", "xmlurl", "url").map { outline.getAttribute(it).trim() }.firstOrNull { it.isNotEmpty() }.orEmpty()
            if (!MediaTypes.isWebUrl(feedUrl)) continue
            if (!seen.add(feedUrl.lowercase(Locale.ROOT).trimEnd('/'))) continue
            val title = outline.getAttribute("title").trim().ifEmpty { outline.getAttribute("text").trim() }
            shows += PodcastShow(
                title = title.ifEmpty { feedUrl },
                feedUrl = feedUrl,
                description = outline.getAttribute("description").trim(),
            )
        }
        return shows
    }

    /** O OPML 2.0 das assinaturas, como texto UTF-8 pronto para gravar. */
    fun build(shows: List<PodcastShow>, now: Date = Date()): String {
        val date = SimpleDateFormat("EEE, dd MMM yyyy HH:mm:ss 'GMT'", Locale.US).apply { timeZone = TimeZone.getTimeZone("GMT") }
        return buildString {
            append("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n")
            append("<opml version=\"2.0\">\n")
            append("  <head>\n")
            append("    <title>KeyTune podcasts</title>\n")
            append("    <dateCreated>").append(date.format(now)).append("</dateCreated>\n")
            append("  </head>\n")
            append("  <body>\n")
            for (show in shows) {
                val title = escape(show.title)
                append("    <outline type=\"rss\" text=\"").append(title).append("\" title=\"").append(title)
                append("\" xmlUrl=\"").append(escape(show.feedUrl)).append("\" />\n")
            }
            append("  </body>\n")
            append("</opml>\n")
        }
    }

    private fun escape(text: String): String = buildString {
        for (char in text) {
            when (char) {
                '&' -> append("&amp;")
                '<' -> append("&lt;")
                '>' -> append("&gt;")
                '"' -> append("&quot;")
                '\n' -> append("&#10;")
                '\r', '\t' -> append(' ')
                else -> if (char >= ' ') append(char)
            }
        }
    }

    /** Procura `<!DOCTYPE` e `<!ENTITY` também em arquivos UTF-16 ou com BOM. */
    private fun declaresDoctype(content: ByteArray): Boolean =
        listOf(Charsets.UTF_8, Charsets.UTF_16, Charsets.UTF_16LE, Charsets.UTF_16BE).any { charset ->
            val text = String(content, charset).uppercase(Locale.ROOT)
            "<!DOCTYPE" in text || "<!ENTITY" in text
        }
}
