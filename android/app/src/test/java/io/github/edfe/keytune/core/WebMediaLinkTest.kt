package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WebMediaLinkTest {
    @Test fun usesThePathNotTheQueryToIdentifyDirectStreams() {
        assertEquals(WebMediaLink.Kind.PLAYLIST, WebMediaLink.parse("https://example.org/br.M3U")?.kind)
        assertEquals(WebMediaLink.Kind.HLS, WebMediaLink.parse("https://radio.example/manifest.M3U8?token=a")?.kind)
        assertEquals(WebMediaLink.Kind.AUDIO, WebMediaLink.parse("https://cdn.example/song.Mp3?x=1")?.kind)
        assertEquals(WebMediaLink.Kind.VIDEO, WebMediaLink.parse("https://cdn.example/movie.webm")?.kind)
        assertEquals(WebMediaLink.Kind.PAGE, WebMediaLink.parse("https://www.example/watch?v=file.mp4")?.kind)
    }

    @Test fun onlyAcceptsWebLinksWithoutEmbeddedCredentials() {
        assertNull(WebMediaLink.parse("content://library/media/1"))
        assertNull(WebMediaLink.parse("keytune-web://play?url=https://other.example"))
        assertNull(WebMediaLink.parse("https://user:password@example.com/file.mp4"))
        assertNull(WebMediaLink.parse("https://bad host.example/file.mp4"))
        assertNull(WebMediaLink.parse("https:///file.mp4"))
    }

    @Test fun mediaHeadersAreScopedByProtocolHostAndPort() {
        assertTrue(WebMediaLink.sameOrigin("https://CDN.example/first", "https://cdn.example:443/second"))
        assertFalse(WebMediaLink.sameOrigin("https://cdn.example:8443/first", "https://cdn.example/second"))
        assertFalse(WebMediaLink.sameOrigin("http://cdn.example/first", "https://cdn.example/second"))
        assertFalse(WebMediaLink.sameOrigin("https://cdn.example.net/first", "https://cdn.example/second"))
    }

    @Test fun reservesOnlyYouTubeDomainsForNativeRouting() {
        assertTrue(WebMediaLink.isYouTube(WebMediaLink.parse("https://Music.YouTube.COM./watch?v=abc")!!.host))
        assertTrue(WebMediaLink.isYouTube("youtu.be"))
        assertTrue(WebMediaLink.isYouTube("www.youtube-nocookie.com"))
        assertFalse(WebMediaLink.isYouTube("youtube.com.example"))
        assertFalse(WebMediaLink.isYouTube("notyoutube.com"))
    }

    @Test fun aLinkFromTheHistoryPlaysAgainTheWayOpenLinkPlaysIt() {
        val page = WebMediaLink.reopen("https://soundcloud.com/artist/song")!!
        assertTrue(page.page)
        assertFalse(page.hls)
        assertEquals("https://soundcloud.com/artist/song", page.url)
        val hls = WebMediaLink.reopen("https://radio.example/live.m3u8?token=a")!!
        assertFalse(hls.page)
        assertTrue(hls.hls)
        assertTrue(hls.video)
        assertFalse(WebMediaLink.reopen("https://cdn.example/song.mp3")!!.page)
        assertTrue(WebMediaLink.reopen("https://cdn.example/movie.mp4")!!.video)
        // YouTube plays through KeyTube; a playlist file and a local file aren't reopened here.
        assertNull(WebMediaLink.reopen("https://www.youtube.com/watch?v=abcdefghijk"))
        assertNull(WebMediaLink.reopen("https://example.org/radio.m3u"))
        assertNull(WebMediaLink.reopen("content://media/external/audio/media/1"))
    }
}
