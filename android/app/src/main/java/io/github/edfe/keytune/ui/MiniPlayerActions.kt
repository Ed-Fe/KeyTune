package io.github.edfe.keytune.ui

import android.view.View
import androidx.annotation.IdRes
import androidx.annotation.StringRes
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat.AccessibilityActionCompat
import io.github.edfe.keytune.R

/** Alternate actions on the title button; its normal click still opens the full player. */
internal class MiniPlayerActions(
    private val title: View,
    private val perform: (Action) -> Boolean,
) {
    enum class Action(@IdRes val id: Int) {
        PLAY_PAUSE(R.id.mini_action_play_pause),
        PREVIOUS(R.id.mini_action_previous),
        NEXT(R.id.mini_action_next),
        FAVORITE(R.id.mini_action_favorite),
    }

    private var labels = emptyMap<Action, Int>()

    /** Null playback/favorite states mean the corresponding command is not available. */
    fun update(playing: Boolean? = null, previous: Boolean = false, next: Boolean = false, favorite: Boolean? = null) {
        val nextLabels = buildMap {
            playing?.let { put(Action.PLAY_PAUSE, if (it) R.string.pause else R.string.play) }
            if (previous) put(Action.PREVIOUS, R.string.previous)
            if (next) put(Action.NEXT, R.string.next)
            favorite?.let { put(Action.FAVORITE, if (it) R.string.marks_unfavorite else R.string.marks_favorite) }
        }
        Action.entries.forEach { action ->
            val label: Int? = nextLabels[action]
            if (label == labels[action]) return@forEach
            if (label == null) {
                ViewCompat.removeAccessibilityAction(title, action.id)
            } else {
                replace(action, label)
            }
        }
        labels = nextLabels
    }

    private fun replace(action: Action, @StringRes label: Int) {
        val text = title.context.getString(label)
        ViewCompat.replaceAccessibilityAction(title, AccessibilityActionCompat(action.id, text), text) { _, _ ->
            perform(action)
        }
    }
}
