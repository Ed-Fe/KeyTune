package io.github.edfe.keytune.net

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.net.InetAddress
import java.net.ServerSocket
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.foss.youtube.next.YoutubeDL
import org.foss.youtube.next.YoutubeDLRequest
import java.io.IOException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class YtDlpResolverTest {
    @Test
    fun bundledResolverRunsInsideTheApp() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        ServerSocket(0, 4, InetAddress.getByName("127.0.0.1")).use { server ->
            val worker = thread(isDaemon = true, name = "yt-dlp-fixture") {
                while (!server.isClosed) {
                    val client = runCatching { server.accept() }.getOrNull() ?: break
                    client.use {
                        val input = it.getInputStream().bufferedReader()
                        val request = input.readLine() ?: return@use
                        while (!input.readLine().isNullOrEmpty()) Unit
                        val body = if (request.startsWith("HEAD ")) "" else "MP4"
                        it.getOutputStream().write(
                            ("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\n" +
                                "Content-Length: 3\r\nConnection: close\r\n\r\n" + body).toByteArray(Charsets.US_ASCII),
                        )
                    }
                }
            }
            try {
                val url = "http://127.0.0.1:${server.localPort}/sample.mp4"
                val result = YtDlpResolver.resolve(context, url, YtDlpResolver.Mode.PLAYBACK)
                assertEquals(url, result.primary.url)
            } finally {
                server.close()
                worker.join(2_000)
            }
        }
    }

    @Test
    fun canceledResolverReleasesTheRequestId() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val id = UUID.randomUUID()
        YoutubeDL.initializeLib(context)
        ServerSocket(0, 4, InetAddress.getByName("127.0.0.1")).use { server ->
            val connected = CompletableDeferred<Unit>()
            val release = CountDownLatch(1)
            val worker = thread(isDaemon = true, name = "resolver-cancel-fixture") {
                runCatching {
                    server.accept().use {
                        connected.complete(Unit)
                        release.await(20, TimeUnit.SECONDS)
                    }
                }
            }
            try {
                val url = "http://127.0.0.1:${server.localPort}/wait.mp4"
                val job = launch {
                    YoutubeDL.execute(
                        YoutubeDLRequest(url).addOption("--ignore-config").addOption("--dump-single-json"),
                        processId = id,
                    )
                }
                withTimeout(15_000) { connected.await() }
                withTimeout(12_000) { job.cancelAndJoin() }
                val version = YoutubeDL.execute(YoutubeDLRequest(emptyList()).addOption("--version"), processId = id)
                assertEquals(YoutubeDL.bundledEngineVersion, version.out.trim())
            } finally {
                release.countDown()
                server.close()
                worker.join(2_000)
            }
        }
    }

    @Test
    fun parsesDirectAndAdaptiveFormatsWithoutForwardingCredentials() {
        val response = JSONObject(
            """{"title":"Vídeo","http_headers":{"Cookie":"secret","Referer":"https://example.com/watch?token=secret"},
                "requested_formats":[
                 {"url":"https://cdn.example.com/audio.m4a","protocol":"https","ext":"m4a","vcodec":"none"},
                 {"url":"https://cdn.example.com/video.mp4","protocol":"https","ext":"mp4","vcodec":"h264","height":720,
                  "http_headers":{"Authorization":"Bearer secret","User-Agent":"KeyTune"}}]}""",
        )
        val plan = YtDlpResolver.parse(response, YtDlpResolver.Mode.DOWNLOAD_VIDEO)
        assertEquals("Vídeo", plan.title)
        assertEquals(720, plan.height)
        assertTrue(plan.primary.hasVideo)
        assertEquals("video/mp4", plan.primary.mime)
        assertEquals(mapOf("Referer" to "https://example.com/watch", "User-Agent" to "KeyTune"), plan.primary.headers)
        assertEquals("m4a", plan.companionAudio?.extension)
        assertFalse(checkNotNull(plan.companionAudio).hasVideo)
    }

    @Test
    fun downloadsFragmentedAudioBySegmentUrlAndResolvesRelativePaths() {
        val data = JSONObject(
            """{"url":"https://cdn.example.com/manifest.m3u8","protocol":"m3u8_native","ext":"m4a","vcodec":"none",
                "fragment_base_url":"https://cdn.example.com/seg/",
                "fragments":[{"url":"https://cdn.example.com/seg/0.ts"},{"path":"1.ts"},{"path":"2.ts"}]}""",
        )
        val plan = YtDlpResolver.parse(data, YtDlpResolver.Mode.DOWNLOAD_AUDIO)
        assertFalse(plan.primary.isHls)
        assertEquals("audio/mp4", plan.primary.mime)
        assertEquals(
            listOf(
                "https://cdn.example.com/seg/0.ts", "https://cdn.example.com/seg/1.ts", "https://cdn.example.com/seg/2.ts",
            ),
            plan.primary.fragments,
        )
    }

    @Test
    fun ignoresFragmentsOutsideDownloadModesSoPlaybackStillGetsTheManifest() {
        val data = JSONObject(
            """{"url":"https://cdn.example.com/manifest.m3u8","protocol":"m3u8_native","ext":"m4a","vcodec":"none",
                "fragments":[{"url":"https://cdn.example.com/seg/0.ts"}]}""",
        )
        val plan = YtDlpResolver.parse(data, YtDlpResolver.Mode.PLAYBACK_AUDIO)
        assertTrue(plan.primary.isHls)
        assertNull(plan.primary.fragments)
    }

    @Test
    fun playsHlsButDoesNotSaveManifestAsMediaAndRejectsNonWebOrDrm() {
        val hls = JSONObject(
            """{"url":"https://example.com/media","protocol":"m3u8_native","ext":"mp4","is_live":true}""",
        )
        val plan = YtDlpResolver.parse(hls, YtDlpResolver.Mode.PLAYBACK_AUDIO)
        assertTrue(plan.primary.isHls)
        assertTrue(plan.isLive)
        assertNull(plan.companionAudio)
        assertThrows(IOException::class.java) { YtDlpResolver.parse(hls, YtDlpResolver.Mode.DOWNLOAD_VIDEO) }
        for (data in listOf(
            """{"url":"file:///sdcard/test.mp4","protocol":"http"}""",
            """{"url":"https://user:pass@example.com/video.mp4","protocol":"http"}""",
            """{"url":"https://example.com/video.mp4","protocol":"https","has_drm":true}""",
        )) {
            assertThrows(IOException::class.java) {
                YtDlpResolver.parse(JSONObject(data), YtDlpResolver.Mode.PLAYBACK)
            }
        }
    }
}
