package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class EqualizerCurvesTest {
    @Test
    fun interpolatesOnTheLogScale() {
        // A meio caminho, em escala logarítmica, entre 1 kHz (1 dB) e 3 kHz (1,5 dB) do clássico.
        val classical = EqualizerCurves.preset("classical")!!
        val middle = kotlin.math.sqrt(1000.0 * 3000.0)
        assertEquals(1.25, EqualizerCurves.interpolate(EqualizerCurves.WINDOWS_BANDS_HZ, classical.bandGainsDb, middle), 1e-9)
    }

    @Test
    fun endsKeepTheValueOfTheOuterBands() {
        val bass = EqualizerCurves.preset("fullbass")!!
        assertEquals(4.0, EqualizerCurves.interpolate(EqualizerCurves.WINDOWS_BANDS_HZ, bass.bandGainsDb, 20.0), 1e-9)
        assertEquals(-1.5, EqualizerCurves.interpolate(EqualizerCurves.WINDOWS_BANDS_HZ, bass.bandGainsDb, 20000.0), 1e-9)
    }

    @Test
    fun mapsAPresetOntoTheUsualFiveDeviceBands() {
        // As cinco bandas que a maioria dos aparelhos oferece.
        val centers = listOf(60.0, 230.0, 910.0, 3600.0, 14000.0)
        val rock = EqualizerCurves.preset("rock")!!
        val bands = EqualizerCurves.toDeviceBands(rock, centers, -1500, 1500)
        assertEquals(5, bands.size)
        // 60 Hz: 2 dB da curva menos 1,5 dB da pré-amplificação.
        assertEquals(50, bands[0])
        // 14 kHz: 1,5 dB da curva menos 1,5 dB.
        assertEquals(0, bands[4])
    }

    @Test
    fun staysInsideWhatTheDeviceAccepts() {
        val techno = EqualizerCurves.preset("techno")!!
        val bands = EqualizerCurves.toDeviceBands(techno, listOf(60.0, 12000.0), -100, 100)
        assertEquals(listOf(100, 100), bands)
    }

    @Test
    fun flatIsFlat() {
        val flat = EqualizerCurves.preset(EqualizerCurves.FLAT)!!
        assertEquals(listOf(0, 0, 0), EqualizerCurves.toDeviceBands(flat, listOf(100.0, 1000.0, 10000.0), -1500, 1500))
    }

    @Test
    fun customGainsRoundTrip() {
        val text = EqualizerCurves.encode(listOf(-150, 0, 200))
        assertEquals(listOf(-150, 0, 200), EqualizerCurves.decode(text, 3))
        assertNull(EqualizerCurves.decode(text, 5))
        assertNull(EqualizerCurves.decode(null, 3))
    }

    @Test
    fun customBandsFallBackToFlatWhenTheyDoNotFit() {
        val centers = listOf(100.0, 1000.0, 10000.0)
        assertEquals(listOf(-100, 0, 100), EqualizerCurves.bandsFor(EqualizerCurves.CUSTOM, "-300,0,100", centers, -100, 100))
        assertEquals(listOf(0, 0, 0), EqualizerCurves.bandsFor(EqualizerCurves.CUSTOM, "100,200", centers, -1500, 1500))
        assertEquals(listOf(0, 0, 0), EqualizerCurves.bandsFor("gone", null, centers, -1500, 1500))
    }
}
