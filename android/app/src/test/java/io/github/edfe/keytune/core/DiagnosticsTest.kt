package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class DiagnosticsTest {
    private val labels = Diagnostics.Labels(
        ok = "Em ordem",
        warning = "Aviso",
        problem = "Problema",
        noProblems = "Nenhum problema encontrado.",
        counts = { problems, warnings -> "Problemas: $problems. Avisos: $warnings." },
        advice = { "O que fazer: $it" },
        logHeading = "Registro",
    )

    @Test
    fun summaryCountsProblemsAndWarnings() {
        val ok = Diagnostics.Result("Rede", Diagnostics.Status.OK)
        assertEquals("Nenhum problema encontrado.", Diagnostics.summary(listOf(ok), labels))
        val mixed = listOf(ok, Diagnostics.Result("LRCLIB", Diagnostics.Status.PROBLEM), Diagnostics.Result("Vídeo", Diagnostics.Status.WARNING))
        assertEquals("Problemas: 1. Avisos: 1.", Diagnostics.summary(mixed, labels))
    }

    @Test
    fun reportListsProblemsFirstAndCleansTheLog() {
        val results = listOf(
            Diagnostics.Result("Rede", Diagnostics.Status.OK, "Conectado."),
            Diagnostics.Result("LRCLIB", Diagnostics.Status.PROBLEM, "HTTP 503", "Tente mais tarde."),
        )
        val report = Diagnostics.report("Diagnóstico", results, labels, listOf("Cookie: SAPISID=abc"))
        assertEquals(
            "Diagnóstico\n\nProblemas: 1. Avisos: 0.\n\nProblema: LRCLIB\nHTTP 503\nO que fazer: Tente mais tarde.\n\n" +
                "Em ordem: Rede\nConectado.\n\nRegistro\nCookie: [***]",
            report,
        )
    }

    @Test
    fun redactRemovesSessionsTokensQueriesAndEmails() {
        assertEquals("Authorization: [***]", Diagnostics.redact("Authorization: SAPISIDHASH 123_abc"))
        val url = Diagnostics.redact("GET https://rr1.googlevideo.com/videoplayback?expire=1&sig=XYZ failed")
        assertEquals("GET https://rr1.googlevideo.com/videoplayback?[***] failed", url)
        assertFalse(Diagnostics.redact("pessoa.teste@gmail.com entrou").contains("@"))
        assertEquals("SAPISID=[***]; SID=[***]", Diagnostics.redact("SAPISID=abc; SID=def"))
        assertEquals("resolved jNQXAC9IVRw by InnerTube in 812 ms", Diagnostics.redact("resolved jNQXAC9IVRw by InnerTube in 812 ms"))
    }

    @Test
    fun youtubeIsAWarningWhenTheOtherPathWorks() {
        assertEquals(Diagnostics.Status.OK, Diagnostics.youtubeStatus(worked = true, otherWorked = false))
        assertEquals(Diagnostics.Status.WARNING, Diagnostics.youtubeStatus(worked = false, otherWorked = true))
        assertEquals(Diagnostics.Status.PROBLEM, Diagnostics.youtubeStatus(worked = false, otherWorked = false))
    }

    @Test
    fun secondsFollowTheLanguage() {
        assertEquals("1,2", Diagnostics.seconds(1234, Locale.forLanguageTag("pt-BR")))
        assertEquals("1.2", Diagnostics.seconds(1234, Locale.US))
        assertTrue(Diagnostics.seconds(-5, Locale.US) == "0.0")
    }
}
