package io.github.edfe.keytune.net

import kotlin.io.path.createTempDirectory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class YtDlpResolverCookieTest {
    @Test fun writesOneNetscapeLinePerCookieForTheWholeYouTubeDomain() {
        val content = YtDlpResolver.netscapeCookieFileContent("SAPISID=abc123; LOGIN_INFO=xyz")

        assertEquals(
            "# Netscape HTTP Cookie File\n" +
                ".youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tabc123\n" +
                ".youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\txyz\n",
            content,
        )
    }

    @Test fun skipsEntriesWithoutAValue() {
        val content = YtDlpResolver.netscapeCookieFileContent("SAPISID=abc123; EMPTY=; NO_EQUALS")

        assertEquals(
            "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tabc123\n",
            content,
        )
    }

    @Test fun returnsNullWhenNoCookieSurvives() {
        assertNull(YtDlpResolver.netscapeCookieFileContent(""))
        assertNull(YtDlpResolver.netscapeCookieFileContent("EMPTY=; ALSO_EMPTY="))
    }

    @Test fun writeNetscapeCookieFileCreatesAReadableFileAndIsOmittedWhenNothingSurvives() {
        val directory = createTempDirectory(prefix = "keytube_cookie_test_").toFile()
        try {
            val file = YtDlpResolver.writeNetscapeCookieFile(directory, "SAPISID=abc123")
            assertTrue(file != null && file.exists())
            assertEquals(
                "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tabc123\n",
                file!!.readText(),
            )

            assertNull(YtDlpResolver.writeNetscapeCookieFile(directory, ""))
        } finally {
            directory.deleteRecursively()
        }
    }

    @Test fun removesOnlyCookieFilesLeftByAKilledProcess() {
        val directory = createTempDirectory(prefix = "keytube_cookie_test_").toFile()
        try {
            val now = System.currentTimeMillis()
            val old = checkNotNull(YtDlpResolver.writeNetscapeCookieFile(directory, "SAPISID=a")).apply { setLastModified(now - 10 * 60_000) }
            val fresh = checkNotNull(YtDlpResolver.writeNetscapeCookieFile(directory, "SAPISID=b"))
            val other = java.io.File(directory, "other.txt").apply { writeText("x"); setLastModified(now - 10 * 60_000) }
            YtDlpResolver.deleteCookieFiles(directory, before = now - 60_000)
            assertEquals(listOf(false, true, true), listOf(old, fresh, other).map { it.exists() })
            YtDlpResolver.deleteCookieFiles(directory)
            assertEquals(listOf(false, true), listOf(fresh, other).map { it.exists() })
        } finally {
            directory.deleteRecursively()
        }
    }
}
