package io.github.edfe.keytune.ui

import android.view.View
import androidx.recyclerview.widget.RecyclerView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeItem
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class KeyTubeRatingMenuTest {
    @Test
    fun videoAndSongExposeLikeDirectlyWithoutMovingPlaybackActions() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity -> activity.push(RatingFixtureScreen()) }
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            scenario.onActivity { activity ->
                val account = (activity.application as KeyTuneApp).keyTubeAccount
                // A sessão de teste só controla a visibilidade do menu; não faz pedidos ao YouTube.
                assumeTrue(account.accounts.isEmpty())
                val screen = activity.visibleFragment() as RatingFixtureScreen
                val list = screen.requireView().findViewById<RecyclerView>(R.id.list)
                val adapter = list.adapter as RowAdapter
                fun labels(vararg ids: Int) = ids.map { activity.getString(it) }
                val (like, otherRatings) = labels(R.string.yt_like, R.string.yt_rate)
                val playback = labels(R.string.play, R.string.play_next, R.string.add_to_queue)
                screen.renderFixture()
                assertEquals(2, adapter.rows.size)
                assertTrue(adapter.rows.none { row -> row.actions.any { it.label in listOf(like, otherRatings) } })

                assertTrue(account.saveSession("SAPISID=test; LOGIN_INFO=test"))
                try {
                    screen.renderFixture()
                    adapter.rows.forEachIndexed { position, row ->
                        assertEquals(playback, row.actions.take(playback.size).map { it.label })
                        val likePosition = row.actions.indexOfFirst { it.label == like }
                        val radioPosition = row.actions.indexOfFirst { it.label == activity.getString(R.string.yt_radio_start) }
                        val commentsPosition = row.actions.indexOfFirst { it.label == activity.getString(R.string.comments_open) }
                        assertTrue(radioPosition >= playback.size)
                        assertEquals(radioPosition + 1, likePosition)
                        assertTrue(likePosition < commentsPosition)
                        assertEquals(otherRatings, row.actions[likePosition + 1].label)
                        assertFalse(row.actions.any { it.label == activity.getString(R.string.yt_dislike) })

                        val holder = adapter.onCreateViewHolder(list, adapter.getItemViewType(position))
                        adapter.onBindViewHolder(holder, position)
                        val spokenActions = holder.itemView.createAccessibilityNodeInfo()
                            .actionList.mapNotNull { it.label?.toString() }
                        assertTrue(like in spokenActions)
                    }
                } finally {
                    account.signOut()
                }
            }
        }
    }

    class RatingFixtureScreen : KeyTubeScreen() {
        override val screenTitle: String get() = "KeyTube"

        override fun onViewCreated(view: View, savedInstanceState: android.os.Bundle?) {
            super.onViewCreated(view, savedInstanceState)
            renderFixture()
        }

        fun renderFixture() = showLoaded(
            listOf(
                KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = "Vídeo", videoId = "abcdefghijk"),
                KeyTubeItem(kind = KeyTubeItem.Kind.SONG, title = "Música", videoId = "lmnopqrstuv"),
            ),
            emptyText = "",
        )
    }
}
