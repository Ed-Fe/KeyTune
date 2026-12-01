package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ResumePolicyTest {
    @Test
    fun onlyLongMediaAwayFromTheEdges() {
        val hour = 3_600_000L
        assertTrue(ResumePolicy.shouldRemember(60_000, hour))
        assertFalse(ResumePolicy.shouldRemember(10_000, hour))
        assertFalse(ResumePolicy.shouldRemember(hour - 10_000, hour))
        assertFalse(ResumePolicy.shouldRemember(60_000, 4 * 60_000))
        assertEquals(57_000L, ResumePolicy.resumePosition(60_000))
    }
}
