package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class StartScreensTest {
    @Test
    fun unknownChoiceOpensTheLibrary() {
        assertEquals(StartScreens.LIBRARY, StartScreens.normalize(null))
        assertEquals(StartScreens.LIBRARY, StartScreens.normalize("player"))
        assertEquals(StartScreens.KEYTUBE, StartScreens.normalize("keytube"))
    }

    @Test
    fun fixedChoicesIgnoreTheLastTab() {
        assertEquals(StartScreens.RADIOS, StartScreens.resolve(StartScreens.RADIOS, StartScreens.PODCASTS))
        assertEquals(StartScreens.KEYTUBE, StartScreens.resolve(StartScreens.KEYTUBE, StartScreens.PLAYLISTS))
    }

    @Test
    fun lastTabOpensTheSavedTab() {
        assertEquals(StartScreens.PODCASTS, StartScreens.resolve(StartScreens.LAST, StartScreens.PODCASTS))
        // Sem aba guardada, ou com algo que não é aba de baixo, abre a Biblioteca.
        assertEquals(StartScreens.LIBRARY, StartScreens.resolve(StartScreens.LAST, null))
        assertEquals(StartScreens.LIBRARY, StartScreens.resolve(StartScreens.LAST, StartScreens.KEYTUBE))
    }
}
