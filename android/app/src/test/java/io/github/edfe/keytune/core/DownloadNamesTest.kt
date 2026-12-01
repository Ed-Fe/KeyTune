package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DownloadNamesTest {
    @Test
    fun namesJoinArtistAndTitleWithoutForbiddenCharacters() {
        assertEquals("AC DC - Back In Black.m4a", DownloadNames.fileName("AC/DC", "Back In Black", "m4a"))
        assertEquals("Título.mp3", DownloadNames.fileName("", "Título", "mp3"))
        assertEquals("KeyTune.mp3", DownloadNames.fileName("  ", "...", "mp3"))
        assertEquals("a b.mp3", DownloadNames.fileName("", "a: \"b\"", "mp3"))
    }

    @Test
    fun listFolderNamesAreCleaned() {
        assertEquals("Rock AC DC", DownloadNames.folderName("Rock: AC/DC"))
        assertEquals("Podcast", DownloadNames.folderName("..Podcast."))
        assertNull(DownloadNames.folderName(" / "))
    }

    @Test
    fun titleThatAlreadyNamesTheArtistIsNotRepeated() {
        assertEquals("Queen - Bohemian Rhapsody.webm", DownloadNames.fileName("Queen", "Queen - Bohemian Rhapsody", "webm"))
    }

    @Test
    fun extensionComesFromTypeThenAddress() {
        assertEquals("webm", DownloadNames.extensionFor("audio/webm; codecs=\"opus\"", "https://x/videoplayback"))
        assertEquals("m4a", DownloadNames.extensionFor("audio/mp4", "https://x/a.mp3"))
        assertEquals("mp3", DownloadNames.extensionFor(null, "https://cdn.example/show/ep1.MP3?x=1"))
        assertEquals("m4a", DownloadNames.extensionFor("application/octet-stream", "https://cdn.example/ep.m4a"))
        assertEquals("mp3", DownloadNames.extensionFor(null, "https://cdn.example/ep"))
        assertEquals("audio/mp4", DownloadNames.mimeFor("m4a"))
    }

    @Test
    fun youTubeMimeIsReadFromTheLink() {
        assertEquals("audio/webm", DownloadNames.youTubeMime("https://r1.googlevideo.com/videoplayback?itag=251&mime=audio%2Fwebm&x=1"))
        assertNull(DownloadNames.youTubeMime("https://r1.googlevideo.com/videoplayback?itag=251"))
    }

    @Test
    fun contentRangeTotal() {
        assertEquals(1234L, DownloadNames.totalFromContentRange("bytes 0-99/1234"))
        assertNull(DownloadNames.totalFromContentRange("bytes 0-99/*"))
        assertNull(DownloadNames.totalFromContentRange(null))
    }
}
