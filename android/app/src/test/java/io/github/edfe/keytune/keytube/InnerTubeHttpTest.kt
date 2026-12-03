package io.github.edfe.keytune.keytube

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class InnerTubeHttpTest {
    private val sent = mutableListOf<String?>()

    private fun answer(session: String?, needsAccount: Boolean, refused: KeyTubeException.Reason?) =
        InnerTubeHttp.withPublicFallback(session, needsAccount) {
            sent += it
            if (it != null && refused != null) throw KeyTubeException(refused)
            "ok"
        }

    @Test
    fun publicContentIsAskedAgainWithoutARefusedSession() {
        assertEquals("ok", answer("cookie", needsAccount = false, refused = KeyTubeException.Reason.SIGNED_OUT))
        assertEquals(listOf("cookie", null), sent)
    }

    @Test
    fun aValidSessionIsUsedOnce() {
        assertEquals("ok", answer("cookie", needsAccount = false, refused = null))
        assertEquals(listOf<String?>("cookie"), sent)
    }

    @Test
    fun accountContentStillReportsTheRefusedSession() {
        val error = assertThrows(KeyTubeException::class.java) {
            answer("cookie", needsAccount = true, refused = KeyTubeException.Reason.SIGNED_OUT)
        }
        assertEquals(KeyTubeException.Reason.SIGNED_OUT, error.reason)
        assertEquals(listOf<String?>("cookie"), sent)
    }

    @Test
    fun otherErrorsAreNotAskedAgain() {
        assertThrows(KeyTubeException::class.java) {
            answer("cookie", needsAccount = false, refused = KeyTubeException.Reason.NETWORK)
        }
        assertEquals(listOf<String?>("cookie"), sent)
    }
}
