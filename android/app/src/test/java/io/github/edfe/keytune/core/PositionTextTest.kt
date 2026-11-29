package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class PositionTextTest {
    @Test
    fun formatsMinutesAndHours() {
        assertEquals("0:00", PositionText.format(0))
        assertEquals("4:05", PositionText.format(245_999))
        assertEquals("1:02:03", PositionText.format(3_723_000))
        assertEquals("0:00", PositionText.format(-5_000))
    }
}
