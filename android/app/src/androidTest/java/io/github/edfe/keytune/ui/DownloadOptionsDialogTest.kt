package io.github.edfe.keytune.ui

import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.TextView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.DownloadFilename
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

    @Test
    fun originalNumberAndCustomPreviewAreEditableWithoutStartingADownload() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                DownloadOptionsDialog.show(
                    activity,
                    DownloadOptionsDialog.Job(
                        listOf(MediaDownloads.Request("A song", "Artist", videoId = "abcdefghijk",
                            playlistPosition = DownloadFilename.PlaylistPosition("Example", 7, 125))),
                        "Example",
                    ),
                )
                val fragment = dialog(activity)
                fun visible() = checkNotNull(fragment.requireDialog().window).decorView.visibleViews()
                fun checkbox(id: Int) = visible().filterIsInstance<CheckBox>().single { it.text == activity.getText(id) }
                val number = checkbox(R.string.download_filename_number_playlist)
                assertTrue(number.isChecked)
                assertTrue(visible().filterIsInstance<TextView>().any { it.text.contains("007 - Artist - A song") })
                checkbox(R.string.download_filename_custom).performClick()
                val field = visible().filterIsInstance<EditText>().single()
                val label = visible().filterIsInstance<TextView>().single {
                    it.text == activity.getText(R.string.download_filename_template)
                }
                assertEquals(field.id, label.labelFor)
                field.setText("{número} - {título}")
                assertTrue(visible().filterIsInstance<TextView>().any { it.text.contains("007 - A song") })
                number.performClick()
                assertFalse(visible().filterIsInstance<TextView>().any { it.text.contains("007 - A song") })
                field.setText("../{título}")
                visible().filterIsInstance<Button>().single { it.text == activity.getText(R.string.media_download) }
                    .performClick()
                assertTrue(fragment.requireDialog().isShowing)
                assertEquals(activity.getText(R.string.download_filename_invalid), field.error)
            }
        }
    }

    private fun dialog(activity: MainActivity): DownloadOptionsDialog = activity.supportFragmentManager.fragments
        .filterIsInstance<DownloadOptionsDialog>().single()

    private fun DownloadOptionsDialog.buttons() =
        checkNotNull(requireDialog().window).decorView.visibleButtons().map { it.text.toString() }.toList()

    private fun View.visibleButtons(): Sequence<Button> = visibleViews().filterIsInstance<Button>()

    private fun View.visibleViews(): Sequence<View> = when {
        visibility != View.VISIBLE -> emptySequence()
        this is ViewGroup -> sequenceOf(this) + (0 until childCount).asSequence().flatMap { getChildAt(it).visibleViews() }
        else -> sequenceOf(this)
    }
}
