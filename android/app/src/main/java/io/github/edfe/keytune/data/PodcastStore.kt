package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.NaturalOrder
import io.github.edfe.keytune.core.PodcastShow
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Os podcasts assinados e os episódios já ouvidos até o fim. */
class PodcastStore(directory: File) {
    private val file = JsonFile(directory, "podcasts.json")
    private var shows: MutableList<PodcastShow>? = null
    private var finished: MutableSet<String>? = null

    fun subscriptions(): List<PodcastShow> =
        load().sortedWith { first, second -> NaturalOrder.compare(first.title, second.title) }

    fun isSubscribed(feedUrl: String): Boolean = load().any { it.feedUrl == feedUrl }

    fun subscribe(show: PodcastShow): Boolean {
        val list = load()
        list.removeAll { it.feedUrl == show.feedUrl }
        list += show
        return save()
    }

    fun unsubscribe(feedUrl: String): Boolean {
        if (!load().removeAll { it.feedUrl == feedUrl }) return false
        return save()
    }

    fun isFinished(mediaUrl: String): Boolean = finishedSet().contains(mediaUrl)

    fun setFinished(mediaUrl: String, value: Boolean) {
        val set = finishedSet()
        val changed = if (value) set.add(mediaUrl) else set.remove(mediaUrl)
        if (changed) save()
    }

    private fun load(): MutableList<PodcastShow> {
        shows?.let { return it }
        val payload = file.read()
        val items = payload.optJSONArray("subscriptions") ?: JSONArray()
        val loaded = mutableListOf<PodcastShow>()
        for (index in 0 until items.length()) {
            val item = items.optJSONObject(index) ?: continue
            val feedUrl = item.optString("feed_url").trim()
            if (feedUrl.isEmpty()) continue
            loaded += PodcastShow(
                title = item.optString("title").ifBlank { feedUrl },
                feedUrl = feedUrl,
                author = item.optString("author"),
                description = item.optString("description"),
                imageUrl = item.optString("image_url"),
            )
        }
        val done = payload.optJSONArray("finished") ?: JSONArray()
        finished = (0 until done.length()).map { done.optString(it) }.filter { it.isNotEmpty() }.toMutableSet()
        shows = loaded
        return loaded
    }

    private fun finishedSet(): MutableSet<String> {
        load()
        return finished!!
    }

    private fun save(): Boolean {
        val items = JSONArray()
        for (show in load()) {
            items.put(
                JSONObject()
                    .put("title", show.title)
                    .put("feed_url", show.feedUrl)
                    .put("author", show.author)
                    .put("description", show.description)
                    .put("image_url", show.imageUrl),
            )
        }
        // Só os últimos episódios terminados importam; a lista não cresce sem fim.
        val done = JSONArray()
        finishedSet().toList().takeLast(MAX_FINISHED).forEach { done.put(it) }
        return file.write(JSONObject().put("subscriptions", items).put("finished", done))
    }

    private companion object {
        const val MAX_FINISHED = 2_000
    }
}
