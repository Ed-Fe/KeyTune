package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LiveReconnectTest {
    @Test
    fun threeAttemptsLikeWindows() {
        assertEquals(2_000L, LiveReconnect.delayFor(0))
        assertEquals(5_000L, LiveReconnect.delayFor(1))
        assertEquals(10_000L, LiveReconnect.delayFor(2))
        assertNull(LiveReconnect.delayFor(3))
        assertNull(LiveReconnect.delayFor(-1))
    }

    @Test
    fun onlyNetworkErrorsAreRetried() {
        assertTrue(LiveReconnect.isRecoverable(2001)) // conexão falhou
        assertTrue(LiveReconnect.isRecoverable(2002)) // tempo esgotado
        assertTrue(LiveReconnect.isRecoverable(2004)) // status HTTP ruim
        assertTrue(LiveReconnect.isRecoverable(1002)) // atrás da janela ao vivo
        assertFalse(LiveReconnect.isRecoverable(2005)) // arquivo inexistente
        assertFalse(LiveReconnect.isRecoverable(2007)) // HTTP sem criptografia
        assertFalse(LiveReconnect.isRecoverable(3001)) // arquivo malformado
        assertFalse(LiveReconnect.isRecoverable(4001)) // decodificador
    }
}
