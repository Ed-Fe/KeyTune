package io.github.edfe.keytune.download

import io.github.edfe.keytune.core.DownloadFilename
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class FailedDownloadsTest {
    @Test fun keepsEverythingANewAttemptNeeds() {
        val entries = listOf(
            FailedDownloads.Entry(
                MediaDownloads.Request(
                    "Título", "Artista", videoId = "abc", folder = "Lista",
                    options = DownloadOptions(audioQuality = DownloadAudioQuality.MP3_320, sampleRate = 48_000, folderUri = "content://x", numberPlaylist = false, filenameTemplate = "{title}"),
                    playlistPosition = DownloadFilename.PlaylistPosition("Lista", 6, 19),
                ),
                "motivo",
            ),
            FailedDownloads.Entry(
                MediaDownloads.Request("Episódio", "", url = "https://example.com/a.mp3", mime = "audio/mpeg", resolvePage = true, videoAllowed = false),
                "",
            ),
        )
        assertEquals(entries, FailedDownloads.decode(JSONObject(FailedDownloads.encode(entries).toString())))
    }

    @Test fun dropsOnlyTheEntriesItCannotRead() {
        val good = FailedDownloads.encode(listOf(FailedDownloads.Entry(MediaDownloads.Request("t", "a", videoId = "x"), "r")))
            .getJSONArray("items").getJSONObject(0)
        val unknown = JSONObject(good.toString()).put("quality", "FUTURE")
        val nothingToFetch = JSONObject(good.toString()).apply { remove("video_id") }
        val items = JSONArray().put(unknown).put("text").put(nothingToFetch).put(good)
        assertEquals(listOf("x"), FailedDownloads.decode(JSONObject().put("items", items)).map { it.request.videoId })
        assertEquals(emptyList<FailedDownloads.Entry>(), FailedDownloads.decode(JSONObject()))
    }
}
