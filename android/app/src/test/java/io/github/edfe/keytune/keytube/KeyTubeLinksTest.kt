package io.github.edfe.keytune.keytube

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyTubeLinksTest {
    @Test
    fun readsTheVideoIdFromEveryKindOfLink() {
        val id = "dQw4w9WgXcQ"
        listOf(
            "https://www.youtube.com/watch?v=$id",
            "https://music.youtube.com/watch?v=$id&list=RDAMVM$id",
            "https://m.youtube.com/watch?feature=share&v=$id",
            "http://youtube.com/watch?v=$id#t=30",
            "https://youtu.be/$id?si=abc",
            "https://www.youtube.com/shorts/$id",
            "https://www.youtube.com/live/$id",
            "https://www.youtube.com/embed/$id",
            "  https://WWW.YOUTUBE.COM/watch?v=$id  ",
        ).forEach { assertEquals(it, id, YouTubeLinks.videoId(it)) }
    }

    @Test
    fun ignoresOtherLinks() {
        listOf(
            null,
            "",
            "content://media/external/audio/1",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch?v=short",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://radio.example/stream.mp3",
        ).forEach { assertNull(it, YouTubeLinks.videoId(it)) }
    }

    @Test
    fun storesVideosAsYouTubeMusicLinks() {
        assertEquals("https://music.youtube.com/watch?v=dQw4w9WgXcQ", YouTubeLinks.watchUrl("dQw4w9WgXcQ"))
        assertTrue(YouTubeLinks.isVideo(YouTubeLinks.watchUrl("dQw4w9WgXcQ")))
    }

    @Test
    fun picksTheUserAgentOfTheClientThatAskedForTheLink() {
        val android = "https://rr1.googlevideo.com/videoplayback?expire=1764500000&c=ANDROID_VR&itag=251"
        assertEquals("ANDROID_VR", StreamHeaders.client(android))
        assertTrue(StreamHeaders.forUrl(android).getValue("User-Agent").contains("youtube.vr"))
        val ios = "https://rr1.googlevideo.com/videoplayback?c=IOS&expire=1"
        assertTrue(StreamHeaders.forUrl(ios).getValue("User-Agent").contains("ios.youtube"))
        val web = StreamHeaders.forUrl("https://rr1.googlevideo.com/videoplayback?c=WEB_REMIX")
        assertEquals("https://www.youtube.com", web["Origin"])
    }

    @Test
    fun readsWhenTheLinkExpires() {
        assertEquals(1_764_500_000_000L, StreamHeaders.expiresAtMs("https://x/videoplayback?expire=1764500000&c=IOS", 0))
        assertEquals(1000L + 5 * 60 * 60 * 1000, StreamHeaders.expiresAtMs("https://x/videoplayback?c=IOS", 1000))
    }

    @Test
    fun signsRequestsLikeTheYouTubeMusicSite() {
        val cookie = "VISITOR=1; SAPISID=abcDEF/ghi; __Secure-3PAPISID=other; SID=x"
        assertEquals("abcDEF/ghi", YouTubeMusicAccount.sapisid(cookie))
        assertEquals("other", YouTubeMusicAccount.sapisid("__Secure-3PAPISID=other; SID=x"))
        assertNull(YouTubeMusicAccount.sapisid("SID=x; HSID=y"))
        assertEquals(
            "SAPISIDHASH 1700000000_f05a3b9d7e73d0897df18cf793218762a40e8803",
            YouTubeMusicAccount.authorization("abcDEF/ghi", 1_700_000_000L),
        )
    }

    @Test
    fun readsDurations() {
        assertEquals(225L, InnerTubeParser.parseDuration("3:45"))
        assertEquals(3723L, InnerTubeParser.parseDuration("1:02:03"))
        assertEquals(-1L, InnerTubeParser.parseDuration("Álbum"))
        assertEquals(-1L, InnerTubeParser.parseDuration("3:"))
    }

    @Test
    fun readsLiveLinksFromThePath() {
        val segment = "https://rr3.googlevideo.com/videoplayback/id/abc/itag/140/source/yt_live_broadcast/expire/1764500000/c/IOS/sq/12"
        assertEquals("IOS", StreamHeaders.client(segment))
        assertEquals(1_764_500_000_000L, StreamHeaders.expiresAtMs(segment, 0))
        assertTrue(StreamHeaders.isVideoServer("rr3.googlevideo.com"))
        assertTrue(StreamHeaders.isVideoServer("manifest.googlevideo.com"))
        assertFalse(StreamHeaders.isVideoServer("googlevideo.com.example.org"))
        assertFalse(StreamHeaders.isVideoServer(null))
    }

    @Test
    fun sendsTheSessionOnlyToYouTube() {
        assertTrue(KeyTubeDownloader.isYouTube("www.youtube.com"))
        assertTrue(KeyTubeDownloader.isYouTube("youtube.com"))
        assertFalse(KeyTubeDownloader.isYouTube("rr1.googlevideo.com"))
        assertFalse(KeyTubeDownloader.isYouTube("youtube.com.example.org"))
        assertFalse(KeyTubeDownloader.isYouTube("notyoutube.com"))
        assertEquals(
            "SAPISIDHASH 1700000000_f09245f47c3c8f151971b883e625628368e1e5f9",
            YouTubeMusicAccount.authorization("abcDEF/ghi", 1_700_000_000L, "https://www.youtube.com"),
        )
    }

    @Test
    fun joinsTheSessionCookiesOfMusicAndWww() {
        val merged = YouTubeMusicAccount.mergeCookies(
            listOf("SID=a; SAPISID=b; YSC=music", null, "SID=other; LOGIN_INFO=c; YSC=www; ; empty="),
        )
        assertEquals("SID=a; SAPISID=b; YSC=music; LOGIN_INFO=c; empty=", merged)
        assertEquals("b", YouTubeMusicAccount.sapisid(merged))
        assertEquals("", YouTubeMusicAccount.mergeCookies(listOf(null, "")))
    }

    @Test
    fun aCompleteSessionSignsRequestsAndHasLoginInfo() {
        assertTrue(YouTubeMusicAccount.isCompleteSession("SAPISID=a; LOGIN_INFO=b"))
        assertTrue(YouTubeMusicAccount.isCompleteSession("LOGIN_INFO=b; __Secure-3PAPISID=a"))
        assertFalse(YouTubeMusicAccount.isCompleteSession("SAPISID=a; SID=c"))
        assertFalse(YouTubeMusicAccount.isCompleteSession("SAPISID=a; LOGIN_INFO="))
        assertFalse(YouTubeMusicAccount.isCompleteSession("LOGIN_INFO=b"))
        assertFalse(YouTubeMusicAccount.isCompleteSession(""))
    }

    @Test
    fun knowsWhenTheSignInReachedYouTube() {
        listOf(
            "https://music.youtube.com/",
            "https://www.youtube.com/?app=desktop",
            "https://m.youtube.com/",
            "https://youtube.com/feed",
        ).forEach { assertTrue(it, YouTubeMusicAccount.isYouTubePage(it)) }
        listOf(
            null,
            "https://accounts.google.com/ServiceLogin",
            "https://accounts.youtube.com/accounts/SetSID?x=1",
            "https://www.youtube.com/signin?action_handle_signin=true",
            "http://music.youtube.com/",
            "https://youtube.com.example.org/",
        ).forEach { assertFalse(it.toString(), YouTubeMusicAccount.isYouTubePage(it)) }
    }

    @Test
    fun opensPastedLinksLikeWindows() {
        val id = "dQw4w9WgXcQ"
        assertTrue(YouTubeLinks.looksLikeLink("https://music.youtube.com/watch?v=$id"))
        assertTrue(YouTubeLinks.looksLikeLink("youtu.be/$id"))
        assertTrue(YouTubeLinks.looksLikeLink("www.youtube.com/@canal"))
        assertFalse(YouTubeLinks.looksLikeLink("beethoven für elise"))
        assertFalse(YouTubeLinks.looksLikeLink(null))

        // A playlist vem antes do vídeo; um mix leva o vídeo junto.
        assertEquals(
            YouTubeLinks.Target.Playlist("https://www.youtube.com/watch?v=$id&list=RDAMVM$id"),
            YouTubeLinks.target("https://music.youtube.com/watch?v=$id&list=RDAMVM$id"),
        )
        assertEquals(
            YouTubeLinks.Target.Playlist("https://www.youtube.com/playlist?list=PLabc123"),
            YouTubeLinks.target("music.youtube.com/playlist?list=PLabc123"),
        )
        assertEquals(YouTubeLinks.Target.Video(id), YouTubeLinks.target("https://youtu.be/$id?si=x"))
        assertEquals(
            YouTubeLinks.Target.Channel("https://www.youtube.com/@canal"),
            YouTubeLinks.target("https://m.youtube.com/@canal/videos"),
        )
        assertEquals(
            YouTubeLinks.Target.Channel("https://www.youtube.com/channel/UC123"),
            YouTubeLinks.target("https://www.youtube.com/Channel/UC123"),
        )
        assertNull(YouTubeLinks.target("https://example.com/watch?v=$id"))
        assertNull(YouTubeLinks.target("https://www.youtube.com/feed/trending"))
        assertNull(YouTubeLinks.target("https://youtu.be/"))
    }

    @Test
    fun asksForLiveVideosOnlyInTheFirstSearchRequest() {
        val params = KeyTubeDownloader.LIVE_SEARCH_PARAMS
        assertEquals(
            "{\"query\":\"x\",\"params\":\"$params\"}",
            KeyTubeDownloader.replaceSearchParams("{\"query\":\"x\",\"params\": \"EgIQAQ==\"}", params),
        )
        assertEquals(
            "{\"query\":\"x\",\"params\":\"$params\"}",
            KeyTubeDownloader.replaceSearchParams("{\"query\":\"x\"}", params),
        )
        // A continuação da busca já carrega o filtro: fica como veio.
        val next = "{\"continuation\":\"abc\"}"
        assertEquals(next, KeyTubeDownloader.replaceSearchParams(next, params))
    }
}
