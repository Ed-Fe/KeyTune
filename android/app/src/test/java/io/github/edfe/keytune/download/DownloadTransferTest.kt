package io.github.edfe.keytune.download

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.InetSocketAddress
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.net.YtDlpResolver
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assert.assertFalse
import org.junit.Test

class DownloadTransferTest {
    @Test fun validatesTheWholeContentRange() {
        assertEquals(MediaByteRange(10, 19, 20), MediaByteRange.parse("bytes 10-19/20", 10, 30, 20))
        for (bad in listOf(null, "bytes 9-19/20", "bytes 10-20/20", "bytes 10-9/20", "bytes 10-19/21",
            "bytes 10-19/*", "bytes 10-999999999999999999999/20", "bytes 10-31/42")) {
            assertThrows(IOException::class.java) { MediaByteRange.parse(bad, 10, 30, 20) }
        }
    }

    @Test fun resumesShortResponsesFromExactlyTheWrittenByte() {
        val ranges = mutableListOf<String>()
        serve({ request ->
            val range = request.requestHeaders.getFirst("Range")
            ranges.add(range)
            request.responseHeaders.add("ETag", "\"test\"")
            if (range.startsWith("bytes=0-")) {
                request.responseHeaders.add("Content-Range", "bytes 0-4/5")
                request.sendResponseHeaders(206, 0) // valid chunked transfer, but fewer media bytes than declared
                request.responseBody.write(byteArrayOf(1, 2))
            } else {
                assertEquals("\"test\"", request.requestHeaders.getFirst("If-Range"))
                request.reply(206, byteArrayOf(3, 4, 5), "bytes 2-4/5")
            }
        }) { url ->
            val out = ByteArrayOutputStream()
            val progress = Progress()
            DownloadTransfer { null }.copy(source(url), out, progress)
            assertArrayEquals(byteArrayOf(1, 2, 3, 4, 5), out.toByteArray())
            assertEquals(listOf("bytes=0-4194303", "bytes=2-4194305"), ranges)
            assertEquals(5L, progress.total)
            assertEquals(5, progress.done)
        }
    }

    @Test fun rejectsFullResponseMidTransferAndUnexpected416() {
        for (code in listOf(200, 416)) {
            serve({ request ->
                if (request.requestHeaders.getFirst("Range").startsWith("bytes=0-")) {
                    request.reply(206, byteArrayOf(1), "bytes 0-0/2")
                } else {
                    request.reply(code, byteArrayOf(9), if (code == 416) "bytes */2" else null)
                }
            }) { url ->
                val out = ByteArrayOutputStream()
                assertThrows(IOException::class.java) { DownloadTransfer { null }.copy(source(url), out, Progress()) }
                assertArrayEquals(byteArrayOf(1), out.toByteArray())
            }
        }
    }

    @Test fun acceptsInitialFullResponseButRejectsEmptyAndOversizedBodies() {
        serve({ it.reply(200, byteArrayOf(1, 2)) }) { url ->
            val out = ByteArrayOutputStream()
            DownloadTransfer { null }.copy(source(url), out, Progress())
            assertArrayEquals(byteArrayOf(1, 2), out.toByteArray())
        }
        serve({ it.reply(200, byteArrayOf()) }) { url ->
            assertThrows(IOException::class.java) {
                DownloadTransfer { null }.copy(source(url), ByteArrayOutputStream(), Progress())
            }
        }
        serve({ request ->
            request.responseHeaders.add("Content-Range", "bytes 0-0/1")
            request.sendResponseHeaders(206, 0)
            request.responseBody.write(byteArrayOf(1, 2))
        }) { url ->
            assertThrows(IOException::class.java) {
                DownloadTransfer { null }.copy(source(url), ByteArrayOutputStream(), Progress())
            }
        }
    }

    @Test fun neverRetriesStorageFailureOrCancellation() {
        var requests = 0
        serve({ request ->
            requests++
            request.reply(206, byteArrayOf(1), "bytes 0-0/2")
        }) { url ->
            val output = object : java.io.OutputStream() {
                override fun write(byte: Int) { throw IOException("disk full") }
            }
            assertEquals("disk full", assertThrows(IOException::class.java) {
                DownloadTransfer { null }.copy(source(url), output, Progress())
            }.message)
            assertEquals(1, requests)
            val cancelled = object : Progress() {
                override fun add(bytes: Int) { throw IOException("cancelled") }
            }
            assertEquals("cancelled", assertThrows(IOException::class.java) {
                DownloadTransfer { null }.copy(source(url), ByteArrayOutputStream(), cancelled)
            }.message)
            assertEquals(1, requests)
        }
    }

