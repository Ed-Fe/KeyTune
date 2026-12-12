package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.EffectCopyPlan.Effects
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EffectCopyTextTest {
    private val all = EffectCopyPlan.IDS.toSet()
    private val rock = EqualizerCurves.builtinPreset("rock")!!

    private fun text(effects: Effects, selected: Set<String> = all) = EffectCopyText.suffixText(
        EffectCopyText.suffix(effects, EffectCopyPlan.applied(effects, selected, replayGainDb = null)),
        pitch = { "tom $it" },
        speed = { speed -> speed.toString().replace('.', ',') + "x" },
        others = "efeitos",
    )

    @Test
    fun signedPitch() {
        assertEquals("+2", EffectCopyText.signed(2))
        assertEquals("-1", EffectCopyText.signed(-1))
        assertEquals("+12", EffectCopyText.signed(12))
    }

    @Test
    fun pitchAndSpeedAreSpelledOut() {
        assertEquals("tom +2, 1,25x", text(Effects(pitchSemitones = 2, speed = 1.25f)))
        assertEquals("tom -3", text(Effects(pitchSemitones = -3)))
        assertEquals("1,25x", text(Effects(speed = 1.25f)))
    }

    @Test
    fun otherEffectsBecomeOneWord() {
        assertEquals("tom +2, efeitos", text(Effects(pitchSemitones = 2, equalizer = rock, normalization = true)))
        assertEquals("efeitos", text(Effects(specialEffect = AudioEffects.EIGHT_D)))
        assertEquals(
            "tom +1, 1,5x, efeitos",
            text(Effects(pitchSemitones = 1, speed = 1.5f, compressorMode = AudioDynamics.COMPRESSOR_LIGHT)),
        )
    }

    @Test
    fun onlySelectedActiveEffectsCount() {
        val effects = Effects(pitchSemitones = 2, speed = 1.25f, normalization = true)
        assertEquals("1,25x", text(effects, setOf(EffectCopyPlan.SPEED)))
        assertEquals("efeitos", text(effects, setOf(EffectCopyPlan.NORMALIZATION)))
        // Um efeito marcado mas desligado (o compressor) não entra.
        assertEquals("tom +2", text(effects, setOf(EffectCopyPlan.PITCH, EffectCopyPlan.COMPRESSOR)))
        assertTrue(EffectCopyText.suffix(effects, emptySet()).isEmpty)
        assertEquals("", text(Effects()))
    }

    @Test
    fun replayGainCountsOnlyWhenItIsApplied() {
        val effects = Effects(pitchSemitones = 2, replayGainMode = AudioDynamics.REPLAYGAIN_TRACK, replayGainTagged = true)
        // Um arquivo sem as tags: o ReplayGain não muda nada e não vira "efeitos".
        assertEquals("tom +2", text(effects))
        assertEquals("tom +2", text(effects.copy(replayGainTagged = false)))
        val applied = EffectCopyPlan.applied(effects, all, replayGainDb = -3.0)
        assertEquals(
            "tom +2, efeitos",
            EffectCopyText.suffixText(EffectCopyText.suffix(effects, applied), { "tom $it" }, { "${it}x" }, "efeitos"),
        )
    }

    @Test
    fun titleKeepsTheSourceTitle() {
        assertEquals("Song (tom +2, efeitos)", EffectCopyText.title(" Song ", "tom +2, efeitos"))
        assertNull(EffectCopyText.title(null, "efeitos"))
        assertNull(EffectCopyText.title("  ", "efeitos"))
        assertNull(EffectCopyText.title("Song", ""))
    }
}
