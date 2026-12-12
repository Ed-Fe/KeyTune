package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.core.Shortcuts.Action
import io.github.edfe.keytune.core.Shortcuts.Key

/**
 * A lista dos atalhos de teclado físico, a ajuda rápida do `F1` do Windows: a tecla e o que
 * ela faz, primeiro as que valem no player e depois as de qualquer tela. Tocar numa linha
 * faz a ação, para quem quer experimentar sem o teclado.
 */
class ShortcutsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.shortcuts_title)

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        setHeading(getString(R.string.shortcuts_heading))
        val (player, anywhere) = Shortcuts.ALL.partition { it.chord.playerOnly }
        val rows = mutableListOf<Row>()
        rows += Row(id = "player_heading", title = getString(R.string.shortcuts_on_player), heading = true)
        player.forEach { rows += row(it) }
        rows += Row(id = "anywhere_heading", title = getString(R.string.shortcuts_anywhere), heading = true)
        anywhere.forEach { rows += row(it) }
        showRows(rows, "")
    }

    private fun row(shortcut: Shortcuts.Shortcut) = Row(
        id = shortcut.action.name,
        title = chordName(requireContext(), shortcut.chord),
        detail = actionName(requireContext(), shortcut.action),
        clickLabel = getString(R.string.shortcuts_try),
        onClick = { main.shortcuts.run(shortcut.action) },
    )

    companion object {
        fun chordName(context: Context, chord: Shortcuts.Chord): String {
            val parts = mutableListOf<String>()
            if (chord.ctrl) parts += "Ctrl"
            if (chord.alt) parts += "Alt"
            if (chord.shift) parts += "Shift"
            parts += keyName(context, chord.key)
            return parts.joinToString("+")
        }

        private fun keyName(context: Context, key: Key): String = when (key) {
            Key.SPACE -> context.getString(R.string.key_space)
            Key.LEFT -> context.getString(R.string.key_left)
            Key.RIGHT -> context.getString(R.string.key_right)
            Key.UP -> context.getString(R.string.key_up)
            Key.DOWN -> context.getString(R.string.key_down)
            Key.HOME -> "Home"
            Key.END -> "End"
            Key.PAGE_UP -> "Page Up"
            Key.PAGE_DOWN -> "Page Down"
            Key.PERIOD -> "."
            Key.COMMA -> ","
            Key.LEFT_BRACKET -> "["
            Key.RIGHT_BRACKET -> "]"
            Key.BACKSLASH -> "\\"
            Key.F1 -> "F1"
            Key.F3 -> "F3"
            Key.DIGIT_0 -> "0"
            Key.DIGIT_1 -> "1"
            Key.DIGIT_2 -> "2"
            Key.DIGIT_3 -> "3"
            Key.DIGIT_4 -> "4"
            Key.DIGIT_5 -> "5"
            else -> key.name
        }

        fun actionName(context: Context, action: Action): String {
            Shortcuts.ratingOf(action)?.let { stars ->
                return context.getString(R.string.shortcut_rate, LibraryMarkActions.ratingText(context, stars))
            }
            return actionText(context, action)
        }

        private fun actionText(context: Context, action: Action): String = context.getString(
            when (action) {
                Action.PLAY_PAUSE -> R.string.shortcut_play_pause
                Action.SEEK_BACK -> R.string.shortcut_seek_back
                Action.SEEK_FORWARD -> R.string.shortcut_seek_forward
                Action.SEEK_BACK_MINUTE -> R.string.shortcut_seek_back_minute
                Action.SEEK_FORWARD_MINUTE -> R.string.shortcut_seek_forward_minute
                Action.VOLUME_UP -> R.string.shortcut_volume_up
                Action.VOLUME_DOWN -> R.string.shortcut_volume_down
                Action.GO_START -> R.string.shortcut_go_start
                Action.GO_END -> R.string.shortcut_go_end
                Action.CHAPTER_PREVIOUS -> R.string.chapter_previous
                Action.CHAPTER_NEXT -> R.string.chapter_next
                Action.CHAPTER_LIST -> R.string.shortcut_chapter_list
                Action.BOOKMARK_ADD -> R.string.bookmark_new_here
                Action.BOOKMARK_PREVIOUS -> R.string.bookmark_previous
                Action.BOOKMARK_NEXT -> R.string.bookmark_next
                Action.BOOKMARK_LIST -> R.string.shortcut_bookmark_list
                Action.AB_PRESS -> R.string.shortcut_ab_press
                Action.AB_BOOKMARKS -> R.string.ab_between_bookmarks
                Action.STOP -> R.string.shortcut_stop
                Action.TRACK_PREVIOUS -> R.string.shortcut_track_previous
                Action.TRACK_NEXT -> R.string.shortcut_track_next
                Action.SHUFFLE -> R.string.shortcut_shuffle
                Action.REPEAT -> R.string.shortcut_repeat
                Action.SPEED_UP -> R.string.shortcut_speed_up
                Action.SPEED_DOWN -> R.string.shortcut_speed_down
                Action.SPEED_RESET -> R.string.shortcut_speed_reset
                Action.PITCH_UP -> R.string.shortcut_pitch_up
                Action.PITCH_DOWN -> R.string.shortcut_pitch_down
                Action.PITCH_RESET -> R.string.shortcut_pitch_reset
                Action.ANNOUNCE_TIME -> R.string.shortcut_announce_time
                Action.ANNOUNCE_VOLUME -> R.string.shortcut_announce_volume
                Action.ANNOUNCE_STATUS -> R.string.shortcut_announce_status
                Action.QUEUE -> R.string.shortcut_queue
                Action.SLEEP_TIMER -> R.string.shortcut_sleep_timer
                Action.EQUALIZER -> R.string.shortcut_equalizer
                Action.KEYTUBE -> R.string.shortcut_keytube
                Action.RADIOS -> R.string.shortcut_radios
                Action.PODCASTS -> R.string.shortcut_podcasts
                Action.PREFERENCES -> R.string.shortcut_preferences
                Action.TRACK_INFO -> R.string.track_info
                Action.HELP -> R.string.shortcut_help
                Action.FAVORITE -> R.string.shortcut_favorite
                Action.HISTORY -> R.string.smart_history
                Action.CONTINUE_LISTENING -> R.string.smart_continue
                Action.KEYTUBE_RADIO -> R.string.yt_radio_start
                Action.DOWNLOAD -> R.string.shortcut_download
                Action.CONVERT -> R.string.conversion_title
                Action.SAVE_EFFECT_COPY -> R.string.effect_copy_title
                Action.RELATED_AUTOPLAY -> R.string.shortcut_related_autoplay
                Action.READ_SUBTITLES -> R.string.prefs_read_subtitles
                Action.FIND -> R.string.shortcut_find
                Action.FIND_NEXT -> R.string.shortcut_find_next
                Action.FIND_PREVIOUS -> R.string.shortcut_find_previous
                Action.SPONSORBLOCK_SKIP -> R.string.shortcut_sb_skip
                Action.SPONSORBLOCK_UNDO -> R.string.shortcut_sb_undo
                Action.SPONSORBLOCK_MARK_START -> R.string.shortcut_sb_mark_start
                Action.SPONSORBLOCK_SUBMIT -> R.string.shortcut_sb_submit
                Action.SPONSORBLOCK_VOTE_UP -> R.string.shortcut_sb_vote_up
                Action.SPONSORBLOCK_VOTE_DOWN -> R.string.shortcut_sb_vote_down
                Action.RATE_0, Action.RATE_1, Action.RATE_2, Action.RATE_3, Action.RATE_4, Action.RATE_5 -> R.string.marks_rate
                Action.YT_LIKE -> R.string.shortcut_yt_like
                Action.YT_DISLIKE -> R.string.shortcut_yt_dislike
                Action.YT_ADD_TO_PLAYLIST -> R.string.yt_add_to_playlist
                Action.COMMENTS -> R.string.shortcut_comments
                Action.LYRICS -> R.string.shortcut_lyrics
                Action.EDIT_TAGS -> R.string.shortcut_edit_tags
                Action.COPY_LINK -> R.string.shortcut_copy_link
                Action.EQ_PRESET_NEXT -> R.string.shortcut_eq_next
                Action.EQ_PRESET_PREVIOUS -> R.string.shortcut_eq_previous
                Action.LIBRARY_SEARCH -> R.string.shortcut_library_search
                Action.TOGGLE_VIDEO -> R.string.shortcut_toggle_video
            },
        )
    }
}
