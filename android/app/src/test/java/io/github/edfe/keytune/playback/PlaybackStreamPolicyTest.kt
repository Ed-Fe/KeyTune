package io.github.edfe.keytune.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaybackStreamPolicyTest {
    @Test fun neverRetriesAuthenticationOrNonGoogleVideoForbiddenResponses() {
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(401, "video.googlevideo.com"))
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(407, "video.googlevideo.com"))
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(451, "video.googlevideo.com"))
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(403, null))
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(403, "googlevideo.com.example"))
        assertFalse(PlaybackStreamPolicy.retryableYouTubeStatus(403, "youtube.com"))
        assertTrue(PlaybackStreamPolicy.retryableYouTubeStatus(403, "rr1.Sn.GoogleVideo.Com"))
    }

    @Test fun allowsOnlyHeaderNamesThatCanTravelAcrossMedia3Redirects() {
        val original = mapOf(
            "Origin" to "https://media.example",
            "referer" to "https://media.example/watch",
            "Authorization" to "private",
            "Cookie" to "private",
            "USER-AGENT" to "Player",
            "Accept" to "*/*",
        )
        assertEquals(mapOf("USER-AGENT" to "Player", "Accept" to "*/*"), PlaybackStreamPolicy.safeHeaders(original))
    }

    @Test fun scopedWebHeadersNeverSendPathsOrCredentials() {
        assertEquals(
            mapOf("Referer" to "https://media.example:8443/", "Accept" to "*/*"),
            PlaybackStreamPolicy.scopedWebHeaders(
                mapOf(
                    "referer" to "https://media.example:8443/private?token=secret#fragment",
                    "origin" to "https://user:secret@media.example",
                    "Cookie" to "secret",
                    "Authorization" to "secret",
                    "Accept" to "*/*",
                ),
            ),
        )
    }

    @Test fun requiresANewMediaLoaderWhenEitherDirectionOfStreamFormatChanges() {
        val hls = assertThrows(PlaybackStreamPolicy.FormatChanged::class.java) {
            PlaybackStreamPolicy.checkFormat(false, actualHls = true, live = false)
        }
        assertTrue(hls.hls)
        assertFalse(hls.live)
        val progressive = assertThrows(PlaybackStreamPolicy.FormatChanged::class.java) {
            PlaybackStreamPolicy.checkFormat(true, actualHls = false, live = false)
        }
        assertFalse(progressive.hls)
        PlaybackStreamPolicy.checkFormat(null, actualHls = true, live = true)
        PlaybackStreamPolicy.checkFormat(true, actualHls = true, live = true)
    }
}
