package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.PodcastEpisode
import io.github.edfe.keytune.core.PodcastShow
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * Os episódios tocados por último, do mais recente para o mais antigo, com o podcast de
 * cada um. É de onde saem "Continuar ouvindo" e "Ouvidos recentemente", como no Windows.
 */
class PodcastHistoryStore(directory: File) {
    data class Entry(val show: PodcastShow, val episode: PodcastEpisode)

    private val file = JsonFile(directory, "podcast_history.json")
    private var entries: MutableList<Entry>? = null

    fun all(): List<Entry> = load().toList()

    /** Põe o episódio no começo da lista; o mesmo episódio não aparece duas vezes. */
    fun remember(show: PodcastShow, episode: PodcastEpisode) {
        val list = load()
        list.removeAll { it.episode.mediaUrl == episode.mediaUrl }
        list.add(0, Entry(show, episode))
        while (list.size > LIMIT) list.removeAt(list.lastIndex)
        save()
    }

    private fun load(): MutableList<Entry> {
        entries?.let { return it }
        val items = file.read().optJSONArray("episodes") ?: JSONArray()
        val loaded = (0 until items.length()).mapNotNull { index -> read(items.optJSONObject(index)) }.toMutableList()
        entries = loaded
        return loaded
    }

    private fun read(item: JSONObject?): Entry? {
        if (item == null) return null
        val mediaUrl = item.optString("media_url").trim()
        val feedUrl = item.optString("feed_url").trim()
        if (mediaUrl.isEmpty() || feedUrl.isEmpty()) return null
        val show = PodcastShow(
            title = item.optString("show_title").ifBlank { feedUrl },
            feedUrl = feedUrl,
            author = item.optString("show_author"),
            imageUrl = item.optString("show_image"),
        )
        val episode = PodcastEpisode(
            title = item.optString("title").ifBlank { mediaUrl },
            mediaUrl = mediaUrl,
            mimeType = item.optString("mime_type"),
            guid = item.optString("guid"),
            publishedEpochSeconds = item.optLong("published"),
            durationMs = item.optLong("duration_ms"),
            description = item.optString("description"),
        )
        return Entry(show, episode)
    }

    private fun save(): Boolean {
        val items = JSONArray()
        for ((show, episode) in load()) {
            items.put(
                JSONObject()
                    .put("feed_url", show.feedUrl)
                    .put("show_title", show.title)
                    .put("show_author", show.author)
                    .put("show_image", show.imageUrl)
                    .put("media_url", episode.mediaUrl)
                    .put("title", episode.title)
                    .put("mime_type", episode.mimeType)
                    .put("guid", episode.guid)
                    .put("published", episode.publishedEpochSeconds)
                    .put("duration_ms", episode.durationMs)
                    // A descrição pode ser longa; para a lista, um começo dela basta.
                    .put("description", shortDescription(episode.description)),
            )
        }
        return file.write(JSONObject().put("episodes", items))
    }

    /**
     * O começo da descrição, cortado no fim de um parágrafo, ou antes de um link que o corte
     * deixaria pela metade: um link cortado abriria outro endereço.
     */
    private fun shortDescription(text: String): String {
        if (text.length <= DESCRIPTION_LIMIT) return text
        val cut = text.take(DESCRIPTION_LIMIT)
        val paragraph = cut.lastIndexOf('\n')
        if (paragraph > 0) return cut.substring(0, paragraph).trimEnd()
        val link = cut.lastIndexOf('[')
        if (link >= 0 && cut.indexOf(')', link) < 0) return cut.substring(0, link).trimEnd()
        val bare = cut.lastIndexOf("http")
        return if (bare >= 0 && cut.indexOfAny(charArrayOf(' ', '\t'), bare) < 0) cut.substring(0, bare).trimEnd() else cut
    }

    private companion object {
        /** O mesmo limite do Windows. */
        const val LIMIT = 50
        const val DESCRIPTION_LIMIT = 4_000
    }
}
