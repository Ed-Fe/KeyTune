package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.MediaKind
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class LibraryMarksJsonTest {
    @Test
    fun roundTripKeepsTheKind() {
        val marks = LibraryMarks()
        marks.recordPlay("https://radio.example/stream", "Rádio Um", playedAt = 10, kind = MediaKind.RADIO)
        marks.recordPlay("https://feed.example/ep1.mp3", "Episódio", "Podcast", playedAt = 20, durationMs = 60_000, kind = MediaKind.PODCAST)
        marks.recordPlay("https://music.youtube.com/watch?v=abcdefghijk", "Vídeo", playedAt = 30, kind = MediaKind.YOUTUBE_VIDEO)
        marks.setFavorite("content://media/1", true, "Favorita")

        val text = LibraryMarksJson.encode(marks).toString()
        val loaded = LibraryMarksJson.decode(JSONObject(text))

        assertEquals(marks.allHistory, loaded.allHistory)
        assertEquals(
            listOf(MediaKind.YOUTUBE_VIDEO, MediaKind.PODCAST, MediaKind.RADIO),
            loaded.grouped().map { it.kind },
        )
        assertEquals(MediaKind.RADIO, loaded.record("https://radio.example/stream")?.kind)
        assertNull(loaded.record("content://media/1")?.kind)
        assertEquals(true, loaded.record("content://media/1")?.favorite)
    }

    @Test
    fun oldFileWithoutKindStillLoads() {
        val old = """
            {
              "media": [
                {"location": "https://radio.example/stream", "label": "Rádio", "artist": "", "duration_ms": 0,
                 "favorite": true, "rating": 4, "play_count": 1, "last_played": 10}
              ],
              "history": [
                {"id": 1, "location": "https://radio.example/stream", "label": "Rádio", "artist": "", "played": 10,
                 "position_ms": 0, "duration_ms": 0},
                {"id": 2, "location": "https://music.youtube.com/watch?v=abcdefghijk", "label": "Música", "artist": "Banda",
                 "played": 20, "position_ms": 30000, "duration_ms": 200000},
                {"id": 3, "location": "content://media/external/audio/media/7", "label": "Arquivo", "artist": "",
                 "played": 30, "position_ms": 0, "duration_ms": 0},
                {"id": 4, "location": "https://www.youtube.com/watch?v=abcdefghijl", "label": "Vídeo", "artist": "",
                 "played": 40, "position_ms": 0, "duration_ms": 0, "kind": "something-new"}
              ]
            }
        """.trimIndent()
        val loaded = LibraryMarksJson.decode(JSONObject(old))
        assertEquals(
            listOf(MediaKind.YOUTUBE_VIDEO, MediaKind.LOCAL, MediaKind.YOUTUBE_MUSIC, MediaKind.LINK),
            loaded.recent().map { it.kind },
        )
        val record = loaded.record("https://radio.example/stream")!!
        assertNull(record.kind)
        assertEquals(4, record.rating)
        assertEquals("Banda", loaded.recent()[2].artist)
        assertEquals(30_000L, loaded.recent()[2].positionMs)

        // Gravado de novo, cada reprodução passa a ter o tipo; a mídia sem tipo continua sem.
        val saved = LibraryMarksJson.encode(loaded)
        val history = saved.getJSONArray("history")
        for (index in 0 until history.length()) assertEquals(true, history.getJSONObject(index).has("kind"))
        assertFalse(saved.getJSONArray("media").getJSONObject(0).has("kind"))
    }

    @Test
    fun emptyFileLoadsEmpty() {
        val loaded = LibraryMarksJson.decode(JSONObject())
        assertEquals(emptyList<LibraryMarks.HistoryEntry>(), loaded.allHistory)
        assertEquals(emptyList<LibraryMarks.MediaRecord>(), loaded.allRecords)
    }
}