    @Test fun supportsProgressiveGetWithResolverHeaders() {
        serve({ request ->
            assertEquals("https://source.example/watch", request.requestHeaders.getFirst("Referer"))
            assertEquals(null, request.requestHeaders.getFirst("Range"))
            request.reply(200, byteArrayOf(1, 2))
        }) { url ->
            val out = ByteArrayOutputStream()
            val resolved = DownloadTransfer.Source(url, mapOf("Referer" to "https://source.example/watch"), "audio/mp4", false, "m4a")
            DownloadTransfer { null }.copy(resolved, out, Progress())
            assertArrayEquals(byteArrayOf(1, 2), out.toByteArray())
        }
    }

    @Test fun concatenatesFragmentsInOrderAndRetriesEachOneIndependently() {
        var secondSegmentAttempts = 0
        serve({ request ->
            when (request.requestURI.path) {
                "/seg0" -> request.reply(200, byteArrayOf(1, 2))
                "/seg1" -> {
                    secondSegmentAttempts++
                    if (secondSegmentAttempts == 1) request.reply(503, byteArrayOf())
                    else request.reply(200, byteArrayOf(3, 4))
                }
                else -> request.reply(200, byteArrayOf(5, 6))
            }
        }) { url ->
            val out = ByteArrayOutputStream()
            val progress = Progress()
            val fragmented = DownloadTransfer.Source(
                "${url}manifest.m3u8", emptyMap(), null, inPieces = false,
                fragments = listOf("${url}seg0", "${url}seg1", "${url}seg2"),
            )
            DownloadTransfer { null }.copy(fragmented, out, progress)
            assertArrayEquals(byteArrayOf(1, 2, 3, 4, 5, 6), out.toByteArray())
            assertEquals(2, secondSegmentAttempts)
            assertEquals(6, progress.done)
        }
    }

    @Test fun restartsASegmentWhoseConnectionDropsWithoutRepeatingBytes() {
        var attempts = 0
        serve({ request ->
            if (++attempts == 1) {
                request.sendResponseHeaders(200, 4)
                request.responseBody.write(byteArrayOf(1, 2))
                request.responseBody.flush()
                request.close()
            } else request.reply(200, byteArrayOf(1, 2, 3, 4))
        }) { url ->
            val out = ByteArrayOutputStream()
            DownloadTransfer { null }.copy(DownloadTransfer.Source(url, emptyMap(), null, inPieces = false, fragments = listOf("${url}a")), out, Progress())
            assertArrayEquals(byteArrayOf(1, 2, 3, 4), out.toByteArray())
            assertEquals(2, attempts)
        }
    }

    @Test fun keepsMediaLabeledAsTextButNeverAPageAndStopsAtAPermanentError() {
        var status = 200; var type = "text/plain"; var body = byteArrayOf(1, 2, 3); var requests = 0
        serve({ request ->
            requests++
            request.responseHeaders.add("Content-Type", type)
            request.reply(status, body)
        }) { url ->
            fun download() = ByteArrayOutputStream().also {
                DownloadTransfer { null }.copy(DownloadTransfer.Source(url, emptyMap(), null, inPieces = true), it, Progress())
            }.toByteArray()
            assertArrayEquals(body, download())
            body = "<!DOCTYPE html><p>".toByteArray()
            assertThrows(IOException::class.java) { download() }
            type = "text/html"; status = 404; requests = 0
            assertEquals(404, assertThrows(DownloadHttpFailure::class.java) { download() }.status)
            assertEquals(1, requests)
        }
    }

    @Test fun asksForPiecesOnlyFromYouTubeServers() {
        fun pieces(url: String) = DownloadTransfer { null }
            .sourceOf(YtDlpResolver.Stream(url, emptyMap(), "audio/mp4", "m4a", isHls = false), video = false).inPieces
        assertEquals(true, pieces("https://rr1---sn-x.googlevideo.com/videoplayback"))
        assertEquals(false, pieces("https://cdn.example.com/a.m4a"))
    }

