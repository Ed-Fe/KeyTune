package io.github.edfe.keytune.playback

import androidx.annotation.OptIn
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.edfe.keytune.net.YtDlpResolver
import java.io.Closeable
import java.net.InetAddress
import java.net.ServerSocket
import java.util.Locale
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@OptIn(UnstableApi::class)
class ExternalHlsPlaybackTest {
    @Test
    fun playsHlsThatNeedsOriginAndRefererWithoutLeakingThemOnRedirect() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val segment = instrumentation.context.assets.open("hls-silence.ts").use { it.readBytes() }
        val origin = "https://media.example.test"
        val destination = Fixture { _, _ -> Reply("200 OK", mapOf("Content-Type" to "video/mp2t"), segment) }
        destination.use {
            Fixture { path, headers ->
                if (headers["origin"] != origin || headers["referer"] != "$origin/") {
                    Reply("412 Precondition Failed")
                } else when (path) {
                    "/start.m3u8" -> Reply("302 Found", mapOf("Location" to "/stream.m3u8"))
                    "/stream.m3u8" -> Reply(
                        "200 OK",
                        mapOf("Content-Type" to "application/vnd.apple.mpegurl"),
                        "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:1.024,\n/segment.ts\n#EXT-X-ENDLIST\n".toByteArray(),
                    )
                    "/segment.ts" -> Reply("302 Found", mapOf("Location" to "${destination.base}/audio.ts"))
                    else -> Reply("404 Not Found")
                }
            }.use { source ->
                val result = YtDlpResolver.parse(
                    JSONObject(
                        """{"title":"HLS test","url":"${source.base}/start.m3u8","protocol":"m3u8_native",
                         "ext":"mp4","vcodec":"none","http_headers":{"Origin":"$origin",
                         "Referer":"$origin/private?token=secret","Cookie":"secret","Authorization":"secret"}}""",
                    ),
                    YtDlpResolver.Mode.PLAYBACK,
                )
                val finished = CountDownLatch(1)
                val failure = AtomicReference<PlaybackException?>()
                val ended = AtomicReference(false)
                var player: ExoPlayer? = null
                try {
                    instrumentation.runOnMainSync {
                        val factory = WebMediaStreams.mediaSources(
                            context,
                            DefaultMediaSourceFactory(context),
                            resolveExternal = { result },
                        ) { DefaultHttpDataSource.Factory() }
                        val active = ExoPlayer.Builder(context).setMediaSourceFactory(factory).build()
                        player = active
                        active.addListener(object : Player.Listener {
                            override fun onPlaybackStateChanged(playbackState: Int) {
                                if (playbackState == Player.STATE_ENDED) {
                                    ended.set(true)
                                    finished.countDown()
                                }
                            }

                            override fun onPlayerError(error: PlaybackException) {
                                failure.set(error)
                                finished.countDown()
                            }
                        })
                        active.volume = 0f
                        active.setMediaItem(
                            MediaItems.externalWeb(
                                "$origin/watch", "HLS test", MimeTypes.APPLICATION_M3U8, needsResolver = true, video = false,
                            ),
                        )
                        active.prepare()
                        active.play()
                    }
                    assertTrue("Timed out waiting for HLS playback", finished.await(25, TimeUnit.SECONDS))
                    assertNull("Player failed: ${failure.get()?.stackTraceToString()}", failure.get())
                    assertTrue(ended.get())
                } finally {
                    instrumentation.runOnMainSync { player?.release() }
                }

                for (path in listOf("/start.m3u8", "/stream.m3u8", "/segment.ts")) {
                    val headers = source.requests.firstOrNull { it.first == path }?.second
                    assertNotNull("No request for $path", headers)
                    assertEquals(origin, headers?.get("origin"))
                    assertEquals("$origin/", headers?.get("referer"))
                    assertNull(headers?.get("cookie"))
                    assertNull(headers?.get("authorization"))
                }
                val redirected = destination.requests.first { it.first == "/audio.ts" }.second
                for (key in listOf("origin", "referer", "cookie", "authorization")) assertNull(redirected[key])
            }
        }
    }

    private data class Reply(val status: String, val headers: Map<String, String> = emptyMap(), val body: ByteArray = byteArrayOf())

    private class Fixture(respond: (String, Map<String, String>) -> Reply) : Closeable {
        private val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val base = "http://127.0.0.1:${server.localPort}"
        val requests = ConcurrentLinkedQueue<Pair<String, Map<String, String>>>()
        private val worker = thread(isDaemon = true, name = "hls-http-fixture") {
            while (!server.isClosed) {
                val client = runCatching { server.accept() }.getOrNull() ?: break
                client.use {
                    it.soTimeout = 3_000
                    val input = it.getInputStream().bufferedReader()
                    val path = input.readLine()?.split(' ')?.getOrNull(1) ?: return@use
                    val headers = mutableMapOf<String, String>()
                    while (true) {
                        val line = input.readLine()?.takeUnless(String::isEmpty) ?: break
                        headers[line.substringBefore(':').lowercase(Locale.ROOT)] = line.substringAfter(':').trim()
                    }
                    requests.add(path to headers)
                    val reply = respond(path, headers)
                    val output = it.getOutputStream()
                    val head = buildString {
                        append("HTTP/1.1 ${reply.status}\r\nContent-Length: ${reply.body.size}\r\nConnection: close\r\n")
                        reply.headers.forEach { (name, value) -> append("$name: $value\r\n") }
                        append("\r\n")
                    }
                    output.write(head.toByteArray(Charsets.US_ASCII))
                    output.write(reply.body)
                }
            }
        }

        override fun close() {
            server.close()
            worker.join(4_000)
        }
    }
}
