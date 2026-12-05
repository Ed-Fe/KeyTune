package io.github.edfe.keytune.download

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import org.json.JSONArray
import org.json.JSONObject

/** Índice apenas das saídas que o KeyTune criou em pastas escolhidas; não percorre pastas do usuário. */
internal class CustomDownloadHistory(context: Context) {
    private val resolver: ContentResolver = context.contentResolver
    private val prefs = context.getSharedPreferences("custom_downloads", Context.MODE_PRIVATE)

    fun record(uri: Uri, folder: String) {
        val items = read()
        val output = JSONArray()
        output.put(JSONObject().put("uri", uri.toString()).put("folder", folder).put("time", System.currentTimeMillis() / 1000))
        for (index in 0 until minOf(items.length(), 3999)) {
            val item = items.optJSONObject(index) ?: continue
            if (item.optString("uri") != uri.toString()) output.put(item)
        }
        prefs.edit().putString("items", output.toString()).apply()
    }

    fun entries(): List<SavedDownloads.Entry> {
        val items = read()
        return (0 until items.length()).mapNotNull { index ->
            val item = items.optJSONObject(index) ?: return@mapNotNull null
            val uri = Uri.parse(item.optString("uri"))
            if (uri.scheme != ContentResolver.SCHEME_CONTENT) return@mapNotNull null
            val name = runCatching {
                resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                    if (it.moveToFirst()) it.getString(0) else null
                }
            }.getOrNull() ?: return@mapNotNull null
            SavedDownloads.Entry(uri, name, item.optString("folder"), item.optLong("time"))
        }
    }

    private fun read(): JSONArray = runCatching { JSONArray(prefs.getString("items", "[]")) }.getOrDefault(JSONArray())
}