    @Test fun asksAgainForAnEmptyOrShortSegmentWithoutKeepingItsBytes() {
        val attempts = mutableMapOf<String, Int>()
        serve({ request ->
            val path = request.requestURI.path
            val attempt = attempts.merge(path, 1, Int::plus)
            when {
                path == "/empty" && attempt == 1 -> request.reply(200, byteArrayOf())
                path == "/empty" -> request.reply(200, byteArrayOf(3, 4))
                path == "/never" -> request.reply(200, byteArrayOf())
                else -> request.reply(200, byteArrayOf(1, 2))
            }
        }) { url ->
            fun source(vararg names: String) = DownloadTransfer.Source(url, emptyMap(), null, inPieces = true, fragments = names.map { "$url$it" })
            val out = ByteArrayOutputStream()
            DownloadTransfer { null }.copy(source("first", "empty"), out, Progress())
            assertArrayEquals(byteArrayOf(1, 2, 3, 4), out.toByteArray())
            assertEquals(2, attempts["/empty"])
            assertThrows(IOException::class.java) { DownloadTransfer { null }.copy(source("never"), ByteArrayOutputStream(), Progress()) }
            assertEquals(4, attempts["/never"])
        }
    }

    @Test fun fetchesTheResolvedStreamsOwnAddressAndHeaders() {
        val headers = mapOf("User-Agent" to "test")
        val stream = YtDlpResolver.Stream("https://media.example.com/a.mp4", headers, "video/mp4", "mp4", isHls = false, hasVideo = true)
        val source = DownloadTransfer { null }.sourceOf(stream, video = false)
        assertEquals(stream.url, source.url)
        assertEquals(headers, source.headers)
    }

    @Test fun turnsAnHlsAudioStreamIntoItsSegmentsButRefusesItForVideo() {
        serve({ request ->
            request.reply(200, "#EXTM3U\n#EXTINF:5,\n0.ts\n#EXTINF:5,\n1.ts\n#EXT-X-ENDLIST\n".toByteArray())
        }) { url ->
            val stream = YtDlpResolver.Stream(url, emptyMap(), "application/x-mpegURL", "mp4", isHls = true, hasVideo = true)
            val transfer = DownloadTransfer { null }
            assertEquals(listOf("0.ts", "1.ts"), transfer.sourceOf(stream, video = false).fragments?.map { it.substringAfterLast('/') })
            assertThrows(UnsupportedDownloadStream::class.java) { transfer.sourceOf(stream, video = true) }
        }
    }

    @Test fun neverSavesKnownManifestsAsMedia() {
        for (mime in listOf("application/x-mpegURL", "application/dash+xml")) {
            serve({ request ->
                request.responseHeaders.add("Content-Type", mime)
                request.reply(200, byteArrayOf(1, 2))
            }) { url ->
                val out = ByteArrayOutputStream()
                val source = DownloadTransfer.Source(url, emptyMap(), null, inPieces = false)
                assertThrows(UnsupportedDownloadStream::class.java) { DownloadTransfer { null }.copy(source, out, Progress()) }
                assertEquals(0, out.size())
            }
        }
    }

    @Test fun rejectsAnExtensionlessManifestWithGenericMime() {
        serve({ request ->
            request.responseHeaders.add("Content-Type", "application/octet-stream")
            request.reply(200, "#EXTM3U\n#EXT-X-ENDLIST\n".toByteArray())
        }) { url ->
            val out = ByteArrayOutputStream()
            val source = DownloadTransfer.Source(url, emptyMap(), null, inPieces = false)
            assertThrows(UnsupportedDownloadStream::class.java) { DownloadTransfer { null }.copy(source, out, Progress()) }
            assertEquals(0, out.size())
        }
    }

    @Test fun stripsOriginAndRefererWhenRedirectChangesOnlyThePort() {
        val received = mutableListOf<List<String?>>()
        serve({ target ->
            received.add(listOf(
                target.requestHeaders.getFirst("Referer"),
                target.requestHeaders.getFirst("Origin"),
                target.requestHeaders.getFirst("Authorization"),
            ))
            target.reply(200, byteArrayOf(7))
        }) { destination ->
            serve({ initial ->
                received.add(listOf(
                    initial.requestHeaders.getFirst("Referer"),
                    initial.requestHeaders.getFirst("Origin"),
                    initial.requestHeaders.getFirst("Authorization"),
                ))
                initial.responseHeaders.add("Location", if (initial.requestURI.path == "/") "/relative" else destination)
                initial.sendResponseHeaders(302, -1)
            }) { original ->
                val headers = mapOf("Referer" to "https://source.example/path", "Origin" to "https://source.example",
                    "Authorization" to "Bearer test")
                val output = ByteArrayOutputStream()
                val source = DownloadTransfer.Source(original, headers, null, inPieces = false)
                DownloadTransfer { null }.copy(source, output, Progress())
                assertArrayEquals(byteArrayOf(7), output.toByteArray())
                // The host JDK may suppress the Origin header even on the initial request.
                for (entry in received.take(2)) {
                    assertEquals(headers["Referer"], entry[0])
                    assertEquals(headers["Authorization"], entry[2])
                }
                assertEquals(listOf(null, null, null), received.last())
                assertEquals(3, received.size)
            }
        }
    }

