package io.github.edfe.keytune.podcasts

import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.PodcastFeed
import io.github.edfe.keytune.core.PodcastFeedException
import io.github.edfe.keytune.core.PodcastFeedParser
import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import io.github.edfe.keytune.core.PodcastText
import io.github.edfe.keytune.net.Http
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.util.Locale
import java.util.concurrent.Executors

/**
 * Busca de podcasts no diretório da Apple (iTunes Search API, pública e sem chave) e
 * leitura dos feeds. Tudo aqui roda fora da thread principal.
 */
class PodcastRepository {
    private val feeds = mutableMapOf<String, PodcastFeed>()

    @Throws(IOException::class)
    fun search(term: String, country: String = Locale.getDefault().country): List<PodcastShow> {
        val url = "https://itunes.apple.com/search?media=podcast&entity=podcast&limit=100" +
            "&country=${countryCode(country)}&term=${Http.encode(term.trim())}"
        val results = results(url)
        return (0 until results.length()).mapNotNull { index -> results.optJSONObject(index)?.let(::showOf) }.distinctBy { it.feedUrl }
    }

    /**
     * Busca episódios pelo nome no diretório da Apple, como o "Buscar por: Episódios" do
     * Windows. Cada um vem com o podcast dele (nome e feed).
     */
    @Throws(IOException::class)
    fun searchEpisodes(term: String, country: String = Locale.getDefault().country): List<Pair<PodcastShow, PodcastEpisode>> {
        val url = "https://itunes.apple.com/search?media=podcast&entity=podcastEpisode&limit=100" +
            "&country=${countryCode(country)}&term=${Http.encode(term.trim())}"
        val results = results(url)
        return (0 until results.length()).mapNotNull { index ->
            val item = results.optJSONObject(index) ?: return@mapNotNull null
            val mediaUrl = item.optString("episodeUrl").trim()
            val feedUrl = item.optString("feedUrl").trim()
            if (!MediaTypes.isWebUrl(mediaUrl) || !MediaTypes.isWebUrl(feedUrl)) return@mapNotNull null
            val kind = item.optString("episodeContentType").trim().lowercase(Locale.ROOT)
            val extension = item.optString("episodeFileExtension").trim().lowercase(Locale.ROOT)
            val show = PodcastShow(
                title = item.optString("collectionName").trim().ifEmpty { feedUrl },
                feedUrl = feedUrl,
                author = item.optString("artistName").trim(),
                imageUrl = item.optString("artworkUrl600").trim(),
            )
            val episode = PodcastEpisode(
                title = item.optString("trackName").trim().ifEmpty { mediaUrl },
                mediaUrl = mediaUrl,
                mimeType = if (kind in setOf("audio", "video") && extension.isNotEmpty()) "$kind/$extension" else "",
                guid = item.optString("episodeGuid").trim(),
                publishedEpochSeconds = parseIsoDate(item.optString("releaseDate")),
                durationMs = item.optLong("trackTimeMillis").coerceAtLeast(0),
                description = PodcastText.htmlToText(item.optString("description").ifBlank { item.optString("shortDescription") }),
            )
            show to episode
        }.distinctBy { it.second.mediaUrl }
    }

    /**
     * Os mais populares do país, pelo ranking público da Apple, que só traz os
     * identificadores; os feeds vêm de uma consulta depois, em blocos, como no Windows.
     */
    @Throws(IOException::class)
    fun topShows(country: String = Locale.getDefault().country): List<PodcastShow> {
        val code = countryCode(country)
        val chart = try {
            JSONObject(String(Http.get("https://rss.marketingtools.apple.com/api/v2/${code.lowercase(Locale.ROOT)}/podcasts/top/100/podcasts.json", "application/json"), Charsets.UTF_8))
        } catch (exc: JSONException) {
            throw IOException(exc)
        }
        val entries = chart.optJSONObject("feed")?.optJSONArray("results") ?: return emptyList()
        val ids = (0 until entries.length()).mapNotNull { index ->
            entries.optJSONObject(index)?.optString("id")?.trim()?.takeIf { it.isNotEmpty() && it.all(Char::isDigit) }
        }.distinct()
        val found = HashMap<String, PodcastShow>()
        for (chunk in ids.chunked(LOOKUP_CHUNK)) {
            val results = results("https://itunes.apple.com/lookup?country=$code&id=${chunk.joinToString(",")}")
            for (index in 0 until results.length()) {
                val item = results.optJSONObject(index) ?: continue
                val id = item.optString("collectionId").trim()
                showOf(item)?.let { found[id] = it }
            }
        }
        return ids.mapNotNull { found[it] }.distinctBy { it.feedUrl }
    }

