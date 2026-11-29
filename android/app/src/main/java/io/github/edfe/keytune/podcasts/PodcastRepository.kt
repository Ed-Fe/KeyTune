package io.github.edfe.keytune.podcasts

import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.PodcastFeed
import io.github.edfe.keytune.core.PodcastFeedException
import io.github.edfe.keytune.core.PodcastFeedParser
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.net.Http
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.util.Locale

/**
 * Busca de podcasts no diretório da Apple (iTunes Search API, pública e sem chave) e
 * leitura dos feeds. Tudo aqui roda fora da thread principal.
 */
class PodcastRepository {
    private val feeds = mutableMapOf<String, PodcastFeed>()

    @Throws(IOException::class)
    fun search(term: String, country: String = Locale.getDefault().country): List<PodcastShow> {
        val code = country.uppercase().takeIf { it.length == 2 && it.all(Char::isLetter) } ?: "US"
        val url = "https://itunes.apple.com/search?media=podcast&entity=podcast&limit=100" +
            "&country=$code&term=${Http.encode(term.trim())}"
        val payload = try {
            JSONObject(String(Http.get(url, "application/json"), Charsets.UTF_8))
        } catch (exc: JSONException) {
            throw IOException(exc)
        }
        val results = payload.optJSONArray("results") ?: return emptyList()
        return (0 until results.length()).mapNotNull { index ->
            val item = results.optJSONObject(index) ?: return@mapNotNull null
            val feedUrl = item.optString("feedUrl").trim()
            if (!MediaTypes.isWebUrl(feedUrl)) return@mapNotNull null
            PodcastShow(
                title = item.optString("collectionName").trim().ifEmpty { item.optString("trackName").trim() }.ifEmpty { feedUrl },
                feedUrl = feedUrl,
                author = item.optString("artistName").trim(),
                imageUrl = item.optString("artworkUrl600").trim(),
            )
        }.distinctBy { it.feedUrl }
    }

    /** O feed, baixado de novo quando [refresh] é verdadeiro ou quando ainda não foi lido. */
    @Throws(IOException::class, PodcastFeedException::class)
    fun feed(feedUrl: String, refresh: Boolean = false): PodcastFeed {
        if (!refresh) synchronized(feeds) { feeds[feedUrl] }?.let { return it }
        val bytes = Http.get(feedUrl, ACCEPT, maxBytes = MAX_FEED_BYTES, timeoutMs = 20_000)
        val feed = PodcastFeedParser.parse(bytes, feedUrl)
        synchronized(feeds) { feeds[feedUrl] = feed }
        return feed
    }

    private companion object {
        const val ACCEPT = "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, */*;q=0.5"
        // Feeds com milhares de episódios passam de 10 MB; mais do que isso não é um feed.
        const val MAX_FEED_BYTES = 40 * 1024 * 1024
    }
}