    @Test fun doesNotSendResumeValidatorToRedirectedOrigin() {
        val targetValidators = mutableListOf<String?>()
        serve({ target ->
            targetValidators.add(target.requestHeaders.getFirst("If-Range"))
            target.reply(206, byteArrayOf(2), "bytes 1-1/2")
        }) { destination ->
            serve({ initial ->
                if (initial.requestHeaders.getFirst("Range").startsWith("bytes=0-")) {
                    initial.responseHeaders.add("ETag", "\"initial-origin\"")
                    initial.reply(206, byteArrayOf(1), "bytes 0-0/2")
                } else {
                    assertEquals("\"initial-origin\"", initial.requestHeaders.getFirst("If-Range"))
                    initial.responseHeaders.add("Location", destination)
                    initial.sendResponseHeaders(302, -1)
                }
            }) { original ->
                val out = ByteArrayOutputStream()
                assertThrows(IOException::class.java) { DownloadTransfer { null }.copy(source(original), out, Progress()) }
                assertEquals(listOf(null), targetValidators)
                assertArrayEquals(byteArrayOf(1), out.toByteArray())
            }
        }
    }

    @Test fun rejectsUnsafeRedirectsAndCapsLoops() {
        for (destination in listOf("file:///tmp/invalid", "http://user@127.0.0.1/", "/")) {
            var requests = 0
            serve({ request ->
                requests++
                request.responseHeaders.add("Location", destination)
                request.sendResponseHeaders(302, -1)
            }) { original ->
                val out = ByteArrayOutputStream()
                assertThrows(java.net.ProtocolException::class.java) {
                    DownloadTransfer { null }.copy(source(original), out, Progress())
                }
                assertEquals(if (destination == "/") 6 else 1, requests)
                assertEquals(0, out.size())
            }
        }
    }

    @Test fun limitsResolverFallbackToEligibleNativeFailures() {
        for (reason in KeyTubeException.Reason.entries) {
            assertEquals(
                reason in setOf(
                    KeyTubeException.Reason.NETWORK, KeyTubeException.Reason.NO_AUDIO,
                    KeyTubeException.Reason.FAILED, KeyTubeException.Reason.DOWNLOAD_FORMAT,
                    KeyTubeException.Reason.BOT_CHECK,
                ),
                shouldRetryNativeDownload(KeyTubeException(reason)),
            )
        }
        for (status in listOf(401, 403, 404, 410, 451)) {
            assertFalse(shouldRetryNativeDownload(DownloadHttpFailure(status)))
        }
        assertTrue(shouldRetryNativeDownload(DownloadHttpFailure(503)))
        assertTrue(shouldRetryNativeDownload(DownloadHttpFailure(403, fromYouTubeCdn = true)))
        assertFalse(shouldRetryNativeDownload(DownloadHttpFailure(401, fromYouTubeCdn = true)))
        assertTrue(shouldRetryNativeDownload(java.io.EOFException()))
        assertFalse(shouldRetryNativeDownload(javax.net.ssl.SSLException("certificate")))
        assertFalse(shouldRetryNativeDownload(UnsupportedDownloadStream()))
        assertFalse(shouldRetryNativeDownload(java.util.concurrent.CancellationException()))
    }

    private open class Progress : TransferProgress {
        override var total: Long? = null
        var done = 0
        override fun add(bytes: Int) { done += bytes }
    }

    private fun source(url: String) = DownloadTransfer.Source(url, emptyMap(), null, inPieces = true)

    private fun serve(handler: (HttpExchange) -> Unit, test: (String) -> Unit) {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        server.createContext("/") { request -> try { handler(request) } finally { request.close() } }
        server.start()
        try {
            test("http://127.0.0.1:${server.address.port}/")
        } finally {
            server.stop(0)
        }
    }

    private fun HttpExchange.reply(status: Int, bytes: ByteArray, range: String? = null) {
        range?.let { responseHeaders.add("Content-Range", it) }
        sendResponseHeaders(status, if (bytes.isEmpty()) -1 else bytes.size.toLong())
        if (bytes.isNotEmpty()) responseBody.write(bytes)
    }
}
