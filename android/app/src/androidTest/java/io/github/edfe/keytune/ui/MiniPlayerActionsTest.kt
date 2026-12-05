package io.github.edfe.keytune.ui

import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Button
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.edfe.keytune.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MiniPlayerActionsTest {
    @Test
    fun alternateActionsRefreshWithoutReplacingTheTitleClick() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        instrumentation.runOnMainSync {
            val context = instrumentation.targetContext
            val view = Button(context)
            val actions = mutableListOf<MiniPlayerActions.Action>()
            var opens = 0
            view.setOnClickListener { opens++ }
            val controls = MiniPlayerActions(view) { action -> actions.add(action) }
            val ids = MiniPlayerActions.Action.entries.map { it.id }.toSet()
            fun customActions() = view.createAccessibilityNodeInfo().actionList
                .filter { it.id in ids }.map { it.id to it.label.toString() }

            controls.update(playing = false, previous = false, next = true, favorite = false)
            assertEquals(
                listOf(
                    R.id.mini_action_play_pause to context.getString(R.string.play),
                    R.id.mini_action_next to context.getString(R.string.next),
                    R.id.mini_action_favorite to context.getString(R.string.marks_favorite),
                ),
                customActions(),
            )
            assertTrue(view.performAccessibilityAction(R.id.mini_action_next, null))
            assertEquals(listOf(MiniPlayerActions.Action.NEXT), actions)
            assertEquals(0, opens)

            controls.update(playing = true, previous = true, next = false, favorite = true)
            controls.update(playing = true, previous = true, next = false, favorite = true)
            val updatedActions = customActions()
            assertEquals(3, updatedActions.size)
            assertEquals(
                mapOf(
                    R.id.mini_action_play_pause to context.getString(R.string.pause),
                    R.id.mini_action_previous to context.getString(R.string.previous),
                    R.id.mini_action_favorite to context.getString(R.string.marks_unfavorite),
                ),
                updatedActions.toMap(),
            )
            assertFalse(view.performAccessibilityAction(R.id.mini_action_next, null))
            assertTrue(view.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, null))
            assertEquals(1, opens)

            controls.update()
            assertTrue(customActions().isEmpty())
        }
    }
}
