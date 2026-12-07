package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.ConversionPlan.Kind
import io.github.edfe.keytune.core.ConversionPlan.Mode
import io.github.edfe.keytune.core.ConversionPlan.Options
import io.github.edfe.keytune.core.ConversionPlan.Stream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ConversionPlanTest {
    private val source = "/private/cache/áudio original.m4a"
    private val output = "/private/cache/arquivo novo.mp3"
    private val audio = Stream(2, "audio", "aac")
    private val cover = Stream(5, "video", "png", attachedPicture = true)
    private val movie = Stream(3, "video", "hevc")
    private val subtitles = Stream(4, "subtitle", "ass")

    @Test
    fun matchesWindowsModeFormatsAndValues() {
        assertEquals(listOf(Mode.AUDIO_TO_VIDEO, Mode.AUDIO_TO_AUDIO), ConversionPlan.modes(Kind.AUDIO))
        assertEquals(listOf(Mode.VIDEO_TO_AUDIO, Mode.VIDEO_TO_VIDEO), ConversionPlan.modes(Kind.VIDEO))
        val audioFormats = listOf("mp3", "m4a", "ogg", "opus", "flac", "wav")
        assertEquals(audioFormats, ConversionPlan.formats(Mode.AUDIO_TO_AUDIO))
        assertEquals(audioFormats, ConversionPlan.formats(Mode.VIDEO_TO_AUDIO))
        assertEquals(listOf("mp4", "mkv", "webm"), ConversionPlan.formats(Mode.AUDIO_TO_VIDEO))
        assertEquals(listOf("mp4", "mkv", "webm", "avi", "mov"), ConversionPlan.formats(Mode.VIDEO_TO_VIDEO))
        assertEquals(listOf(128, 192, 256, 320), ConversionPlan.AUDIO_BITRATES)
        assertEquals(listOf(0, 44100, 48000), ConversionPlan.SAMPLE_RATES)
        assertEquals(listOf(1080, 720, 480), ConversionPlan.VIDEO_HEIGHTS)
    }

    @Test
    fun hasNoModeForPlaylistsOrHttpAndUsesMimeForDocumentFiles() {
        assertNull(ConversionPlan.kind("playlist.m3u", "audio/x-mpegurl"))
        assertNull(ConversionPlan.kind("https://example.invalid/song.mp3", "audio/mpeg"))
        assertEquals(Kind.AUDIO, ConversionPlan.kind("document", "audio/flac"))
        assertEquals(Kind.VIDEO, ConversionPlan.kind("clip.AVI"))
        assertEquals(Kind.AUDIO, ConversionPlan.kind("music.MP3"))
    }

    @Test
    fun mapsAudioAndRetainsCoverAndMetadataForMp3() {
        val args = ConversionPlan.arguments(Options(Mode.AUDIO_TO_AUDIO, "mp3", 320, 44100), source, listOf(cover, audio), output)
        assertEquals(source, args.after("-i"))
        assertEquals(output, args.last())
        assertTrue(args.contains("-n"))
        assertEquals("file,pipe", args.after("-protocol_whitelist"))
        assertTrue(args.windowed(2).containsAll(listOf(listOf("-map", "0:2"), listOf("-map", "0:5"))))
        assertEquals("copy", args.after("-c:v"))
        assertEquals("attached_pic", args.after("-disposition:v:0"))
        assertEquals("libmp3lame", args.after("-c:a"))
        assertEquals("320k", args.after("-b:a"))
        assertEquals("44100", args.after("-ar"))
        assertEquals("0", args.after("-map_metadata"))
    }

    @Test
    fun extractsAudioWithoutTheVideoAndResamplesOpus() {
        val args = ConversionPlan.arguments(Options(Mode.VIDEO_TO_AUDIO, "opus", sampleRate = 44100), source, listOf(movie, audio, cover), "/cache/audio.opus")
        assertEquals("0:2", args.after("-map"))
        assertFalse(args.contains("0:5"))
        assertFalse(args.contains("0:3"))
        assertEquals("libopus", args.after("-c:a"))
        assertEquals("48000", args.after("-ar"))
        val lossless = ConversionPlan.arguments(Options(Mode.VIDEO_TO_AUDIO, "flac"), source, listOf(movie, audio), "/cache/audio.flac")
        assertEquals("flac", lossless.after("-c:a"))
        assertFalse(lossless.contains("-b:a"))
        assertFalse(lossless.contains("-ar"))
    }

    @Test
    fun rendersCoverOrBlackWithEvenSixteenByNineResolution() {
        val options = Options(Mode.AUDIO_TO_VIDEO, "mp4", videoHeight = 480)
        val black = ConversionPlan.arguments(options, source, listOf(audio, cover), "/cache/out.mp4")
        assertTrue(black.contains("color=c=black:s=854x480:r=10"))
        assertTrue(black.after("-vf").contains("scale=854:480:force_original_aspect_ratio=decrease"))
        assertEquals("libx264", black.after("-c:v"))
        assertEquals("+faststart", black.after("-movflags"))
        assertTrue(black.contains("-shortest"))
        val picture = "/cache/cover image.png"
        val covered = ConversionPlan.arguments(options.copy(targetFormat = "webm"), source, listOf(audio, cover), "/cache/out.webm", picture)
        assertEquals(picture, covered.after("-i"))
        assertTrue(covered.contains("-loop"))
        assertEquals("libvpx-vp9", covered.after("-c:v"))
        assertEquals("libopus", covered.after("-c:a"))
        assertEquals("0:5", ConversionPlan.extractCoverArguments(source, cover, picture).after("-map"))
        val ignored = ConversionPlan.arguments(options.copy(useCover = false), source, listOf(audio, cover), "/cache/out.mp4", picture)
        assertFalse(ignored.contains(picture))
    }

    @Test
    fun copiesCompatibleVideoAndKeepsSubtitlesOnlyInMkv() {
        val streams = listOf(audio, movie, subtitles, cover)
        val mp4 = ConversionPlan.arguments(Options(Mode.VIDEO_TO_VIDEO, "mp4"), source, streams, "/cache/out.mp4")
        assertEquals("copy", mp4.after("-c:0"))
        assertEquals("hvc1", mp4.after("-tag:0"))
        assertEquals("copy", mp4.after("-c:1"))
        assertFalse(mp4.contains("0:4"))
        assertFalse(mp4.contains("0:5"))
        val mkv = ConversionPlan.arguments(Options(Mode.VIDEO_TO_VIDEO, "mkv"), source, streams, "/cache/out.mkv")
        assertTrue(mkv.contains("0:4"))
        assertEquals("copy", mkv.after("-c:2"))
        val webm = ConversionPlan.arguments(Options(Mode.VIDEO_TO_VIDEO, "webm"), source, streams, "/cache/out.webm")
        assertEquals("libvpx-vp9", webm.after("-c:0"))
        assertEquals("libopus", webm.after("-c:1"))
        val avi = ConversionPlan.arguments(Options(Mode.VIDEO_TO_VIDEO, "avi"), source, streams, "/cache/out.avi")
        assertEquals("libx264", avi.after("-c:0"))
        assertEquals("libmp3lame", avi.after("-c:1"))
    }

    @Test
    fun rejectsUnsupportedFormatsAndMissingOrConflictingStreams() {
        assertThrows(IllegalArgumentException::class.java) { Options(Mode.VIDEO_TO_AUDIO, "mp4") }
        assertThrows(IllegalArgumentException::class.java) { Options(Mode.AUDIO_TO_AUDIO, "mp3", bitrateKbps = 666) }
        assertThrows(IllegalArgumentException::class.java) {
            ConversionPlan.arguments(Options(Mode.AUDIO_TO_AUDIO, "mp3"), source, listOf(cover), output)
        }
        assertThrows(IllegalArgumentException::class.java) {
            ConversionPlan.arguments(Options(Mode.VIDEO_TO_VIDEO, "mp4"), source, listOf(cover, audio), output)
        }
        assertThrows(IllegalArgumentException::class.java) {
            ConversionPlan.arguments(Options(Mode.AUDIO_TO_AUDIO, "mp3"), source, listOf(audio), source)
        }
    }

    private fun List<String>.after(option: String): String = this[indexOf(option) + 1]
}
