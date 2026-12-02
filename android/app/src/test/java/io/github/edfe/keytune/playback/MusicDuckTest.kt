package io.github.edfe.keytune.playback

import io.github.edfe.keytune.core.DuckCurve
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MusicDuckTest {
    @Test
    fun lowersAndRestoresGraduallyOnlyWhenNobodyIsSpeaking() {
        val service = Any()
        val preview = Any()
        MusicDuck.restore(service, immediate = true)
        MusicDuck.restore(preview, immediate = true)
        val start = MusicDuck.command.serial

        MusicDuck.lower(service)
        val lowering = MusicDuck.command
        assertEquals(start + 1, lowering.serial)
        assertEquals(DuckCurve.DUCK_GAIN, lowering.target, 0f)
        assertEquals(DuckCurve.LOWER_MS, lowering.durationMs)
        // Partiu do volume cheio, sem pular.
        assertEquals(1f, lowering.from, 0f)

        // Um segundo locutor falando junto não reinicia a rampa.
        MusicDuck.lower(preview)
        assertEquals(lowering.serial, MusicDuck.command.serial)
        // Enquanto um deles ainda fala, a música fica baixa.
        MusicDuck.restore(preview)
        assertEquals(lowering.serial, MusicDuck.command.serial)

        MusicDuck.restore(service)
        val restoring = MusicDuck.command
        assertEquals(1f, restoring.target, 0f)
        assertEquals(DuckCurve.RESTORE_MS, restoring.durationMs)
        // A volta parte de onde a descida estava, entre o cheio e o nível do locutor.
        assertTrue(restoring.from <= 1f && restoring.from >= DuckCurve.DUCK_GAIN)

        // Uma faixa nova sem crossfade: o volume cheio de uma vez.
        MusicDuck.restore(service, immediate = true)
        assertEquals(0L, MusicDuck.command.durationMs)
        assertEquals(1f, MusicDuck.command.levelAt(System.nanoTime()), 0f)
    }

    @Test
    fun aPlayerStartingMidRampJoinsAtTheCurrentLevel() {
        val command = MusicDuck.Command(serial = 1, from = 1f, target = 0.2f, durationMs = 1_000, startedAtNanos = 0)
        assertEquals(0.6f, command.levelAt(500_000_000), 1e-6f)
        assertEquals(500L, command.remainingMs(500_000_000))
        assertEquals(0L, command.remainingMs(5_000_000_000))
    }
}
