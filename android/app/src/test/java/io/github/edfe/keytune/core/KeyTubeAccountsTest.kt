package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyTubeAccountsTest {
    private val fallback: (Int) -> String = { "Conta $it" }

    @Test
    fun newSessionBecomesActive() {
        val accounts = KeyTubeAccounts().addSession("a=1").addSession("b=2")
        assertEquals(listOf("1", "2"), accounts.accounts.map { it.id })
        assertEquals("2", accounts.active?.id)
        assertEquals("b=2", accounts.active?.cookie)
    }

    @Test
    fun sessionAccountsStopAtRepeatOrMissing() {
        assertEquals(
            listOf(0 to "Ana", 1 to "Bia"),
            KeyTubeAccounts.sessionAccounts(listOf("Ana", "Bia", "Ana", "Caio"), fallback),
        )
        assertEquals(listOf(0 to "Ana"), KeyTubeAccounts.sessionAccounts(listOf("Ana", null, "Bia"), fallback))
        assertEquals(listOf(0 to "Conta 1", 1 to "Bia"), KeyTubeAccounts.sessionAccounts(listOf("", "Bia"), fallback))
    }

    @Test
    fun adoptSessionSplitsIntoOneAccountPerGoogleAccount() {
        val start = KeyTubeAccounts().addSession("a=1").rename("1", "Ana").addSession("b=2")
        val adopted = start.adoptSession("2", listOf(0 to "Bia", 1 to "Caio"), chosenAuthUser = 1)
        assertEquals(listOf("Ana", "Bia", "Caio"), adopted.accounts.map { it.name })
        assertEquals(listOf(0, 0, 1), adopted.accounts.map { it.authUser })
        assertEquals("Caio", adopted.active?.name)
        assertEquals("b=2", adopted.active?.cookie)
        assertTrue(adopted.accounts.all { it.discovered || it.name == "Ana" })
        assertEquals(adopted.accounts.size, adopted.accounts.map { it.id }.toSet().size)
    }

    @Test
    fun adoptSessionReplacesTheSameAccountLoggedInAgain() {
        val start = KeyTubeAccounts().addSession("old").rename("1", "Ana").addSession("new")
        val adopted = start.adoptSession("2", listOf(0 to "Ana"), chosenAuthUser = 0)
        assertEquals(1, adopted.accounts.size)
        assertEquals("new", adopted.active?.cookie)
    }

    @Test
    fun adoptSessionWithNothingFoundOnlyMarksDiscovered() {
        val start = KeyTubeAccounts().addSession("a=1")
        val adopted = start.adoptSession("1", emptyList(), chosenAuthUser = 0)
        assertEquals(1, adopted.accounts.size)
        assertTrue(adopted.accounts.single().discovered)
    }

    @Test
    fun removeMovesActiveToFirstLeft() {
        val start = KeyTubeAccounts().addSession("a=1").addSession("b=2")
        val removed = start.remove("2")
        assertEquals("1", removed.active?.id)
        assertNull(removed.remove("1").active)
        assertEquals("2", start.switchTo("2").remove("1").activeId)
    }

    @Test
    fun lastOfSessionLooksAtTheCookie() {
        val accounts = KeyTubeAccounts().addSession("a=1").adoptSession("1", listOf(0 to "Ana", 1 to "Bia"), 0)
        assertFalse(accounts.isLastOfSession("1"))
        assertTrue(accounts.remove("2").isLastOfSession("1"))
    }

    @Test
    fun switchToUnknownKeepsActive() {
        val accounts = KeyTubeAccounts().addSession("a=1")
        assertEquals("1", accounts.switchTo("9").activeId)
    }
}
