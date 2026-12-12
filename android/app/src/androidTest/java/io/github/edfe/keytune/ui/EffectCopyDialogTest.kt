package io.github.edfe.keytune.ui

import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.CheckBox
import android.widget.SeekBar
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.ConversionPlan
import io.github.edfe.keytune.core.EffectCopyPlan
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.playback.MediaItems
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class EffectCopyDialogTest {
    @Test
    fun dialogListsEachActiveEffectCheckedAndKeepsOneChecked() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val file = File(activity.cacheDir, "effect-copy.wav")
                val input = ConversionInput(Uri.fromFile(file), file.name, ConversionPlan.Kind.AUDIO, null)
                val effects = EffectCopyPlan.Effects(pitchSemitones = 2, speed = 1.25f, normalization = true)
                EffectCopyDialog.show(
                    activity,
                    EffectCopyDialog.Job(input, effects, EffectCopyPlan.active(effects) - EffectCopyPlan.PITCH, "Song", null, null),
                )
                val dialog = activity.supportFragmentManager.fragments.filterIsInstance<EffectCopyDialog>().single()
                fun visible() = checkNotNull(dialog.requireDialog().window).decorView.visibleViews()
                val boxes = visible().filterIsInstance<CheckBox>().toList()
                // O tom é uma barra que começa no tom do player, não uma caixa.
                val pitch = visible().filterIsInstance<SeekBar>().single()
                assertEquals(activity.getString(R.string.pitch_title), pitch.contentDescription)
                assertEquals(2 - Shortcuts.PITCH_MIN, pitch.progress)
                assertEquals(PlayerStateText.pitchText(activity, 2), ViewCompat.getStateDescription(pitch))
                assertEquals(
                    listOf(
                        activity.getString(R.string.effect_copy_speed, PlayerStateText.speedText(1.25f)),
                        activity.getString(R.string.effect_copy_normalization),
                    ),
                    boxes.map { it.text.toString() },
                )
                assertTrue(boxes.all { it.isChecked })
                // O título da lista é um título para o TalkBack.
                val heading = visible().filterIsInstance<TextView>()
                    .single { it.text == activity.getText(R.string.effect_copy_effects) }
                assertTrue(ViewCompat.isAccessibilityHeading(heading))
                val buttons = visible().filterIsInstance<Button>().filter { it !is CheckBox }.map { it.text.toString() }.toList()
                assertTrue(buttons.any { it.startsWith(activity.getString(R.string.conversion_choose_folder)) })
                boxes.forEach { it.performClick() }
                pitch.progress = -Shortcuts.PITCH_MIN
                assertEquals(activity.getString(R.string.pitch_original), ViewCompat.getStateDescription(pitch))
                visible().filterIsInstance<Button>().single { it.text == activity.getText(R.string.effect_copy_save) }
                    .performClick()
                assertTrue(dialog.requireDialog().isShowing)
                assertEquals(false, EffectCopyRun.isRunning)
                assertEquals(
                    Shortcuts.Action.SAVE_EFFECT_COPY,
                    Shortcuts.find(Shortcuts.Chord(Shortcuts.Key.S, ctrl = true, alt = true), onPlayer = false),
                )
            }
        }
    }

    @Test
    fun webMediaDoesNotOpenTheDialog() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val web = MediaItems.fromLocation("https://example.invalid/stream.mp3", "Stream")
                EffectCopyFlow.open(activity, web)
                assertTrue(activity.supportFragmentManager.fragments.none { it is EffectCopyDialog })
            }
        }
    }

    private fun View.visibleViews(): Sequence<View> = when {
        visibility != View.VISIBLE -> emptySequence()
        this is ViewGroup -> sequenceOf(this) + (0 until childCount).asSequence().flatMap { getChildAt(it).visibleViews() }
        else -> sequenceOf(this)
    }
}
