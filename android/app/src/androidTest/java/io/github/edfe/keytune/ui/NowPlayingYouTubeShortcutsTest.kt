package io.github.edfe.keytune.ui

import android.view.View
import android.view.ViewGroup
import android.widget.Button
import androidx.core.view.children
import androidx.core.view.isVisible
import androidx.media3.common.MediaItem
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.edfe.keytune.R
import io.github.edfe.keytune.databinding.FragmentNowPlayingBinding
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.playback.MediaItems
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NowPlayingYouTubeShortcutsTest {
    @Test
    fun buttonsFollowPlaybackBeforeQueueAndOnlyLikeRequiresAnAccount() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val binding = FragmentNowPlayingBinding.inflate(activity.layoutInflater)
                val strip = binding.youTubeShortcuts
                val panel = strip.parent as ViewGroup
                assertTrue(panel.indexOfChild(binding.next.parent as View) < panel.indexOfChild(strip))
                assertTrue(panel.indexOfChild(strip) < panel.indexOfChild(binding.queue))

                fun visibleButtons(): List<Button> = if (!strip.isVisible) emptyList() else strip.children
                    .flatMap { (it as ViewGroup).children }
                    .filter { it.isVisible }.map { it as Button }.toList()

                val video = checkNotNull(
                    MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = "Vídeo", videoId = "abcdefghijk")),
                )
                val song = checkNotNull(
                    MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.SONG, title = "Música", videoId = "lmnopqrstuv")),
                )
                val local = MediaItem.fromUri("content://library/track.mp3")
                val publicButtons = listOf(R.id.nowYouTubeComments, R.id.nowYouTubeDescription, R.id.nowYouTubeShare)
                for (item in listOf(video, song)) {
                    binding.updateYouTubeShortcuts(item, signedIn = true)
                    assertEquals(listOf(R.id.nowYouTubeLike) + publicButtons, visibleButtons().map { it.id })
                    assertEquals(
                        activity.getString(R.string.yt_like),
                        binding.nowYouTubeLike.createAccessibilityNodeInfo().contentDescription.toString(),
                    )
                    // Os botões nativos fornecem o rótulo por texto; sem layout, o nó pode não ter texto.
                    assertTrue(visibleButtons().all { it.isFocusable && it.isClickable })
                    assertEquals(
                        listOf(R.string.comments_open, R.string.episode_description, R.string.link_share)
                            .map { activity.getString(it) },
                        visibleButtons().drop(1).map { it.text.toString() },
                    )
                    binding.updateYouTubeShortcuts(item, signedIn = false)
                    assertEquals(publicButtons, visibleButtons().map { it.id })
                }
                binding.updateYouTubeShortcuts(local, signedIn = true)
                assertFalse(strip.isVisible)
                binding.updateYouTubeShortcuts(null, signedIn = true)
                assertFalse(strip.isVisible)
            }
        }
    }
}
