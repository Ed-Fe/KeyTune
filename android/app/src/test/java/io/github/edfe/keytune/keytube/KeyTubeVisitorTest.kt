package io.github.edfe.keytune.keytube

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeyTubeVisitorTest {
    private val first = "CgtBQkNERUZHSElKSyiAgICA"
    private val second = "CgtaWVhXVlVUU1JRUCiAgICA"

    @Test
    fun startsEmptyAndKeepsWhatArrives() {
        val visitor = KeyTubeVisitor()
        assertNull(visitor.current())
        visitor.remember(first)
        assertEquals(first, visitor.current())
    }

    @Test
    fun ignoresEmptyOrOddValues() {
        val visitor = KeyTubeVisitor()
        visitor.remember(first)
        visitor.remember("")
        visitor.remember(null)
        visitor.remember("abc\"} injetado")
        assertEquals(first, visitor.current())
    }

    @Test
    fun botCheckSwitchesToTheVisitorFromTheResponse() {
        val visitor = KeyTubeVisitor()
        visitor.remember(first)
        assertEquals(second, visitor.replace(first, second))
        assertEquals(second, visitor.current())
    }

    @Test
    fun botCheckWithoutANewVisitorStartsOverWithNone() {
        val visitor = KeyTubeVisitor()
        visitor.remember(first)
        assertNull(visitor.replace(first, first))
        assertNull(visitor.current())
    }

    @Test
    fun firstRequestWithoutVisitorRetriesWithTheOneReceived() {
        val visitor = KeyTubeVisitor()
        assertEquals(first, visitor.replace(null, first))
        assertEquals(first, visitor.current())
    }
}
