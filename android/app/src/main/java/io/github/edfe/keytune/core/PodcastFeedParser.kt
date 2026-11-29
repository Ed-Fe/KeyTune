package io.github.edfe.keytune.core

import org.w3c.dom.Element
import org.w3c.dom.Node
import java.io.ByteArrayInputStream
import java.text.ParseException
import java.text.SimpleDateFormat
import java.util.Locale
import java.util.TimeZone
import javax.xml.parsers.DocumentBuilderFactory

/**
 * Lê um feed de podcast (RSS 2.0 com as marcas do iTunes, ou Atom) com o parser XML
 * que vem no Java e no Android. O feed é baixado por quem chama; aqui só os bytes.
 */
object PodcastFeedParser {
    private const val ITUNES_NS = "http://www.itunes.com/dtds/podcast-1.0.dtd"

    fun parse(content: ByteArray, feedUrl: String): PodcastFeed {
        // O parser do Android expande entidades declaradas no próprio arquivo; um feed não
        // precisa delas, e recusá-las evita a expansão sem fim. O DOCTYPE sozinho ainda passa,
        // porque feeds antigos (RSS 0.91) o trazem.
        if (declaresEntity(content)) throw PodcastFeedException("entities are not allowed")
        val document = try {
            newFactory().newDocumentBuilder().parse(ByteArrayInputStream(content))
        } catch (exc: Exception) {
            throw PodcastFeedException(exc.message ?: "invalid feed")
        }
        val root = document.documentElement ?: throw PodcastFeedException("empty feed")
        return when (root.localNameOrTag()) {
            "rss" -> parseRss(root, feedUrl)
            "feed" -> parseAtom(root, feedUrl)
            "RDF" -> parseRss(root, feedUrl)
            else -> throw PodcastFeedException("not a feed")
        }
    }

    /** Procura `<!ENTITY` também em arquivos UTF-16 ou com BOM. */
    internal fun declaresEntity(content: ByteArray): Boolean =
        listOf(Charsets.UTF_8, Charsets.UTF_16LE, Charsets.UTF_16BE).any { charset ->
            String(content, charset).contains("<!ENTITY", ignoreCase = true)
        }

    internal fun newFactory(): DocumentBuilderFactory {
        val factory = DocumentBuilderFactory.newInstance()
        factory.isNamespaceAware = true
        // Um feed não precisa de DTD; recusá-la fecha a porta para entidades externas.
        // O parser do Android não aceita essas opções e já não busca entidades externas.
        for (feature in listOf(
            "http://apache.org/xml/features/disallow-doctype-decl" to true,
            "http://xml.org/sax/features/external-general-entities" to false,
            "http://xml.org/sax/features/external-parameter-entities" to false,
        )) {
            try {
                factory.setFeature(feature.first, feature.second)
            } catch (_: Exception) {
                // Sem suporte a esta opção neste parser.
            }
        }
        try {
            factory.isExpandEntityReferences = false
        } catch (_: Exception) {
        }
        return factory
    }

    private fun parseRss(root: Element, feedUrl: String): PodcastFeed {
        val channel = root.children("channel").firstOrNull() ?: throw PodcastFeedException("no channel")
        val image = channel.children("image", ITUNES_NS).firstOrNull()?.getAttribute("href").orEmpty()
            .ifEmpty { channel.children("image").firstOrNull()?.childText("url").orEmpty() }
        val show = PodcastShow(
            title = channel.childText("title").ifEmpty { feedUrl },
            feedUrl = feedUrl,
            author = channel.childText("author", ITUNES_NS),
            description = PodcastText.htmlToText(
                channel.childText("description").ifEmpty { channel.childText("summary", ITUNES_NS) },
            ),
            imageUrl = image,
        )
        // RSS 1.0 (RDF) põe os itens fora do canal.
        val items = channel.children("item") + root.children("item")
        val episodes = items.mapNotNull { item ->
            val enclosure = item.children("enclosure").map {
                Triple(it.getAttribute("url").trim(), it.getAttribute("type").trim().lowercase(), 0L)
            }.let(::pickEnclosure) ?: return@mapNotNull null
            val description = item.childText("encoded").ifEmpty { item.childText("description") }
                .ifEmpty { item.childText("summary", ITUNES_NS) }
            PodcastEpisode(
                title = item.childText("title").ifEmpty { item.childText("title", ITUNES_NS) }.ifEmpty { enclosure.first },
                mediaUrl = enclosure.first,
                mimeType = enclosure.second,
                guid = item.childText("guid"),
                publishedEpochSeconds = parseDate(item.childText("pubDate").ifEmpty { item.childText("date") }),
                durationMs = PodcastText.parseDuration(item.childText("duration", ITUNES_NS)),
                description = PodcastText.htmlToText(description),
            )
        }
        return PodcastFeed(show, sortedNewestFirst(episodes))
    }

