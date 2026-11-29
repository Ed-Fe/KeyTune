package io.github.edfe.keytune.radio

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class RadioDirectoryTest {
    @Test
    fun languagesJoinTheSpellingsOfOneLanguage() {
        val groups = RadioLanguages.group(
            listOf(
                RadioGroup("english", 300, "en"),
                RadioGroup("portuguese", 100, "pt"),
                RadioGroup("brazilian portuguese", 50, ""),
                RadioGroup("português", 20, "pt"),
                RadioGroup("klingon radio", 2, ""),
            ),
            Locale.Builder().setLanguage("pt").setRegion("BR").build(),
        )
        assertEquals(listOf("Inglês", "Português", "Klingon radio"), groups.map { it.title })
        val portuguese = groups[1]
        assertEquals(listOf("portuguese", "brazilian portuguese", "português"), portuguese.variants)
        assertEquals(170, portuguese.stationCount)
        assertTrue(portuguese.isEstimate)
        assertFalse(groups[0].isEstimate)
    }

    @Test
    fun submissionSendsOnlyWhatWasFilled() {
        val fields = RadioSubmission(name = " Rádio ", url = "https://exemplo.com/stream", tags = "").fields()
        assertEquals(mapOf("name" to "Rádio", "url" to "https://exemplo.com/stream"), fields)
        assertEquals("pt,en", RadioSubmission.commaList(" pt, en ,"))
    }

    @Test
    fun onlyHttpAddressesAreAccepted() {
        assertTrue(RadioSubmission.isHttpUrl("http://exemplo.com:8000/live"))
        assertTrue(RadioSubmission.isHttpUrl("HTTPS://exemplo.com"))
        assertFalse(RadioSubmission.isHttpUrl("ftp://exemplo.com"))
        assertFalse(RadioSubmission.isHttpUrl("exemplo.com/stream"))
        assertFalse(RadioSubmission.isHttpUrl("https://"))
    }
}
