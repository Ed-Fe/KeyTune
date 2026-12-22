package io.github.edfe.keytune.net

import io.github.edfe.keytune.net.YtDlpResolver.Failure
import java.io.IOException
import org.foss.youtube.next.YoutubeDLException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class YtDlpResolverFailureTest {
    @Test fun namesTheReasonBehindYtDlpOutput() {
        val cases = mapOf(
            "ERROR: [youtube] abc: Sign in to confirm you\u2019re not a bot. Use --cookies" to Failure.BOT_CHECK,
            "ERROR: [youtube] abc: Sign in to confirm you're not a bot." to Failure.BOT_CHECK,
            "ERROR: [youtube] abc: Requested format is not available. Use --list-formats" to Failure.FORMAT_UNAVAILABLE,
            "ERROR: [youtube] abc: No video formats found!" to Failure.FORMAT_UNAVAILABLE,
            "ERROR: Unable to download webpage: Failed to resolve 'www.youtube.com'" to Failure.NETWORK,
            "ERROR: The read operation timed out" to Failure.NETWORK,
            "ERROR: something new" to Failure.OTHER,
            "" to Failure.OTHER,
        )
        for ((output, expected) in cases) {
            assertEquals(output, expected, YtDlpResolver.classify(YoutubeDLException(output)))
        }
    }

    @Test fun expiredCookiesWinOverTheBotCheckTheyCause() {
        val output = "WARNING: [youtube] The provided YouTube account cookies are no longer valid. They have " +
            "likely been rotated.\nERROR: [youtube] abc: Sign in to confirm you\u2019re not a bot."
        assertEquals(Failure.COOKIES_EXPIRED, YtDlpResolver.classify(YoutubeDLException(output)))
    }

    @Test fun reportsAManifestThatADownloadCannotUse() {
        val data = JSONObject("""{"url":"https://cdn.example.com/a.m3u8","protocol":"m3u8_native","ext":"mp4"}""")
        val error = assertThrows(IOException::class.java) { YtDlpResolver.parse(data, YtDlpResolver.Mode.DOWNLOAD_VIDEO) }
        assertEquals(Failure.UNSUPPORTED_STREAM, YtDlpResolver.classify(error))
    }

    @Test fun anAudioDownloadAcceptsHlsAndYouTubePrefersItOverTheMuxedFile() {
        val data = JSONObject("""{"url":"https://cdn.example.com/a.m3u8","protocol":"m3u8_native","ext":"mp4","vcodec":"avc1"}""")
        assertEquals(true, YtDlpResolver.parse(data, YtDlpResolver.Mode.DOWNLOAD_AUDIO).primary.isHls)
        fun order(hls: Boolean) = YtDlpResolver.selector(YtDlpResolver.Mode.DOWNLOAD_AUDIO, 0, false, hls)
            .let { it.indexOf("/worst[protocol") < it.indexOf("/best[protocol~=\"^https") }
        assertEquals(true, order(true))
        assertEquals(false, order(false))
    }

    @Test fun refusesASegmentListWithAGapInsteadOfSkippingIt() {
        val data = JSONObject(
            """{"url":"https://cdn.example.com/a.mpd","protocol":"http_dash_segments","ext":"m4a","vcodec":"none",
                "fragment_base_url":"https://cdn.example.com/seg/","fragments":[{"path":"0.m4s"},{"duration":5},{"path":"2.m4s"}]}""",
        )
        val error = assertThrows(IOException::class.java) { YtDlpResolver.parse(data, YtDlpResolver.Mode.DOWNLOAD_AUDIO) }
        assertEquals(Failure.UNSUPPORTED_STREAM, YtDlpResolver.classify(error))
    }
}