    /**
     * Os episódios mais novos de todas as assinaturas, juntos, como no Windows: quatro feeds
     * de cada vez e no máximo [NEW_EPISODES_LIMIT]. Devolve também quantos feeds falharam.
     */
    fun newEpisodes(shows: List<PodcastShow>): Pair<List<Pair<PodcastShow, PodcastEpisode>>, Int> {
        if (shows.isEmpty()) return emptyList<Pair<PodcastShow, PodcastEpisode>>() to 0
        val pool = Executors.newFixedThreadPool(PARALLEL_FEEDS)
        try {
            val tasks = shows.map { show -> pool.submit<PodcastFeed?> { runCatching { feed(show.feedUrl, refresh = true) }.getOrNull() } }
            var failed = 0
            val episodes = mutableListOf<Pair<PodcastShow, PodcastEpisode>>()
            shows.zip(tasks).forEach { (show, task) ->
                val feed = try {
                    task.get()
                } catch (exc: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw IOException(exc)
                } catch (exc: java.util.concurrent.ExecutionException) {
                    null
                }
                if (feed == null) {
                    failed++
                } else {
                    // O nome e a imagem gravados na assinatura valem, como na lista.
                    episodes += feed.episodes.map { show to it }
                }
            }
            val sorted = episodes.sortedByDescending { it.second.publishedEpochSeconds }.distinctBy { it.second.mediaUrl }
            return sorted.take(NEW_EPISODES_LIMIT) to failed
        } finally {
            pool.shutdownNow()
        }
    }

    private fun countryCode(country: String): String =
        country.uppercase(Locale.ROOT).takeIf { it.length == 2 && it.all(Char::isLetter) } ?: "US"

    private fun results(url: String): JSONArray = try {
        JSONObject(String(Http.get(url, "application/json"), Charsets.UTF_8)).optJSONArray("results") ?: JSONArray()
    } catch (exc: JSONException) {
        throw IOException(exc)
    }

    private fun showOf(item: JSONObject): PodcastShow? {
        val feedUrl = item.optString("feedUrl").trim()
        if (!MediaTypes.isWebUrl(feedUrl)) return null
        return PodcastShow(
            title = item.optString("collectionName").trim().ifEmpty { item.optString("trackName").trim() }.ifEmpty { feedUrl },
            feedUrl = feedUrl,
            author = item.optString("artistName").trim(),
            imageUrl = item.optString("artworkUrl600").trim().ifEmpty { item.optString("artworkUrl100").trim() },
        )
    }

    private fun parseIsoDate(value: String): Long {
        val text = value.trim()
        if (text.isEmpty()) return 0
        for (pattern in listOf("yyyy-MM-dd'T'HH:mm:ssX", "yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd")) {
            try {
                val format = java.text.SimpleDateFormat(pattern, Locale.US).apply { timeZone = java.util.TimeZone.getTimeZone("UTC") }
                return (format.parse(text)?.time ?: continue) / 1000
            } catch (exc: java.text.ParseException) {
                continue
            }
        }
        return 0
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
        /** Os mesmos números do Windows. */
        const val NEW_EPISODES_LIMIT = 100
        const val PARALLEL_FEEDS = 4
        const val LOOKUP_CHUNK = 50
    }
}
