package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.AudioFormats.Candidate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AudioFormatsTest {
    private fun c(itag: Int, mime: String, bitrate: Int, url: String? = "https://x/$itag", default: Boolean? = null, drc: Boolean = false) =
        Candidate(itag, mime, bitrate, url, default, drc)

    @Test
    fun picksHighestBitrateAudioOnly() {
        val list = listOf(c(18, "video/mp4", 500_000), c(140, "audio/mp4", 130_000), c(251, "audio/webm", 140_000), c(249, "audio/webm", 60_000))
        assertEquals(251, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun skipsFormatsWithoutUrl() {
        val list = listOf(c(251, "audio/webm", 140_000, url = null), c(140, "audio/mp4", 130_000))
        assertEquals(140, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun prefersTheOriginalTrackOverDubs() {
        val list = listOf(c(251, "audio/webm", 160_000, default = false), c(140, "audio/mp4", 130_000, default = true))
        assertEquals(140, AudioFormats.pick(list)?.itag)
    }

    @Test
    fun prefersPlainVolumeOverDrc() {
        val list = listOf(c(251, "audio/webm", 160_000, drc = true), c(250, "audio/webm", 80_000))
        assertEquals(250, AudioFormats.pick(list)?.itag)
        assertEquals(251, AudioFormats.pick(listOf(c(251, "audio/webm", 160_000, drc = true)))?.itag)
    }

    private fun track(itag: Int, bitrate: Int, language: String?, original: Boolean?, default: Boolean? = null) =
        Candidate(itag, "audio/webm", bitrate, "https://x/$itag", default, language = language, isOriginal = original)

    @Test
    fun followsTheDubbedAudioPreference() {
        val english = track(1, 130_000, "en-US", original = true, default = false)
        val portuguese = track(2, 120_000, "pt-BR", original = false, default = true)
        val spanish = track(3, 140_000, "es", original = false, default = false)
        val list = listOf(english, portuguese, spanish)
        assertEquals(2, AudioFormats.pick(list, AudioLanguage.DEFAULT)?.itag)
        assertEquals(1, AudioFormats.pick(list, AudioLanguage.ORIGINAL)?.itag)
        assertEquals(3, AudioFormats.pick(list, "es")?.itag)
        assertEquals(2, AudioFormats.pick(list, "pt")?.itag)
        // Sem dublagem no idioma pedido, o original.
        assertEquals(1, AudioFormats.pick(list, "ja")?.itag)
        // Uma preferência desconhecida vale como a padrão.
        assertEquals(2, AudioFormats.pick(list, "xx")?.itag)
    }

    @Test
    fun singleTrackVideosIgnoreThePreference() {
        val list = listOf(c(251, "audio/webm", 140_000), c(140, "audio/mp4", 130_000))
        assertEquals(251, AudioFormats.pick(list, "ja")?.itag)
        assertEquals(251, AudioFormats.pick(list, AudioLanguage.ORIGINAL)?.itag)
    }

    @Test
    fun readsTheTrackFromXtags() {
        assertEquals("en-US" to true, AudioLanguage.fromXtags("https://r1.googlevideo.com/videoplayback?itag=251&xtags=acont%3Doriginal%3Alang%3Den-US&x=1"))
        assertEquals("pt-BR" to false, AudioLanguage.fromXtags("https://r1.googlevideo.com/videoplayback?xtags=acont=dubbed-auto:lang=pt-BR"))
        assertEquals(null to null, AudioLanguage.fromXtags("https://r1.googlevideo.com/videoplayback?itag=251"))
        assertEquals(null to null, AudioLanguage.fromXtags(null))
    }

    @Test
    fun normalizesThePreference() {
        assertEquals("", AudioLanguage.normalize(null))
        assertEquals("original", AudioLanguage.normalize(" original "))
        assertEquals("ja", AudioLanguage.normalize("ja"))
        assertEquals("", AudioLanguage.normalize("pt-PT"))
    }

    @Test
    fun noAudioGivesNull() {
        assertNull(AudioFormats.pick(listOf(c(18, "video/mp4", 500_000))))
        assertNull(AudioFormats.pick(emptyList()))
    }
}
