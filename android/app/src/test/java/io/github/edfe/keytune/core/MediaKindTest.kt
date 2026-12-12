package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MediaKindTest {
    @Test
    fun infersTheKindOfOldEntriesFromTheAddress() {
        assertEquals(MediaKind.YOUTUBE_MUSIC, MediaKind.infer("https://music.youtube.com/watch?v=abcdefghijk"))
        assertEquals(MediaKind.YOUTUBE_VIDEO, MediaKind.infer("https://www.youtube.com/watch?v=abcdefghijk"))
        assertEquals(MediaKind.YOUTUBE_VIDEO, MediaKind.infer("https://m.youtube.com/watch?v=abcdefghijk"))
        assertEquals(MediaKind.YOUTUBE_VIDEO, MediaKind.infer("https://youtu.be/abcdefghijk"))
        assertEquals(MediaKind.YOUTUBE_VIDEO, MediaKind.infer("HTTPS://YouTube.com/shorts/abcdefghijk"))
        assertEquals(MediaKind.LOCAL, MediaKind.infer("content://com.android.externalstorage.documents/document/primary%3AMusic%2Fa.mp3"))
        assertEquals(MediaKind.LOCAL, MediaKind.infer("file:///sdcard/Music/a.mp3"))
        assertEquals(MediaKind.LOCAL, MediaKind.infer("/sdcard/Music/a.mp3"))
        assertEquals(MediaKind.LOCAL, MediaKind.infer("C:\\Música\\a.mp3"))
        assertEquals(MediaKind.LINK, MediaKind.infer("https://example.com/radio.mp3"))
        assertEquals(MediaKind.LINK, MediaKind.infer("http://notyoutube.com/watch?v=abcdefghijk"))
        assertEquals(MediaKind.LINK, MediaKind.infer("rtsp://example.com/live"))
    }

    @Test
    fun keysRoundTrip() {
        for (kind in MediaKind.entries) assertEquals(kind, MediaKind.fromKey(kind.key))
        assertNull(MediaKind.fromKey("tv"))
        assertNull(MediaKind.fromKey(null))
    }
}
