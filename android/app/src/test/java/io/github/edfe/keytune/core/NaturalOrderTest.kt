package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class NaturalOrderTest {
    @Test
    fun numbersSortByValue() {
        val names = listOf("Faixa 10.mp3", "faixa 2.mp3", "Faixa 1.mp3", "Abertura.mp3")
        assertEquals(
            listOf("Abertura.mp3", "Faixa 1.mp3", "faixa 2.mp3", "Faixa 10.mp3"),
            names.sortedWith(NaturalOrder),
        )
    }

    @Test
    fun leadingZerosAreStable() {
        assertEquals(listOf("1.mp3", "01.mp3", "2.mp3"), listOf("2.mp3", "01.mp3", "1.mp3").sortedWith(NaturalOrder))
    }
}
