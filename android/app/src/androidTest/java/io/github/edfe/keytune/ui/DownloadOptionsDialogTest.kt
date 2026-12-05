package io.github.edfe.keytune.ui

import android.view.View
import android.view.ViewGroup
import android.widget.Button
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.edfe.keytune.R
import io.github.edfe.keytune.download.MediaDownloads
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DownloadOptionsDialogTest {
    @Test
    fun singleKeyTubeDownloadOpensOptionsAndSurvivesActivityRecreation() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                DownloadActions.request(activity, MediaDownloads.Request("A song", "", videoId = "abcdefghijk"))
                val buttons = dialog(activity).buttons()
                assertTrue(buttons.any { it.startsWith(activity.getString(R.string.download_options_kind)) })
                assertTrue(buttons.any { it.startsWith(activity.getString(R.string.download_options_choose_folder)) })
                assertTrue(buttons.contains(activity.getString(R.string.media_download)))
            }
            scenario.recreate()
            scenario.onActivity { activity ->
                assertTrue(dialog(activity).buttons().any { it.startsWith(activity.getString(R.string.download_options_kind)) })
            }
        }
    }

    @Test
    fun directPodcastDoesNotOfferVideoEvenInMixedBatch() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                DownloadOptionsDialog.show(
                    activity,
                    DownloadOptionsDialog.Job(
                        listOf(
                            MediaDownloads.Request("A song", "", videoId = "abcdefghijk"),
                            MediaDownloads.Request("An episode", "", url = "https://example.invalid/episode.mp3", mime = "audio/mpeg"),
                        ),
                        "Example",
                    ),
                )
                val buttons = dialog(activity).buttons()
                assertFalse(buttons.any { it.startsWith(activity.getString(R.string.download_options_kind)) })
                assertFalse(buttons.any { it.startsWith(activity.getString(R.string.conversion_resolution)) })
                assertEquals(1, buttons.count { it.startsWith(activity.getString(R.string.conversion_quality)) })
            }
        }
    }

    private fun dialog(activity: MainActivity): DownloadOptionsDialog = activity.supportFragmentManager.fragments
        .filterIsInstance<DownloadOptionsDialog>().single()

    private fun DownloadOptionsDialog.buttons() =
        checkNotNull(requireDialog().window).decorView.visibleButtons().map { it.text.toString() }.toList()

    private fun View.visibleButtons(): Sequence<Button> = when {
        visibility != View.VISIBLE -> emptySequence()
        this is Button -> sequenceOf(this)
        this is ViewGroup -> (0 until childCount).asSequence().flatMap { getChildAt(it).visibleButtons() }
        else -> emptySequence()
    }
}
