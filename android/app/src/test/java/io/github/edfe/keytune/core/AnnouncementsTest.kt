package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AnnouncementsTest {
    @Test
    fun generalFollowsOnlyTheMasterSwitch() {
        val all = AnnounceKind.CATEGORIES.map { it.key }.toSet()
        assertTrue(Announcements.shouldSpeak(AnnounceKind.GENERAL, true, all))
        assertFalse(Announcements.shouldSpeak(AnnounceKind.GENERAL, false, emptySet()))
    }

    @Test
    fun categoryCanBeSilenced() {
        val disabled = setOf("chapters", "timer")
        assertFalse(Announcements.shouldSpeak(AnnounceKind.CHAPTER, true, disabled))
        assertFalse(Announcements.shouldSpeak(AnnounceKind.TIMER, true, disabled))
        assertTrue(Announcements.shouldSpeak(AnnounceKind.ERRORS, true, disabled))
        assertFalse(Announcements.shouldSpeak(AnnounceKind.ERRORS, false, emptySet()))
    }

    @Test
    fun keysRoundTripAndUnknownIsGeneral() {
        for (kind in AnnounceKind.CATEGORIES) assertEquals(kind, AnnounceKind.fromKey(kind.key))
        assertEquals(AnnounceKind.GENERAL, AnnounceKind.fromKey("navigation"))
        assertEquals(AnnounceKind.GENERAL, AnnounceKind.fromKey(null))
        assertEquals(AnnounceKind.GENERAL, AnnounceKind.fromKey(""))
        assertFalse(AnnounceKind.GENERAL in AnnounceKind.CATEGORIES)
    }

    @Test
    fun normalizeDisabledKeepsKnownCategories() {
        assertEquals(setOf("timer"), Announcements.normalizeDisabled(listOf("timer", "timer", "", "bogus")))
        assertEquals(emptySet<String>(), Announcements.normalizeDisabled(null))
    }

    @Test
    fun cuesFilterAndGain() {
        assertTrue(CueRules.shouldPlay(Cue.LIKE, true, emptySet()))
        assertFalse(CueRules.shouldPlay(Cue.LIKE, true, setOf("like")))
        assertFalse(CueRules.shouldPlay(Cue.LIKE, false, emptySet()))
        assertEquals(1f, CueRules.gain(100), 0.0001f)
        assertEquals(0.36f, CueRules.gain(Cue.DEFAULT_VOLUME), 0.0001f)
        assertEquals(0f, CueRules.gain(-5), 0.0001f)
        assertEquals(Cue.SEGMENT_SKIPPED, Cue.fromKey("segment_skipped"))
        assertNull(Cue.fromKey("welcome"))
        assertEquals(setOf("like"), CueRules.normalizeDisabled(listOf("like", "welcome")))
    }
}

class AnnouncerPhrasesTest {
    private val withArtist = listOf(
        "Você está ouvindo %1\$s, de %2\$s, na KeyTune FM.",
        "%2\$s apresenta %1\$s, na KeyTune FM.",
    )
    private val titleOnly = listOf("Você está ouvindo %1\$s, na KeyTune FM.", "Na KeyTune FM: %1\$s.")

    @Test
    fun splitsArtistAndTitle() {
        assertEquals(AnnouncedTrack("Faixa", "Artista"), AnnouncerPhrases.splitArtistAndTitle("Artista - Faixa"))
        assertEquals(AnnouncedTrack("Song Name", "The Band"), AnnouncerPhrases.splitArtistAndTitle("  The   Band — Song   Name "))
        assertEquals(AnnouncedTrack("B - C", "A"), AnnouncerPhrases.splitArtistAndTitle("A – B - C"))
        assertEquals(AnnouncedTrack("Sem-traço", ""), AnnouncerPhrases.splitArtistAndTitle("Sem-traço"))
        assertEquals(AnnouncedTrack("- Faixa", ""), AnnouncerPhrases.splitArtistAndTitle(" - Faixa"))
    }

    @Test
    fun trackPrefersTagsThenSplitsTheName() {
        assertEquals(AnnouncedTrack("Faixa", "Artista"), AnnouncerPhrases.trackOf("Faixa", "Artista", "x"))
        assertEquals(AnnouncedTrack("Faixa", "Artista"), AnnouncerPhrases.trackOf("Artista - Faixa", null, null))
        assertEquals(AnnouncedTrack("Faixa", "Artista"), AnnouncerPhrases.trackOf("", "", "Artista - Faixa"))
        assertEquals(AnnouncedTrack("Rádio", ""), AnnouncerPhrases.trackOf(null, null, "Rádio"))
        assertNull(AnnouncerPhrases.trackOf(" ", null, ""))
    }

    @Test
    fun phrasesRotateLikeWindows() {
        val track = AnnouncedTrack("Faixa", "Artista")
        assertEquals("Você está ouvindo Faixa, de Artista, na KeyTune FM.", AnnouncerPhrases.text(track, 0, withArtist, titleOnly))
        assertEquals("Artista apresenta Faixa, na KeyTune FM.", AnnouncerPhrases.text(track, 1, withArtist, titleOnly))
        assertEquals("Você está ouvindo Faixa, de Artista, na KeyTune FM.", AnnouncerPhrases.text(track, 2, withArtist, titleOnly))
        assertEquals("Na KeyTune FM: Faixa.", AnnouncerPhrases.text(AnnouncedTrack("Faixa", ""), 1, withArtist, titleOnly))
        assertEquals("", AnnouncerPhrases.text(AnnouncedTrack("", ""), 0, withArtist, titleOnly))
    }

    @Test
    fun rateAndVolume() {
        assertEquals(1f, AnnouncerPhrases.speechRate(0), 0.0001f)
        assertEquals(2f, AnnouncerPhrases.speechRate(10), 0.0001f)
        assertEquals(0.5f, AnnouncerPhrases.speechRate(-40), 0.0001f)
        assertEquals(0.8f, AnnouncerPhrases.speechVolume(AnnouncerPhrases.DEFAULT_VOLUME), 0.0001f)
        assertEquals(0.1f, AnnouncerPhrases.speechVolume(0), 0.0001f)
    }
}