    private fun parseAtom(root: Element, feedUrl: String): PodcastFeed {
        val show = PodcastShow(
            title = root.childText("title").ifEmpty { feedUrl },
            feedUrl = feedUrl,
            author = root.children("author").firstOrNull()?.childText("name").orEmpty(),
            description = PodcastText.htmlToText(root.childText("subtitle")),
            imageUrl = root.childText("logo").ifEmpty { root.childText("icon") },
        )
        val episodes = root.children("entry").mapNotNull { entry ->
            val enclosure = entry.children("link").filter { it.getAttribute("rel") == "enclosure" }.map {
                Triple(it.getAttribute("href").trim(), it.getAttribute("type").trim().lowercase(), 0L)
            }.let(::pickEnclosure) ?: return@mapNotNull null
            PodcastEpisode(
                title = entry.childText("title").ifEmpty { enclosure.first },
                mediaUrl = enclosure.first,
                mimeType = enclosure.second,
                guid = entry.childText("id"),
                publishedEpochSeconds = parseDate(entry.childText("published").ifEmpty { entry.childText("updated") }),
                durationMs = PodcastText.parseDuration(entry.childText("duration", ITUNES_NS)),
                description = PodcastText.htmlToText(entry.childText("content").ifEmpty { entry.childText("summary") }),
            )
        }
        return PodcastFeed(show, sortedNewestFirst(episodes))
    }

    /** O arquivo do episódio: só endereços da web; áudio ou vídeo vem antes de outros tipos. */
    private fun pickEnclosure(candidates: List<Triple<String, String, Long>>): Triple<String, String, Long>? {
        val usable = candidates.filter { MediaTypes.isWebUrl(it.first) }
        return usable.firstOrNull { it.second.startsWith("audio/") || it.second.startsWith("video/") }
            ?: usable.firstOrNull()
    }

    private fun sortedNewestFirst(episodes: List<PodcastEpisode>): List<PodcastEpisode> =
        if (episodes.any { it.publishedEpochSeconds > 0 }) {
            episodes.sortedByDescending { it.publishedEpochSeconds }
        } else {
            episodes
        }

    private val DATE_PATTERNS = listOf(
        "EEE, d MMM yyyy HH:mm:ss Z",
        "EEE, d MMM yyyy HH:mm:ss zzz",
        "EEE, d MMM yyyy HH:mm Z",
        "EEE, d MMM yyyy HH:mm zzz",
        "d MMM yyyy HH:mm:ss Z",
        "d MMM yyyy HH:mm:ss zzz",
        "EEE, d MMM yyyy",
        "yyyy-MM-dd'T'HH:mm:ssXXX",
        "yyyy-MM-dd'T'HH:mm:ss.SSSXXX",
        "yyyy-MM-dd'T'HH:mm:ss'Z'",
        "yyyy-MM-dd",
    )

    /** Data de RSS (RFC 822) ou Atom (ISO 8601) em segundos desde 1970; 0 quando não dá para ler. */
    fun parseDate(value: String?): Long {
        val text = value.orEmpty().trim().replace(Regex("\\s+"), " ")
        if (text.isEmpty()) return 0
        for (pattern in DATE_PATTERNS) {
            val format = SimpleDateFormat(pattern, Locale.US)
            format.isLenient = false
            format.timeZone = TimeZone.getTimeZone("UTC")
            try {
                val date = format.parse(text) ?: continue
                return (date.time / 1000).coerceAtLeast(0)
            } catch (_: ParseException) {
                continue
            } catch (_: IllegalArgumentException) {
                continue
            }
        }
        return 0
    }

    private fun Node.localNameOrTag(): String = (localName ?: nodeName).substringAfter(':')

    private fun Element.children(name: String, namespace: String? = null): List<Element> {
        val result = mutableListOf<Element>()
        val nodes = childNodes
        for (index in 0 until nodes.length) {
            val node = nodes.item(index)
            if (node !is Element || node.localNameOrTag() != name) continue
            val isItunes = node.namespaceURI == ITUNES_NS || node.nodeName.startsWith("itunes:")
            if ((namespace == ITUNES_NS) == isItunes) result += node
        }
        return result
    }

    private fun Element.childText(name: String, namespace: String? = null): String =
        children(name, namespace).firstOrNull()?.textContent?.trim().orEmpty()
}
