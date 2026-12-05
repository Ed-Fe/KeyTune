package io.github.edfe.keytune.download

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.InetSocketAddress
import io.github.edfe.keytune.keytube.KeyTubeException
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

    @Test fun limitsResolverFallbackToEligibleNativeFailures() {
        for (reason in KeyTubeException.Reason.entries) {
            assertEquals(
                reason in setOf(
                    KeyTubeException.Reason.NETWORK, KeyTubeException.Reason.NO_AUDIO,
                    KeyTubeException.Reason.FAILED, KeyTubeException.Reason.DOWNLOAD_FORMAT,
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
