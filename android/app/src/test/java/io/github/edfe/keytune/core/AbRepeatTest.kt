package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AbRepeatTest {
    @Test
    fun orderedRejectsTooShort() {
        assertEquals(AbRange(1_000, 5_000), AbRepeat.ordered(5_000, 1_000))
        assertNull(AbRepeat.ordered(1_000, 1_400))
    }

    @Test
    fun betweenBookmarks() {
        val marks = listOf(Bookmark("a", 10_000), Bookmark("b", 30_000))
        assertEquals(AbRange(0, 10_000), AbRepeat.betweenBookmarks(marks, 5_000))
        assertEquals(AbRange(10_000, 30_000), AbRepeat.betweenBookmarks(marks, 10_000))
        assertNull(AbRepeat.betweenBookmarks(marks, 40_000))
    }

    @Test
    fun buttonCycle() {
        val state = AbLoopState()
        assertEquals(AbLoopState.Result.StartMarked(2_000), state.press(2_000))
        assertEquals(AbLoopState.Result.TooShort, state.press(2_100))
        assertEquals(AbLoopState.Result.LoopOn(AbRange(2_000, 8_000)), state.press(8_000))
        assertTrue(state.isLooping)
        assertEquals(AbLoopState.Result.Off, state.press(9_000))
        assertNull(state.range)
        assertNull(state.pendingStartMs)
    }
}
