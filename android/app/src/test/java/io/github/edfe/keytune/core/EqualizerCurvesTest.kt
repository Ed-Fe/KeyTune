package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EqualizerCurvesTest {
    @Test
    fun builtinPresetsFollowTheWindowsList() {
        val keys = EqualizerCurves.BUILTIN.map { it.key }
        assertEquals("flat", keys.first())
        assertEquals(25, keys.size)
        assertTrue(keys.containsAll(listOf("fmradio", "fmradiowarm", "amradio", "telephone", "vinyl", "neighborparty", "carsound")))
        assertFalse("8bit" in keys)
        EqualizerCurves.BUILTIN.forEach { assertEquals(10, it.bandGainsDb.size) }
    }

    @Test
    fun flatChangesNothing() {
        val flat = EqualizerCurves.builtinPreset(EqualizerCurves.FLAT)!!
        listOf(30.0, 250.0, 1000.0, 8000.0, 18000.0).forEach { assertEquals(0.0, EqualizerCurves.responseDb(flat, it), 1e-9) }
    }

    @Test
    fun aSingleBandPeaksAtItsCenter() {
        val gains = MutableList(10) { 0.0 }.also { it[4] = 6.0 }
        val preset = EqualizerCurves.Preset("custom:x", null, "x", 3.0, gains)
        // A pré-amplificação desce a metade do maior reforço: +3 vira −3.
        assertEquals(-3.0, EqualizerCurves.safePreampDb(3.0, gains), 1e-9)
        assertEquals(3.0, EqualizerCurves.responseDb(preset, 1000.0), 0.05)
        assertEquals(-3.0, EqualizerCurves.responseDb(preset, 30.0), 0.2)
    }

    @Test
    fun bandWidthsMatchTheWindowsMath() {
        assertEquals(1.001, EqualizerCurves.bandWidthOctaves(0), 1e-3)
        assertEquals(0.5, EqualizerCurves.bandWidthOctaves(9), 0.4)
        assertTrue((0 until 10).all { EqualizerCurves.bandWidthOctaves(it) >= 0.25 })
    }

    @Test
    fun telephoneCutsOutsideTheLine() {
        val phone = EqualizerCurves.builtinPreset("telephone")!!
        val voice = EqualizerCurves.responseDb(phone, 1000.0)
        assertTrue(EqualizerCurves.responseDb(phone, 60.0) < voice - 30)
        assertTrue(EqualizerCurves.responseDb(phone, 12000.0) < voice - 30)
    }

    @Test
    fun highPassIsThreeDecibelsDownAtTheCutoff() {
        val vinyl = EqualizerCurves.builtinPreset("vinyl")!!
        val withoutFilters = vinyl.copy(filters = emptyList())
        val drop = EqualizerCurves.responseDb(vinyl, 40.0) - EqualizerCurves.responseDb(withoutFilters, 40.0)
        assertEquals(-3.0, drop, 0.2)
    }

    @Test
    fun deviceLevelsStayInsideTheDeviceRange() {
        val techno = EqualizerCurves.builtinPreset("techno")!!
        val levels = EqualizerCurves.deviceLevels(techno, listOf(60.0, 230.0, 910.0, 3600.0, 14000.0), -150, 150)
        assertEquals(5, levels.size)
        assertTrue(levels.all { it in -150..150 })
    }

    @Test
    fun dynamicsBandsCoverTheHearingRange() {
        val cutoffs = EqualizerCurves.DYNAMICS_CUTOFFS_HZ
        assertEquals(30, cutoffs.size)
        assertEquals(25.2, cutoffs.first(), 0.1)
        assertEquals(20480.0, cutoffs.last(), 1.0)
        val rock = EqualizerCurves.builtinPreset("rock")!!
        assertEquals(30, EqualizerCurves.dynamicsGainsDb(rock).size)
    }

    @Test
    fun idsAndGainsAreNormalizedLikeWindows() {
        assertEquals("builtin:flat", EqualizerCurves.normalizeId("flat"))
        assertEquals("builtin:flat", EqualizerCurves.normalizeId(null))
        assertEquals("custom:abc", EqualizerCurves.normalizeId("custom:abc"))
        assertEquals(12.0, EqualizerCurves.clampGain(20.0), 1e-9)
        assertEquals(-1.3, EqualizerCurves.clampGain(-1.26), 1e-9)
        assertEquals(0.0, EqualizerCurves.clampGain(Double.NaN), 1e-9)
        assertEquals(listOf(1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), EqualizerCurves.normalizeGains(listOf(1.0)))
    }

    @Test
    fun compressorValuesComeFromFfmpeg() {
        val light = AudioDynamics.compressor(AudioDynamics.COMPRESSOR_LIGHT)!!
        assertEquals(-15.0, light.thresholdDb, 0.05)
        assertEquals(4.08, light.makeupDb, 0.01)
        assertEquals(null, AudioDynamics.compressor("off"))
        assertEquals("off", AudioDynamics.normalizeCompressorMode("loud"))
    }
}
