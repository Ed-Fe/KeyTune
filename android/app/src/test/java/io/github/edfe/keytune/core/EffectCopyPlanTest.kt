package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.ConversionPlan.Probe
import io.github.edfe.keytune.core.ConversionPlan.Stream
import io.github.edfe.keytune.core.EffectCopyPlan.Effects
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

/**
 * The expected filter texts were printed by the Windows builders (src/player/equalizer) and
 * unwrapped from MPV's "lavfi=" wrapper, so a saved copy sounds like the Windows export.
 */
class EffectCopyPlanTest {
    private val all = EffectCopyPlan.IDS.toSet()
    private val rock = EqualizerCurves.builtinPreset("rock")!!

    @Test
    fun equalizerMatchesWindowsForEveryBuiltinPreset() {
        assertEquals(windowsEqualizer.keys, EqualizerCurves.BUILTIN.map { it.key }.toSet())
        EqualizerCurves.BUILTIN.forEach { preset ->
            assertEquals(preset.key, windowsEqualizer.getValue(preset.key!!), FfmpegEffectFilters.equalizer(preset))
        }
    }

    @Test
    fun equalizerMatchesWindowsForACustomPreset() {
        val custom = EqualizerCurves.Preset(
            "custom:abc", null, "Meu", 1.5, listOf(6.0, 2.5, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0),
        )
        assertEquals(windowsCustomEqualizer, FfmpegEffectFilters.equalizer(custom))
    }

    @Test
    fun presetExtrasCoverTheSamePresetsAsTheAndroidModel() {
        val shaped = EqualizerCurves.BUILTIN
            .filter { it.filters.isNotEmpty() || it.compressor != null || it.mono || it.echo != null }
            .map { it.key }.toSet()
        assertEquals(shaped, FfmpegEffectFilters.PRESET_EXTRAS.keys)
    }

    @Test
    fun effectsNormalizationAndCompressorMatchWindows() {
        windowsEffect.forEach { (effect, expected) -> assertEquals(effect, expected, FfmpegEffectFilters.effect(effect)) }
        assertEquals("", FfmpegEffectFilters.effect(AudioEffects.NONE))
        assertEquals(windowsNormalization, FfmpegEffectFilters.normalization(true))
        assertEquals("", FfmpegEffectFilters.normalization(false))
        windowsCompressor.forEach { (mode, expected) -> assertEquals(mode, expected, FfmpegEffectFilters.compressor(mode)) }
        assertEquals("", FfmpegEffectFilters.compressor(AudioDynamics.COMPRESSOR_OFF))
        assertTrue(FfmpegEffectFilters.isGraph(FfmpegEffectFilters.effect(AudioEffects.EIGHT_D)))
        assertFalse(FfmpegEffectFilters.isGraph(FfmpegEffectFilters.effect(AudioEffects.CONCERT_HALL)))
    }

    @Test
    fun formatsNumbersLikePython() {
        assertEquals("-0.0", FfmpegEffectFilters.fixed(-0.0, 1))
        assertEquals("0.2", FfmpegEffectFilters.fixed(0.25, 1))
        assertEquals("0.3", FfmpegEffectFilters.fixed(0.35, 1))
        assertEquals("2.67", FfmpegEffectFilters.fixed(2.675, 2))
        assertEquals("+0.12", FfmpegEffectFilters.fixed(0.125, 2, plus = true))
        assertEquals("-0.000", FfmpegEffectFilters.fixed(-1e-9, 3))
    }

    @Test
    fun activeListsOnlyWhatChangesTheSoundInStableOrder() {
        assertEquals(emptyList<String>(), EffectCopyPlan.active(Effects()))
        val flat = Effects(equalizer = EqualizerCurves.builtinPreset(EqualizerCurves.FLAT))
        assertEquals(emptyList<String>(), EffectCopyPlan.active(flat))
        val everything = Effects(
            pitchSemitones = -2, speed = 1.25f, equalizer = rock, specialEffect = AudioEffects.CONCERT_HALL,
            normalization = true, compressorMode = AudioDynamics.COMPRESSOR_NIGHT,
            replayGainMode = AudioDynamics.REPLAYGAIN_ALBUM,
        )
        // Sem o ganho da faixa nas tags (ou sem o processador de dinâmica), o player não aplica o
        // ReplayGain: ele não aparece, e a normalização vale.
        assertEquals(EffectCopyPlan.IDS - EffectCopyPlan.REPLAYGAIN, EffectCopyPlan.active(everything))
        // Com ele, o ReplayGain entra no lugar da normalização, como em PlayerEqualizer.apply.
        assertEquals(
            EffectCopyPlan.IDS - EffectCopyPlan.NORMALIZATION,
            EffectCopyPlan.active(everything.copy(replayGainTagged = true)),
        )
        val off = everything.copy(replayGainTagged = true, replayGainMode = AudioDynamics.REPLAYGAIN_OFF)
        assertEquals(EffectCopyPlan.IDS - EffectCopyPlan.REPLAYGAIN, EffectCopyPlan.active(off))
        // Um preset com filtros de faixa muda o som.
        assertEquals(listOf(EffectCopyPlan.EQUALIZER), EffectCopyPlan.active(Effects(equalizer = EqualizerCurves.builtinPreset("vinyl"))))
    }

    @Test
    fun filterGraphFollowsTheWindowsOrderWithRubberbandLast() {
        val effects = Effects(
            pitchSemitones = 1, speed = 1.1f, equalizer = rock, specialEffect = AudioEffects.CONCERT_HALL,
            normalization = true, compressorMode = AudioDynamics.COMPRESSOR_LIGHT,
            replayGainMode = AudioDynamics.REPLAYGAIN_TRACK,
        )
        val expected = listOf(
            windowsEqualizer.getValue("rock"),
            windowsEffect.getValue("hall"),
            windowsNormalization,
            windowsCompressor.getValue("light"),
            "rubberband=tempo=1.1:pitch=1.059463:pitchq=quality:channels=together",
        ).joinToString(",")
        assertEquals(expected, EffectCopyPlan.filterGraph(effects, all))
        // Com o ganho do arquivo, ele entra no lugar da normalização (onde o Android o aplica),
        // como um volume explícito em dB.
        assertEquals(
            expected.replace(windowsNormalization, "volume=-6.48dB"),
            EffectCopyPlan.filterGraph(effects, all, replayGainDb = -6.48),
        )
        // Desmarcado, o ReplayGain sai, e a normalização não volta: o player não a aplica.
        assertEquals(
            expected.replace("$windowsNormalization,", ""),
            EffectCopyPlan.filterGraph(effects, all - EffectCopyPlan.REPLAYGAIN, replayGainDb = -6.48),
        )
        assertEquals(
            "rubberband=tempo=1:pitch=0.5:pitchq=quality:channels=together",
            EffectCopyPlan.filterGraph(effects.copy(pitchSemitones = -12), setOf(EffectCopyPlan.PITCH)),
        )
        assertEquals(
            "rubberband=tempo=0.75:pitch=1:pitchq=quality:channels=together",
            EffectCopyPlan.filterGraph(effects.copy(speed = 0.75f), setOf(EffectCopyPlan.SPEED)),
        )
        assertEquals("", EffectCopyPlan.filterGraph(Effects(), all))
        assertTrue(EffectCopyPlan.needsRubberband(effects, setOf(EffectCopyPlan.SPEED)))
        assertFalse(EffectCopyPlan.needsRubberband(effects, all - EffectCopyPlan.PITCH - EffectCopyPlan.SPEED))
    }

    @Test
    fun graphEffectsGetLabelledInputAndOutput() {
        val probe = Probe(listOf(Stream(0, "audio", "mp3", sampleRate = 44100, bitRate = 256_000)), 1000.0, "mp3")
        val effects = Effects(equalizer = rock, specialEffect = AudioEffects.EIGHT_D)
        val args = EffectCopyPlan.arguments("/c/input.mp3", "/c/result.mp3", probe, effects, all, null)
        val graph = windowsEqualizer.getValue("rock") + "," + windowsEffect.getValue("8d")
        assertEquals("[0:0]$graph[keytune_audio]", args.after("-filter_complex"))
        assertEquals("[keytune_audio]", args.after("-map"))
    }

    @Test
    fun audioCopyKeepsFormatQualityCoverAndTags() {
        val probe = Probe(
            listOf(
                Stream(0, "audio", "mp3", sampleRate = 44100, bitRate = 256_000, sampleFormat = "fltp"),
                Stream(1, "video", "png", attachedPicture = true),
            ),
            180_000.0, "mp3", 260_000,
            tags = listOf(
                "replaygain_track_gain" to "-6.48 dB", "replaygain_track_peak" to "0.988",
                "replaygain_album_gain" to "-8.10 dB", "replaygain_album_peak" to "1.000000",
            ),
        )
        val effects = Effects(pitchSemitones = 2, replayGainMode = AudioDynamics.REPLAYGAIN_ALBUM, replayGainTagged = true)
        val args = EffectCopyPlan.arguments("/c/input.mp3", "/c/result.mp3", probe, effects, all, "Música (tom +2)")
        assertEquals("/c/input.mp3", args.after("-i"))
        assertEquals("/c/result.mp3", args.last())
        assertTrue(args.contains("-n"))
        assertEquals(
            "[0:0]volume=-8.10dB,rubberband=tempo=1:pitch=1.122462:pitchq=quality:channels=together[keytune_audio]",
            args.after("-filter_complex"),
        )
        assertEquals("libmp3lame", args.after("-c:a"))
        assertEquals("256000", args.after("-b:a"))
        assertEquals("44100", args.after("-ar"))
        assertTrue(args.windowed(2).contains(listOf("-map", "0:1")))
        assertEquals("copy", args.after("-c:v"))
        assertEquals("attached_pic", args.after("-disposition:v:0"))
        assertEquals("0:s:1", args.after("-map_metadata:s:v:0"))
        assertEquals("3", args.after("-id3v2_version"))
        assertEquals("0", args.after("-map_metadata"))
        assertEquals("0:s:0", args.after("-map_metadata:s:a:0"))
        val tags = args.windowed(2).filter { it[0] == "-metadata" }.map { it[1] }
        assertTrue(tags.contains("title=Música (tom +2)"))
        assertTrue(tags.containsAll(listOf("TKEY=", "initialkey=", "key=")))
        assertTrue(tags.contains("REPLAYGAIN_TRACK_GAIN="))
        assertFalse(args.contains("-metadata:s:a:0"))
        assertFalse(args.contains("-map_chapters"))
        assertEquals(180_000.0, EffectCopyPlan.outputDurationMs(probe, effects, all)!!, 0.0)
    }

    @Test
    fun keyTagsStayWithoutPitchAndOpusKeepsStreamTags() {
        val probe = Probe(listOf(Stream(0, "audio", "opus", sampleRate = 48000)), 1000.0, "ogg", 140_000)
        val args = EffectCopyPlan.arguments(
            "/c/input.opus", "/c/result.opus", probe, Effects(normalization = true), all, "Novo",
        )
        assertEquals("[0:0]$windowsNormalization[keytune_audio]", args.after("-filter_complex"))
        assertEquals("libopus", args.after("-c:a"))
        // A taxa do arquivo inteiro desce até a taxa comum mais perto.
        assertEquals("128000", args.after("-b:a"))
        assertEquals("48000", args.after("-ar"))
        assertEquals("title=Novo", args.after("-metadata:s:a:0"))
        assertFalse(args.any { it.startsWith("TKEY") || it.startsWith("REPLAYGAIN") })
    }

    @Test
    fun losslessStaysLosslessWithTheSourceDepth() {
        val wide = Probe(listOf(Stream(0, "audio", "flac", sampleRate = 96000, bitsPerSample = 24, sampleFormat = "s32")), null, "flac")
        val args = EffectCopyPlan.arguments("/c/input.flac", "/c/result.flac", wide, Effects(equalizer = rock), all, null)
        assertEquals("flac", args.after("-c:a"))
        assertEquals("s32", args.after("-sample_fmt"))
        assertEquals("96000", args.after("-ar"))
        assertFalse(args.contains("-b:a"))
        val narrow = Probe(listOf(Stream(0, "audio", "pcm_s16le", sampleRate = 44100, sampleFormat = "s16")), null, "wav")
        val wav = EffectCopyPlan.arguments("/c/input.wav", "/c/result.wav", narrow, Effects(equalizer = rock), all, null)
        assertEquals("pcm_s16le", wav.after("-c:a"))
        assertFalse(wav.contains("-sample_fmt"))
    }

    @Test
    fun videoIsCopiedUnlessTheSpeedChanges() {
        val probe = Probe(
            listOf(
                Stream(0, "video", "hevc"),
                Stream(1, "audio", "aac", sampleRate = 48000, bitRate = 128_000),
                Stream(2, "audio", "aac", sampleRate = 48000),
                Stream(3, "subtitle", "mov_text"),
                Stream(4, "subtitle", "subrip"),
            ),
            60_000.0, "mov,mp4,m4a,3gp,3g2,mj2",
        )
        val effects = Effects(speed = 1.5f, compressorMode = AudioDynamics.COMPRESSOR_STRONG)
        val copied = EffectCopyPlan.arguments("/c/input.mp4", "/c/result.mp4", probe, effects, all - EffectCopyPlan.SPEED, null)
        assertEquals("[0:1]${windowsCompressor.getValue("strong")}[keytune_audio]", copied.after("-filter_complex"))
        val maps = copied.windowed(2).filter { it[0] == "-map" }.map { it[1] }
        assertEquals(listOf("0:0", "[keytune_audio]", "0:3"), maps)
        assertEquals("copy", copied.after("-c:v"))
        assertEquals("hvc1", copied.after("-tag:v:0"))
        assertEquals("copy", copied.after("-c:s"))
        assertEquals("aac", copied.after("-c:a"))
        assertEquals("128000", copied.after("-b:a"))
        assertEquals("+faststart", copied.after("-movflags"))

        val faster = EffectCopyPlan.arguments("/c/input.mp4", "/c/result.mp4", probe, effects, all, null)
        assertEquals(
            "[0:1]${windowsCompressor.getValue("strong")},rubberband=tempo=1.5:pitch=1:pitchq=quality:channels=together" +
                "[keytune_audio];[0:0]setpts=PTS/1.5[keytune_video]",
            faster.after("-filter_complex"),
        )
        assertEquals(listOf("[keytune_video]", "[keytune_audio]"), faster.windowed(2).filter { it[0] == "-map" }.map { it[1] })
        assertEquals("libx264", faster.after("-c:v:0"))
        assertEquals("-1", faster.after("-map_chapters"))
        assertFalse(faster.contains("-c:s"))
        assertEquals(40_000.0, EffectCopyPlan.outputDurationMs(probe, effects, all)!!, 0.001)
        assertTrue(EffectCopyPlan.isVideo("mp4", probe))
        assertEquals("video/mp4", EffectCopyPlan.mime("mp4", true))
    }

    @Test
    fun choosesTheOutputExtensionFromTheNameOrTheProbe() {
        val audio = Probe(listOf(Stream(0, "audio", "opus")), null, "ogg")
        assertEquals("ogg", EffectCopyPlan.outputExtension("song.OGG", audio))
        assertEquals("opus", EffectCopyPlan.outputExtension("document", audio))
        assertEquals("m4a", EffectCopyPlan.outputExtension("x", Probe(listOf(Stream(0, "audio", "aac")), null, "mov,mp4,m4a,3gp,3g2,mj2")))
        assertNull(EffectCopyPlan.outputExtension("x.midi", Probe(listOf(Stream(0, "audio", "midi")), null, "smf")))
        assertEquals("audio/webm", EffectCopyPlan.mime("webm", false))
    }

    @Test
    fun refusesCopiesThatChangeNothingOrCannotBeEncoded() {
        val probe = Probe(listOf(Stream(0, "audio", "mp3")), null, "mp3")
        assertThrows(IllegalArgumentException::class.java) {
            EffectCopyPlan.arguments("/c/input.mp3", "/c/result.mp3", probe, Effects(equalizer = rock), emptySet(), null)
        }
        assertThrows(IllegalArgumentException::class.java) {
            EffectCopyPlan.arguments("/c/same.mp3", "/c/same.mp3", probe, Effects(equalizer = rock), all, null)
        }
        val ape = Probe(listOf(Stream(0, "audio", "ape")), null, "ape")
        assertThrows(IllegalArgumentException::class.java) {
            EffectCopyPlan.arguments("/c/input.ape", "/c/result.mka", ape, Effects(equalizer = rock), all, null)
        }
    }

    @Test
    fun rubberbandKeepsTheCanonicalFormat() {
        fun graph(effects: Effects) = EffectCopyPlan.filterGraph(effects, setOf(EffectCopyPlan.PITCH, EffectCopyPlan.SPEED))
        assertEquals(
            "rubberband=tempo=1.25:pitch=1.122462:pitchq=quality:channels=together",
            graph(Effects(pitchSemitones = 2, speed = 1.25f)),
        )
        assertEquals("rubberband=tempo=1:pitch=0.5:pitchq=quality:channels=together", graph(Effects(pitchSemitones = -12)))
        assertEquals("rubberband=tempo=0.75:pitch=1:pitchq=quality:channels=together", graph(Effects(speed = 0.75f)))
    }

    @Test
    fun replayGainComesFromTheProbedTagsLikeThePlayer() {
        val track = Effects(replayGainMode = AudioDynamics.REPLAYGAIN_TRACK, replayGainTagged = true)
        val album = track.copy(replayGainMode = AudioDynamics.REPLAYGAIN_ALBUM)
        fun probe(vararg tags: Pair<String, String>, streamTags: List<Pair<String, String>> = emptyList()) =
            Probe(listOf(Stream(0, "audio", "mp3", tags = streamTags)), 1000.0, "mp3", tags = tags.toList())
        fun volume(effects: Effects, probe: Probe): String =
            EffectCopyPlan.filterGraph(effects, setOf(EffectCopyPlan.REPLAYGAIN), EffectCopyPlan.replayGainDb(effects, probe))

        val tagged = probe("REPLAYGAIN_TRACK_GAIN" to "-6.48 dB", "REPLAYGAIN_TRACK_PEAK" to "0.988")
        assertEquals("volume=-6.48dB", volume(track, tagged))
        // Por álbum sem o ganho do álbum, vale o da faixa.
        assertEquals("volume=-6.48dB", volume(album, tagged))
        val withAlbum = probe(
            "replaygain_track_gain" to "-6.48 dB", "replaygain_album_gain" to "-8.1 dB", "replaygain_album_peak" to "1.0",
        )
        assertEquals("volume=-6.48dB", volume(track, withAlbum))
        assertEquals("volume=-8.10dB", volume(album, withAlbum))
        // O pico gravado limita o ganho: 1/0,9 é +0,92 dB.
        assertEquals("volume=0.92dB", volume(track, probe("REPLAYGAIN_TRACK_GAIN" to "+3.20 dB", "REPLAYGAIN_TRACK_PEAK" to "0.9")))
        // As tags R128 do Opus, na faixa, com +5 dB: -2048/256 = -8 dB.
        val opus = probe(streamTags = listOf("R128_TRACK_GAIN" to "-2048", "R128_ALBUM_GAIN" to "-1536"))
        assertEquals("volume=-3.00dB", volume(track, opus))
        assertEquals("volume=-1.00dB", volume(album, opus))
        // Sem o ganho da faixa nada muda, como no MPV; nem sem o ReplayGain ligado no player.
        assertNull(EffectCopyPlan.replayGainDb(album, probe("REPLAYGAIN_ALBUM_GAIN" to "-8.1 dB")))
        assertNull(EffectCopyPlan.replayGainDb(track, probe()))
        assertNull(EffectCopyPlan.replayGainDb(track.copy(replayGainTagged = false), tagged))
        assertNull(EffectCopyPlan.replayGainDb(track.copy(replayGainMode = AudioDynamics.REPLAYGAIN_OFF), tagged))
        assertEquals("", volume(track, probe()))
    }

    @Test
    fun aReplayGainThatRoundsToZeroIsNoEffect() {
        val effects = Effects(
            equalizer = rock, normalization = true,
            replayGainMode = AudioDynamics.REPLAYGAIN_TRACK, replayGainTagged = true,
        )
        fun probe(gain: String) = Probe(
            listOf(Stream(0, "audio", "flac", sampleRate = 44100)), 1000.0, "flac", tags = listOf("REPLAYGAIN_TRACK_GAIN" to gain),
        )
        // -0,004 dB sairia "volume=-0.00dB": não conta como efeito, nem tira as tags; e a
        // normalização continua de fora, como no player.
        val zero = probe("-0.004 dB")
        assertEquals(listOf(EffectCopyPlan.EQUALIZER), EffectCopyPlan.applied(effects, all, zero))
        assertEquals(listOf(EffectCopyPlan.EQUALIZER), EffectCopyPlan.applied(effects, all, replayGainDb = 0.0))
        val args = EffectCopyPlan.arguments("/c/input.flac", "/c/result.flac", zero, effects, all, null)
        assertFalse(args.any { it.startsWith("REPLAYGAIN") || it.startsWith("R128") })
        // Só o equalizador: sem "volume" do ganho e sem a normalização.
        assertEquals(
            "[0:0]${EffectCopyPlan.filterGraph(effects, setOf(EffectCopyPlan.EQUALIZER))}[keytune_audio]",
            args.after("-filter_complex"),
        )
        assertFalse(args.after("-filter_complex").contains(FfmpegEffectFilters.NORMALIZATION))
        // Só o ReplayGain escolhido: nada muda o som, e a cópia não é feita.
        assertEquals(emptyList<String>(), EffectCopyPlan.applied(effects, setOf(EffectCopyPlan.REPLAYGAIN), zero))
        assertThrows(IllegalArgumentException::class.java) {
            EffectCopyPlan.arguments("/c/input.flac", "/c/result.flac", zero, effects, setOf(EffectCopyPlan.REPLAYGAIN), null)
        }
        // A partir de 0,005 dB ele já muda o "volume" e conta.
        val small = probe("+0.005 dB")
        assertEquals(listOf(EffectCopyPlan.EQUALIZER, EffectCopyPlan.REPLAYGAIN), EffectCopyPlan.applied(effects, all, small))
        assertTrue(
            EffectCopyPlan.arguments("/c/input.flac", "/c/result.flac", small, effects, all, null)
                .windowed(2).contains(listOf("-metadata", "REPLAYGAIN_TRACK_GAIN=")),
        )
    }

    @Test
    fun decibelsUseADotInAnyLanguage() {
        val default = Locale.getDefault()
        try {
            Locale.setDefault(Locale.forLanguageTag("pt-BR"))
            assertEquals("-6.50", EffectCopyPlan.decibels(-6.5))
            assertEquals("0.12", EffectCopyPlan.decibels(0.125))
            assertEquals("12.00", EffectCopyPlan.decibels(12.0))
        } finally {
            Locale.setDefault(default)
        }
    }

    @Test
    fun appliedEffectsAreDecidedAfterProbing() {
        val effects = Effects(
            pitchSemitones = 2, normalization = true,
            replayGainMode = AudioDynamics.REPLAYGAIN_TRACK, replayGainTagged = true,
        )
        val shown = EffectCopyPlan.active(effects)
        assertEquals(listOf(EffectCopyPlan.PITCH, EffectCopyPlan.REPLAYGAIN), shown)
        val tagged = Probe(listOf(Stream(0, "audio", "flac")), 1000.0, "flac", tags = listOf("REPLAYGAIN_TRACK_GAIN" to "-1 dB"))
        assertEquals(shown, EffectCopyPlan.applied(effects, shown.toSet(), tagged))
        // O FFprobe não achou o ganho: o ReplayGain sai do nome, e a normalização, que não estava
        // na caixa, não entra.
        val plain = Probe(listOf(Stream(0, "audio", "flac")), 1000.0, "flac")
        assertEquals(listOf(EffectCopyPlan.PITCH), EffectCopyPlan.applied(effects, shown.toSet(), plain))
        val args = EffectCopyPlan.arguments("/c/input.flac", "/c/result.flac", plain, effects, shown.toSet(), null)
        assertEquals("[0:0]rubberband=tempo=1:pitch=1.122462:pitchq=quality:channels=together[keytune_audio]", args.after("-filter_complex"))
        assertFalse(args.any { it.startsWith("REPLAYGAIN") })
    }

    @Test
    fun theChosenCompressorReplacesThePresetCompressor() {
        val fm = EqualizerCurves.builtinPreset("fmradio")!!
        val presetCompressor = "acompressor=threshold=0.089:ratio=4:attack=5:release=60:knee=4:makeup=2.8"
        val effects = Effects(equalizer = fm, compressorMode = AudioDynamics.COMPRESSOR_LIGHT)
        val graph = EffectCopyPlan.filterGraph(effects, all)
        assertFalse(presetCompressor in graph)
        assertEquals(1, Regex("acompressor=").findAll(graph).count())
        assertEquals(
            FfmpegEffectFilters.equalizer(fm).replace("$presetCompressor,", "") + "," + windowsCompressor.getValue("light"),
            graph,
        )
        // Sem o compressor escolhido na cópia, o do preset fica, como no player com ele desligado.
        assertEquals(FfmpegEffectFilters.equalizer(fm), EffectCopyPlan.filterGraph(effects, all - EffectCopyPlan.COMPRESSOR))
        assertTrue(presetCompressor in FfmpegEffectFilters.equalizer(fm))
        // O eco do preset não é compressor e fica.
        val party = EqualizerCurves.builtinPreset("neighborparty")!!
        assertEquals(FfmpegEffectFilters.equalizer(party), FfmpegEffectFilters.equalizer(party, presetCompressor = false))
    }

    @Test
    fun matroskaKeepsTheCoverAsAnAttachment() {
        val audio = Probe(
            listOf(Stream(0, "audio", "opus", sampleRate = 48000), Stream(1, "video", "mjpeg", attachedPicture = true)),
            1000.0, "matroska,webm",
        )
        // Os bytes da capa saem antes, como estão, e voltam com "-attach", como no Windows.
        val picture = EffectCopyPlan.matroskaCover("mka", audio)!!
        assertEquals(1, picture.index)
        assertNull(EffectCopyPlan.matroskaCover("mp3", audio))
        assertNull(EffectCopyPlan.matroskaCover("mka", Probe(listOf(Stream(0, "audio", "opus")), null, "matroska,webm")))
        assertNull(
            EffectCopyPlan.matroskaCover("mka", Probe(listOf(Stream(0, "audio", "opus"), Stream(1, "video", "h264", attachedPicture = true)), null, "matroska,webm")),
        )
        assertEquals(
            listOf("-protocol_whitelist", "file,pipe", "-i", "/c/input.mka", "-map", "0:1", "-c", "copy", "-f", "data", "/c/cover"),
            EffectCopyPlan.coverBytesExtraction("/c/input.mka", "/c/cover", picture).takeLast(11),
        )
        val jpeg = EffectCopyPlan.coverAttachment(picture, "/c/cover")
        assertEquals(EffectCopyPlan.CoverAttachment("/c/cover", "image/jpeg", "cover.jpg"), jpeg)
        assertEquals(
            EffectCopyPlan.CoverAttachment("/c/cover", "image/png", "cover.png"),
            EffectCopyPlan.coverAttachment(picture.copy(codec = "png"), "/c/cover"),
        )

        val mka = EffectCopyPlan.arguments("/c/input.mka", "/c/result.mka", audio, Effects(equalizer = rock), all, null, coverAttachment = jpeg)
        // A capa não vira faixa de vídeo: nada de "-c:v" nem de "-disposition".
        assertEquals(listOf("[keytune_audio]", "0:t?"), mka.maps())
        assertFalse(mka.any { it.startsWith("-c:v") || it.startsWith("-disposition") || it.startsWith("-map_metadata:s:v") })
        assertTrue(
            mka.containsRun(
                "-map", "0:t?", "-c:t", "copy", "-attach", "/c/cover",
                "-metadata:s:t:0", "mimetype=image/jpeg", "-metadata:s:t:0", "filename=cover.jpg",
            ),
        )
        // Sem a capa tirada (falhou), a cópia sai sem ela.
        val bare = EffectCopyPlan.arguments("/c/input.mka", "/c/result.mka", audio, Effects(equalizer = rock), all, null)
        assertEquals(listOf("[keytune_audio]", "0:t?"), bare.maps())
        assertFalse("-attach" in bare)

        val video = Probe(
            listOf(
                Stream(0, "video", "h264"),
                Stream(1, "audio", "aac", sampleRate = 48000, bitRate = 160_000),
                Stream(2, "video", "mjpeg", attachedPicture = true),
                Stream(3, "attachment", "ttf"),
                Stream(4, "subtitle", "ass"),
            ),
            1000.0, "matroska,webm",
        )
        val png = EffectCopyPlan.CoverAttachment("/c/cover", "image/png", "cover.png")
        val copied = EffectCopyPlan.arguments("/c/input.mkv", "/c/result.mkv", video, Effects(equalizer = rock), all, null, coverAttachment = png)
        assertEquals(listOf("0:0", "[keytune_audio]", "0:4", "0:t?"), copied.maps())
        assertFalse(copied.any { it.startsWith("-disposition") })
        assertEquals("copy", copied.after("-c:v"))
        assertFalse("-c:v:1" in copied)
        assertEquals("0:s:0", copied.after("-map_metadata:s:v:0"))
        assertFalse("-map_metadata:s:v:1" in copied)
        assertEquals("0:s:4", copied.after("-map_metadata:s:s:0"))
        // O anexo da origem guarda as tags dele (o nome e o tipo MIME); a capa vem depois dele.
        assertEquals("0:s:3", copied.after("-map_metadata:s:t:0"))
        assertTrue(
            copied.containsRun(
                "-map", "0:t?", "-c:t", "copy", "-attach", "/c/cover",
                "-metadata:s:t:1", "mimetype=image/png", "-metadata:s:t:1", "filename=cover.png",
            ),
        )

        val faster = EffectCopyPlan.arguments("/c/input.mkv", "/c/result.mkv", video, Effects(speed = 1.5f), all, null, coverAttachment = png)
        assertEquals(listOf("[keytune_video]", "[keytune_audio]", "0:t?"), faster.maps())
        assertEquals("libx264", faster.after("-c:v:0"))
        assertFalse("-c:v:1" in faster)
        assertFalse(faster.any { it.startsWith("-disposition") })
        assertTrue("-metadata:s:t:1" in faster)
    }

    @Test
    fun matroskaAlwaysKeepsTheSourceAttachments() {
        // Como no Windows: os anexos (fontes etc.) vão com "-map 0:t?" em mkv e mka, também com
        // outra velocidade, e cada um com as próprias tags.
        val audio = Probe(
            listOf(Stream(0, "audio", "flac", sampleRate = 44100), Stream(1, "attachment", "ttf"), Stream(2, "attachment", "otf")),
            1000.0, "matroska,webm",
        )
        for (effects in listOf(Effects(equalizer = rock), Effects(speed = 1.25f))) {
            val args = EffectCopyPlan.arguments("/c/input.mka", "/c/result.mka", audio, effects, all, null)
            assertEquals(listOf("[keytune_audio]", "0:t?"), args.maps())
            assertTrue(args.containsRun("-map", "0:t?", "-c:t", "copy"))
            assertEquals("0:s:1", args.after("-map_metadata:s:t:0"))
            assertEquals("0:s:2", args.after("-map_metadata:s:t:1"))
        }
        val video = Probe(
            listOf(Stream(0, "video", "h264"), Stream(1, "audio", "aac", bitRate = 128_000), Stream(2, "attachment", "ttf")),
            1000.0, "matroska,webm",
        )
        val faster = EffectCopyPlan.arguments("/c/input.mkv", "/c/result.mkv", video, Effects(speed = 1.5f), all, null)
        assertEquals(listOf("[keytune_video]", "[keytune_audio]", "0:t?"), faster.maps())
        assertEquals("0:s:2", faster.after("-map_metadata:s:t:0"))
        // Fora do Matroska, nada de anexos.
        val mp4 = Probe(listOf(Stream(0, "video", "h264"), Stream(1, "audio", "aac", bitRate = 128_000)), 1000.0, "mov,mp4,m4a")
        assertFalse("0:t?" in EffectCopyPlan.arguments("/c/input.mp4", "/c/result.mp4", mp4, Effects(speed = 1.5f), all, null))
    }

    @Test
    fun oggKeepsTheCoverInItsTags() {
        val probe = Probe(
            listOf(
                Stream(0, "audio", "opus", sampleRate = 48000, bitRate = 96_000),
                Stream(1, "video", "png", attachedPicture = true, width = 600, height = 500),
            ),
            1000.0, "ogg",
        )
        val (picture, name) = EffectCopyPlan.coverFile("opus", probe)!!
        assertEquals(1, picture.index)
        assertEquals("cover.png", name)
        assertNull(EffectCopyPlan.coverFile("mp3", probe))
        assertNull(EffectCopyPlan.coverFile("ogg", Probe(listOf(Stream(0, "audio", "vorbis")), null, "ogg")))
        assertEquals(
            listOf("-map", "0:1", "-c:v", "copy", "-frames:v", "1", "-f", "image2", "/c/cover.png"),
            EffectCopyPlan.coverExtraction("/c/input.opus", "/c/cover.png", picture).takeLast(9),
        )
        assertEquals(
            "mjpeg",
            EffectCopyPlan.coverExtraction("/c/input.ogg", "/c/cover.jpg", picture.copy(codec = "bmp")).after("-c:v"),
        )

        // O bloco de imagem do FLAC em Base64, conferido com o struct do Python.
        val block = EffectCopyPlan.pictureBlock(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xD9.toByte()), false, 600, 500)
        assertEquals("AAAAAwAAAAppbWFnZS9qcGVnAAAAAAAAAlgAAAH0AAAAGAAAAAAAAAAE/9j/2Q==", block)
        assertNull(EffectCopyPlan.pictureBlock(ByteArray(0), false, 0, 0))

        val args = EffectCopyPlan.arguments("/c/input.opus", "/c/result.opus", probe, Effects(equalizer = rock), all, null, cover = block)
        assertEquals(listOf("[keytune_audio]"), args.windowed(2).filter { it[0] == "-map" }.map { it[1] })
        assertTrue(args.windowed(2).contains(listOf("-metadata:s:a:0", "METADATA_BLOCK_PICTURE=$block")))
        assertFalse(args.windowed(2).any { it[0] == "-metadata" && it[1].startsWith("METADATA_BLOCK_PICTURE") })
        val mp3 = Probe(listOf(Stream(0, "audio", "mp3", bitRate = 128_000)), 1000.0, "mp3")
        assertFalse(
            EffectCopyPlan.arguments("/c/input.mp3", "/c/result.mp3", mp3, Effects(equalizer = rock), all, null, cover = block)
                .any { it.startsWith("METADATA_BLOCK_PICTURE") },
        )
    }

    @Test
    fun bitRateLeavesTheCoverOut() {
        val withCover = listOf(Stream(0, "audio", "opus", sampleRate = 48000), Stream(1, "video", "mjpeg", attachedPicture = true))
        // 30 s de Opus a 128 kbit/s com 1,5% do Ogg e uma capa de 300 kB, que no Ogg vai em Base64.
        val ogg = Probe(withCover, 30_000.0, "ogg", 236_601, sizeBytes = 487_200 + 400_056)
        assertTrue(EffectCopyPlan.needsPictureBytes(ogg))
        assertEquals(128_000L, EffectCopyPlan.estimatedBitRate(ogg.copy(pictureBytes = 300_000)))
        // Sem medir a capa não dá para saber: fica a taxa padrão.
        assertNull(EffectCopyPlan.estimatedBitRate(ogg))
        val args = EffectCopyPlan.arguments("/c/input.opus", "/c/result.opus", ogg, Effects(equalizer = rock), all, null)
        assertEquals("192000", args.after("-b:a"))
        val measured = ogg.copy(pictureBytes = 300_000)
        assertEquals("128000", EffectCopyPlan.arguments("/c/input.opus", "/c/result.opus", measured, Effects(equalizer = rock), all, null).after("-b:a"))
        // No Matroska a capa é um anexo com os bytes da imagem.
        val mka = Probe(withCover, 30_000.0, "matroska,webm", sizeBytes = 487_200 + 300_000, pictureBytes = 300_000)
        assertEquals(128_000L, EffectCopyPlan.estimatedBitRate(mka))
        // Sem capa, o tamanho do arquivo; a taxa da faixa, quando vem, vale sem estimativa.
        val alone = Probe(listOf(Stream(0, "audio", "vorbis")), 60_000.0, "ogg", sizeBytes = 1_450_000)
        assertFalse(EffectCopyPlan.needsPictureBytes(alone))
        assertEquals(192_000L, EffectCopyPlan.estimatedBitRate(alone))
        assertFalse(EffectCopyPlan.needsPictureBytes(Probe(listOf(Stream(0, "audio", "mp3", bitRate = 1)) + withCover.drop(1), null, "mp3")))
        val vbr = Probe(listOf(Stream(0, "audio", "mp3", bitRate = 245_300)), 1000.0, "mp3")
        assertEquals("245000", EffectCopyPlan.arguments("/c/a.mp3", "/c/b.mp3", vbr, Effects(equalizer = rock), all, null).after("-b:a"))
        val loud = Probe(listOf(Stream(0, "audio", "mp3", bitRate = 400_000)), 1000.0, "mp3")
        assertEquals("320000", EffectCopyPlan.arguments("/c/a.mp3", "/c/b.mp3", loud, Effects(equalizer = rock), all, null).after("-b:a"))
        // Como no Windows, a taxa medida sobe para a comum logo acima quando fica até 3% abaixo dela.
        fun snapped(bits: Long) = EffectCopyPlan.estimatedBitRate(Probe(listOf(Stream(0, "audio", "opus")), null, "ogg", bits))
        assertEquals(96_000L, snapped(94_500))
        assertEquals(80_000L, snapped(92_000))
        assertEquals(128_000L, snapped(124_300))
        assertEquals(112_000L, snapped(124_200))
        assertEquals(640_000L, snapped(700_000))
        assertEquals(32_000L, snapped(20_000))
        // Com vídeo de verdade não há estimativa.
        assertNull(EffectCopyPlan.estimatedBitRate(Probe(listOf(Stream(0, "video", "h264"), Stream(1, "audio", "aac")), 1000.0, "mp4", sizeBytes = 1)))
    }

    private fun List<String>.after(option: String): String = this[indexOf(option) + 1]

    private fun List<String>.maps(): List<String> = windowed(2).filter { it[0] == "-map" }.map { it[1] }

    private fun List<String>.containsRun(vararg run: String): Boolean = java.util.Collections.indexOfSubList(this, run.toList()) >= 0

    /** `build_mpv_equalizer_filter` of each built-in preset, unwrapped from `lavfi=[...]`. */
    private val windowsEqualizer = mapOf(
        "flat" to
            "volume=volume=0.0dB,equalizer=f=60.0:t=o:w=1.001:g=0.0,equalizer=f=170.0:t=o:w=1.185:g=0.0,equalizer" +
            "=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=0.0,equalizer=f=1000.0:t=o:w=1.161:g=0.0," +
            "equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=0.0,equalizer=f=12000.0:t=o:w=" +
            "0.611:g=0.0,equalizer=f=14000.0:t=o:w=0.250:g=0.0,equalizer=f=16000.0:t=o:w=0.346:g=0.0,alimiter=lim" +
            "it=0.97:attack=5:release=50:level=disabled",
        "classical" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=-1.0,equalizer=f=170.0:t=o:w=1.185:g=-0.5,equali" +
            "zer=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=0.5,equalizer=f=1000.0:t=o:w=1.161:g=1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=2.0,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=1.5,equalizer=f=14000.0:t=o:w=0.250:g=1.0,equalizer=f=16000.0:t=o:w=0.346:g=0.5,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "club" to
            "volume=volume=-1.5dB,equalizer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=170.0:t=o:w=1.185:g=2.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=1.0,equalizer=f=600.0:t=o:w=0.845:g=0.0,equalizer=f=1000.0:t=o:w=1.161:g=-0." +
            "5,equalizer=f=3000.0:t=o:w=1.292:g=0.5,equalizer=f=6000.0:t=o:w=1.000:g=2.0,equalizer=f=12000.0:t=o:" +
            "w=0.611:g=2.5,equalizer=f=14000.0:t=o:w=0.250:g=2.0,equalizer=f=16000.0:t=o:w=0.346:g=1.0,alimiter=l" +
            "imit=0.97:attack=5:release=50:level=disabled",
        "dance" to
            "volume=volume=-2.0dB,equalizer=f=60.0:t=o:w=1.001:g=3.5,equalizer=f=170.0:t=o:w=1.185:g=3.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=1.0,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=2.0,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=3.0,equalizer=f=14000.0:t=o:w=0.250:g=2.5,equalizer=f=16000.0:t=o:w=0.346:g=1.5,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "fullbass" to
            "volume=volume=-2.0dB,equalizer=f=60.0:t=o:w=1.001:g=4.0,equalizer=f=170.0:t=o:w=1.185:g=3.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=1.5,equalizer=f=600.0:t=o:w=0.845:g=0.0,equalizer=f=1000.0:t=o:w=1.161:g=-1." +
            "0,equalizer=f=3000.0:t=o:w=1.292:g=-1.5,equalizer=f=6000.0:t=o:w=1.000:g=-2.0,equalizer=f=12000.0:t=" +
            "o:w=0.611:g=-2.5,equalizer=f=14000.0:t=o:w=0.250:g=-2.0,equalizer=f=16000.0:t=o:w=0.346:g=-1.5,alimi" +
            "ter=limit=0.97:attack=5:release=50:level=disabled",
        "fullbasstreble" to
            "volume=volume=-1.5dB,equalizer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=170.0:t=o:w=1.185:g=2.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.5,equalizer=f=600.0:t=o:w=0.845:g=-1.0,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".5,equalizer=f=3000.0:t=o:w=1.292:g=-0.5,equalizer=f=6000.0:t=o:w=1.000:g=1.5,equalizer=f=12000.0:t=" +
            "o:w=0.611:g=3.0,equalizer=f=14000.0:t=o:w=0.250:g=2.5,equalizer=f=16000.0:t=o:w=0.346:g=2.0,alimiter" +
            "=limit=0.97:attack=5:release=50:level=disabled",
        "fulltreble" to
            "volume=volume=-2.0dB,equalizer=f=60.0:t=o:w=1.001:g=-2.5,equalizer=f=170.0:t=o:w=1.185:g=-2.0,equali" +
            "zer=f=310.0:t=o:w=0.910:g=-1.5,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g" +
            "=0.5,equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=3.0,equalizer=f=12000.0:t" +
            "=o:w=0.611:g=4.0,equalizer=f=14000.0:t=o:w=0.250:g=3.5,equalizer=f=16000.0:t=o:w=0.346:g=3.0,alimite" +
            "r=limit=0.97:attack=5:release=50:level=disabled",
        "headphones" to
            "volume=volume=-1.5dB,equalizer=f=60.0:t=o:w=1.001:g=1.5,equalizer=f=170.0:t=o:w=1.185:g=1.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=0." +
            "0,equalizer=f=3000.0:t=o:w=1.292:g=1.0,equalizer=f=6000.0:t=o:w=1.000:g=2.0,equalizer=f=12000.0:t=o:" +
            "w=0.611:g=2.5,equalizer=f=14000.0:t=o:w=0.250:g=2.0,equalizer=f=16000.0:t=o:w=0.346:g=1.5,alimiter=l" +
            "imit=0.97:attack=5:release=50:level=disabled",
        "largehall" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=2.0,equalizer=f=170.0:t=o:w=1.185:g=1.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.5,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=0.5,equalizer=f=6000.0:t=o:w=1.000:g=1.5,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=2.0,equalizer=f=14000.0:t=o:w=0.250:g=1.5,equalizer=f=16000.0:t=o:w=0.346:g=1.0,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "live" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=1.0,equalizer=f=170.0:t=o:w=1.185:g=0.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=0.5,equalizer=f=1000.0:t=o:w=1.161:g=1.0" +
            ",equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=1.5,equalizer=f=12000.0:t=o:w" +
            "=0.611:g=1.0,equalizer=f=14000.0:t=o:w=0.250:g=0.5,equalizer=f=16000.0:t=o:w=0.346:g=0.0,alimiter=li" +
            "mit=0.97:attack=5:release=50:level=disabled",
        "party" to
            "volume=volume=-2.0dB,equalizer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=170.0:t=o:w=1.185:g=2.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.5,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=1.0,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=3.0,equalizer=f=14000.0:t=o:w=0.250:g=2.5,equalizer=f=16000.0:t=o:w=0.346:g=1.5,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "pop" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=1.5,equalizer=f=170.0:t=o:w=1.185:g=1.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=0." +
            "5,equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=1.0,equalizer=f=12000.0:t=o:" +
            "w=0.611:g=1.0,equalizer=f=14000.0:t=o:w=0.250:g=0.5,equalizer=f=16000.0:t=o:w=0.346:g=0.0,alimiter=l" +
            "imit=0.97:attack=5:release=50:level=disabled",
        "reggae" to
            "volume=volume=-1.5dB,equalizer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=170.0:t=o:w=1.185:g=2.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=1.0,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=0.5,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=1.0,equalizer=f=14000.0:t=o:w=0.250:g=0.5,equalizer=f=16000.0:t=o:w=0.346:g=0.0,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "rock" to
            "volume=volume=-1.5dB,equalizer=f=60.0:t=o:w=1.001:g=2.0,equalizer=f=170.0:t=o:w=1.185:g=1.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=-0.5,equalizer=f=600.0:t=o:w=0.845:g=-1.5,equalizer=f=1000.0:t=o:w=1.161:g=-" +
            "0.5,equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=2.5,equalizer=f=12000.0:t=" +
            "o:w=0.611:g=2.0,equalizer=f=14000.0:t=o:w=0.250:g=1.5,equalizer=f=16000.0:t=o:w=0.346:g=1.0,alimiter" +
            "=limit=0.97:attack=5:release=50:level=disabled",
        "ska" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=1.5,equalizer=f=170.0:t=o:w=1.185:g=1.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=0.5,equalizer=f=1000.0:t=o:w=1.161:g=1.0" +
            ",equalizer=f=3000.0:t=o:w=1.292:g=1.5,equalizer=f=6000.0:t=o:w=1.000:g=2.0,equalizer=f=12000.0:t=o:w" +
            "=0.611:g=2.0,equalizer=f=14000.0:t=o:w=0.250:g=1.5,equalizer=f=16000.0:t=o:w=0.346:g=1.0,alimiter=li" +
            "mit=0.97:attack=5:release=50:level=disabled",
        "soft" to
            "volume=volume=-0.5dB,equalizer=f=60.0:t=o:w=1.001:g=1.0,equalizer=f=170.0:t=o:w=1.185:g=0.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=-0.5,equalizer=f=1000.0:t=o:w=1.161:g=-0" +
            ".5,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=0.5,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=1.0,equalizer=f=14000.0:t=o:w=0.250:g=0.5,equalizer=f=16000.0:t=o:w=0.346:g=0.0,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "softrock" to
            "volume=volume=-1.0dB,equalizer=f=60.0:t=o:w=1.001:g=1.5,equalizer=f=170.0:t=o:w=1.185:g=1.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=0.5,equalizer=f=600.0:t=o:w=0.845:g=0.0,equalizer=f=1000.0:t=o:w=1.161:g=0.0" +
            ",equalizer=f=3000.0:t=o:w=1.292:g=1.0,equalizer=f=6000.0:t=o:w=1.000:g=1.5,equalizer=f=12000.0:t=o:w" +
            "=0.611:g=1.5,equalizer=f=14000.0:t=o:w=0.250:g=1.0,equalizer=f=16000.0:t=o:w=0.346:g=0.5,alimiter=li" +
            "mit=0.97:attack=5:release=50:level=disabled",
        "techno" to
            "volume=volume=-2.0dB,equalizer=f=60.0:t=o:w=1.001:g=4.0,equalizer=f=170.0:t=o:w=1.185:g=3.0,equalize" +
            "r=f=310.0:t=o:w=0.910:g=1.0,equalizer=f=600.0:t=o:w=0.845:g=-1.0,equalizer=f=1000.0:t=o:w=1.161:g=-1" +
            ".0,equalizer=f=3000.0:t=o:w=1.292:g=0.5,equalizer=f=6000.0:t=o:w=1.000:g=2.5,equalizer=f=12000.0:t=o" +
            ":w=0.611:g=3.5,equalizer=f=14000.0:t=o:w=0.250:g=3.0,equalizer=f=16000.0:t=o:w=0.346:g=1.5,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "fmradio" to
            "volume=volume=-2.0dB,highpass=f=40,lowpass=f=15000,equalizer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=17" +
            "0.0:t=o:w=1.185:g=2.0,equalizer=f=310.0:t=o:w=0.910:g=-1.0,equalizer=f=600.0:t=o:w=0.845:g=-1.5,equa" +
            "lizer=f=1000.0:t=o:w=1.161:g=0.0,equalizer=f=3000.0:t=o:w=1.292:g=2.0,equalizer=f=6000.0:t=o:w=1.000" +
            ":g=3.0,equalizer=f=12000.0:t=o:w=0.611:g=1.5,equalizer=f=14000.0:t=o:w=0.250:g=-2.0,equalizer=f=1600" +
            "0.0:t=o:w=0.346:g=-4.0,acompressor=threshold=0.089:ratio=4:attack=5:release=60:knee=4:makeup=2.8,ali" +
            "miter=limit=0.97:attack=5:release=50:level=disabled",
        "fmradiowarm" to
            "volume=volume=-2.0dB,highpass=f=30,lowpass=f=15000,equalizer=f=60.0:t=o:w=1.001:g=3.5,equalizer=f=17" +
            "0.0:t=o:w=1.185:g=3.0,equalizer=f=310.0:t=o:w=0.910:g=1.5,equalizer=f=600.0:t=o:w=0.845:g=0.0,equali" +
            "zer=f=1000.0:t=o:w=1.161:g=-0.5,equalizer=f=3000.0:t=o:w=1.292:g=0.5,equalizer=f=6000.0:t=o:w=1.000:" +
            "g=1.0,equalizer=f=12000.0:t=o:w=0.611:g=0.5,equalizer=f=14000.0:t=o:w=0.250:g=-1.5,equalizer=f=16000" +
            ".0:t=o:w=0.346:g=-3.0,acompressor=threshold=0.125:ratio=2.5:attack=25:release=250:knee=6:makeup=2,al" +
            "imiter=limit=0.97:attack=5:release=50:level=disabled",
        "amradio" to
            "volume=volume=-2.0dB,highpass=f=150,highpass=f=150,lowpass=f=4500,lowpass=f=4500,pan=stereo|c0=0.5*c" +
            "0+0.5*c1|c1=0.5*c0+0.5*c1,equalizer=f=60.0:t=o:w=1.001:g=-4.0,equalizer=f=170.0:t=o:w=1.185:g=-2.0,e" +
            "qualizer=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=2.0,equalizer=f=1000.0:t=o:w=1.16" +
            "1:g=3.0,equalizer=f=3000.0:t=o:w=1.292:g=2.0,equalizer=f=6000.0:t=o:w=1.000:g=-2.0,equalizer=f=12000" +
            ".0:t=o:w=0.611:g=-4.0,equalizer=f=14000.0:t=o:w=0.250:g=-4.0,equalizer=f=16000.0:t=o:w=0.346:g=-4.0," +
            "acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5,alimiter=limit=0.97:attack=" +
            "5:release=50:level=disabled",
        "telephone" to
            "volume=volume=-2.0dB,highpass=f=300,highpass=f=300,lowpass=f=3400,lowpass=f=3400,pan=stereo|c0=0.5*c" +
            "0+0.5*c1|c1=0.5*c0+0.5*c1,equalizer=f=60.0:t=o:w=1.001:g=-4.0,equalizer=f=170.0:t=o:w=1.185:g=-4.0,e" +
            "qualizer=f=310.0:t=o:w=0.910:g=-2.0,equalizer=f=600.0:t=o:w=0.845:g=2.0,equalizer=f=1000.0:t=o:w=1.1" +
            "61:g=4.0,equalizer=f=3000.0:t=o:w=1.292:g=2.0,equalizer=f=6000.0:t=o:w=1.000:g=-4.0,equalizer=f=1200" +
            "0.0:t=o:w=0.611:g=-4.0,equalizer=f=14000.0:t=o:w=0.250:g=-4.0,equalizer=f=16000.0:t=o:w=0.346:g=-4.0" +
            ",acompressor=threshold=0.1:ratio=3:attack=5:release=100:knee=4:makeup=2,alimiter=limit=0.97:attack=5" +
            ":release=50:level=disabled",
        "vinyl" to
            "volume=volume=-1.5dB,highpass=f=40,lowpass=f=9000,equalizer=f=60.0:t=o:w=1.001:g=1.0,equalizer=f=170" +
            ".0:t=o:w=1.185:g=2.0,equalizer=f=310.0:t=o:w=0.910:g=1.5,equalizer=f=600.0:t=o:w=0.845:g=0.5,equaliz" +
            "er=f=1000.0:t=o:w=1.161:g=0.0,equalizer=f=3000.0:t=o:w=1.292:g=-0.5,equalizer=f=6000.0:t=o:w=1.000:g" +
            "=-1.5,equalizer=f=12000.0:t=o:w=0.611:g=-3.0,equalizer=f=14000.0:t=o:w=0.250:g=-4.0,equalizer=f=1600" +
            "0.0:t=o:w=0.346:g=-4.0,alimiter=limit=0.97:attack=5:release=50:level=disabled",
        "neighborparty" to
            "volume=volume=-4.0dB,lowpass=f=350,lowpass=f=350,pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1,equali" +
            "zer=f=60.0:t=o:w=1.001:g=3.0,equalizer=f=170.0:t=o:w=1.185:g=2.0,equalizer=f=310.0:t=o:w=0.910:g=0.0" +
            ",equalizer=f=600.0:t=o:w=0.845:g=-2.0,equalizer=f=1000.0:t=o:w=1.161:g=-4.0,equalizer=f=3000.0:t=o:w" +
            "=1.292:g=-4.0,equalizer=f=6000.0:t=o:w=1.000:g=-4.0,equalizer=f=12000.0:t=o:w=0.611:g=-4.0,equalizer" +
            "=f=14000.0:t=o:w=0.250:g=-4.0,equalizer=f=16000.0:t=o:w=0.346:g=-4.0,aecho=0.8:0.6:45:0.35,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled",
        "carsound" to
            "volume=volume=-3.0dB,bass=g=8:f=70:w=0.8,equalizer=f=60.0:t=o:w=1.001:g=4.0,equalizer=f=170.0:t=o:w=" +
            "1.185:g=3.0,equalizer=f=310.0:t=o:w=0.910:g=0.0,equalizer=f=600.0:t=o:w=0.845:g=-2.0,equalizer=f=100" +
            "0.0:t=o:w=1.161:g=-1.5,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=1.0,equ" +
            "alizer=f=12000.0:t=o:w=0.611:g=1.5,equalizer=f=14000.0:t=o:w=0.250:g=1.0,equalizer=f=16000.0:t=o:w=0" +
            ".346:g=0.0,acompressor=threshold=0.1:ratio=4:attack=10:release=150:knee=4:makeup=2,alimiter=limit=0." +
            "97:attack=5:release=50:level=disabled",
    )

    private val windowsCustomEqualizer =
        "volume=volume=-6.0dB,equalizer=f=60.0:t=o:w=1.001:g=6.0,equalizer=f=170.0:t=o:w=1.185:g=2.5,equalize" +
            "r=f=310.0:t=o:w=0.910:g=-3.0,equalizer=f=600.0:t=o:w=0.845:g=0.0,equalizer=f=1000.0:t=o:w=1.161:g=0." +
            "0,equalizer=f=3000.0:t=o:w=1.292:g=0.0,equalizer=f=6000.0:t=o:w=1.000:g=0.0,equalizer=f=12000.0:t=o:" +
            "w=0.611:g=0.0,equalizer=f=14000.0:t=o:w=0.250:g=0.0,equalizer=f=16000.0:t=o:w=0.346:g=12.0,alimiter=" +
            "limit=0.97:attack=5:release=50:level=disabled"

    private val windowsEffect = mapOf(
        "8d" to
            "aformat=sample_rates=48000:channel_layouts=stereo:sample_fmts=fltp,volume=-6dB,asetnsamples=n=512:p=" +
            "0,asplit=2[direct][wet];[direct]channelsplit=channel_layout=stereo[s0][s1];[s0]acrossover=split=160 " +
            "750 2600 6500:order=4th[s0bass][s0b0][s0b1][s0b2][s0b3];[s0bass]volume=6dB,adelay=16S[bass0];[s0b1]a" +
            "delay=16S,asplit=2[s0b1l][s0b1r];[s0b1l]volume=volume='exp(-0.51808*sin((0.502655*if(isnan(t),0,t)-0" +
            ".349066))-0.31085*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)-0.17269*(cos((0.502655*if(isnan(t" +
            "),0,t)-0.349066))-0.4))':eval=frame:precision=float[s0b1lo];[s0b1r]volume=volume='exp(0.51808*sin((0" +
            ".502655*if(isnan(t),0,t)-0.349066))-0.31085*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)-0.17269" +
            "*(cos((0.502655*if(isnan(t),0,t)-0.349066))-0.4))':eval=frame:precision=float[s0b1ro];[s0b2]adelay=1" +
            "6S,asplit=2[s0b2l][s0b2r];[s0b2l]volume=volume='exp(-0.80590*sin((0.502655*if(isnan(t),0,t)-0.349066" +
            "))-0.48354*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)+0.51808*(cos((0.502655*if(isnan(t),0,t)-" +
            "0.349066))-0.4))':eval=frame:precision=float[s0b2lo];[s0b2r]volume=volume='exp(0.80590*sin((0.502655" +
            "*if(isnan(t),0,t)-0.349066))-0.48354*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)+0.51808*(cos((" +
            "0.502655*if(isnan(t),0,t)-0.349066))-0.4))':eval=frame:precision=float[s0b2ro];[s0b3]adelay=16S,aspl" +
            "it=2[s0b3l][s0b3r];[s0b3l]volume=volume='exp(-1.09373*sin((0.502655*if(isnan(t),0,t)-0.349066))-0.65" +
            "624*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)+0.57565*(cos((0.502655*if(isnan(t),0,t)-0.34906" +
            "6))-0.4))':eval=frame:precision=float[s0b3lo];[s0b3r]volume=volume='exp(1.09373*sin((0.502655*if(isn" +
            "an(t),0,t)-0.349066))-0.65624*pow(sin((0.502655*if(isnan(t),0,t)-0.349066)),2)+0.57565*(cos((0.50265" +
            "5*if(isnan(t),0,t)-0.349066))-0.4))':eval=frame:precision=float[s0b3ro];[s0b0]asplit=5[s0t0][s0t1][s" +
            "0t2][s0t3][s0t4];[s0t0]volume=volume='max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)-0.349066))+" +
            "2))':eval=frame:precision=float[s0w0];[s0t1]volume=volume='max(0,1-abs(1.93750*sin((0.502655*if(isna" +
            "n(t),0,t)-0.349066))+1))':eval=frame:precision=float[s0w1];[s0t2]volume=volume='max(0,1-abs(1.93750*" +
            "sin((0.502655*if(isnan(t),0,t)-0.349066))+0))':eval=frame:precision=float[s0w2];[s0t3]volume=volume=" +
            "'max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)-0.349066))-1))':eval=frame:precision=float[s0w3]" +
            ";[s0t4]volume=volume='max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)-0.349066))-2))':eval=frame:" +
            "precision=float[s0w4];[s1]acrossover=split=160 750 2600 6500:order=4th[s1bass][s1b0][s1b1][s1b2][s1b" +
            "3];[s1bass]volume=6dB,adelay=16S[bass1];[s1b1]adelay=16S,asplit=2[s1b1l][s1b1r];[s1b1l]volume=volume" +
            "='exp(-0.51808*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.31085*pow(sin((0.502655*if(isnan(t),0,t)+" +
            "0.349066)),2)-0.17269*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':eval=frame:precision=float[s" +
            "1b1lo];[s1b1r]volume=volume='exp(0.51808*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.31085*pow(sin((" +
            "0.502655*if(isnan(t),0,t)+0.349066)),2)-0.17269*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':ev" +
            "al=frame:precision=float[s1b1ro];[s1b2]adelay=16S,asplit=2[s1b2l][s1b2r];[s1b2l]volume=volume='exp(-" +
            "0.80590*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.48354*pow(sin((0.502655*if(isnan(t),0,t)+0.34906" +
            "6)),2)+0.51808*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':eval=frame:precision=float[s1b2lo];" +
            "[s1b2r]volume=volume='exp(0.80590*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.48354*pow(sin((0.50265" +
            "5*if(isnan(t),0,t)+0.349066)),2)+0.51808*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':eval=fram" +
            "e:precision=float[s1b2ro];[s1b3]adelay=16S,asplit=2[s1b3l][s1b3r];[s1b3l]volume=volume='exp(-1.09373" +
            "*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.65624*pow(sin((0.502655*if(isnan(t),0,t)+0.349066)),2)+" +
            "0.57565*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':eval=frame:precision=float[s1b3lo];[s1b3r]" +
            "volume=volume='exp(1.09373*sin((0.502655*if(isnan(t),0,t)+0.349066))-0.65624*pow(sin((0.502655*if(is" +
            "nan(t),0,t)+0.349066)),2)+0.57565*(cos((0.502655*if(isnan(t),0,t)+0.349066))-0.4))':eval=frame:preci" +
            "sion=float[s1b3ro];[s1b0]asplit=5[s1t0][s1t1][s1t2][s1t3][s1t4];[s1t0]volume=volume='max(0,1-abs(1.9" +
            "3750*sin((0.502655*if(isnan(t),0,t)+0.349066))+2))':eval=frame:precision=float[s1w0];[s1t1]volume=vo" +
            "lume='max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)+0.349066))+1))':eval=frame:precision=float[" +
            "s1w1];[s1t2]volume=volume='max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)+0.349066))+0))':eval=f" +
            "rame:precision=float[s1w2];[s1t3]volume=volume='max(0,1-abs(1.93750*sin((0.502655*if(isnan(t),0,t)+0" +
            ".349066))-1))':eval=frame:precision=float[s1w3];[s1t4]volume=volume='max(0,1-abs(1.93750*sin((0.5026" +
            "55*if(isnan(t),0,t)+0.349066))-2))':eval=frame:precision=float[s1w4];[s0w0][s1w0]amix=inputs=2:norma" +
            "lize=0,asplit=2[k0l][k0r];[k0l]adelay=0S[k0lo];[k0r]adelay=32S[k0ro];[s0w1][s1w1]amix=inputs=2:norma" +
            "lize=0,asplit=2[k1l][k1r];[k1l]adelay=8S[k1lo];[k1r]adelay=24S[k1ro];[s0w2][s1w2]amix=inputs=2:norma" +
            "lize=0,asplit=2[k2l][k2r];[k2l]adelay=16S[k2lo];[k2r]adelay=16S[k2ro];[s0w3][s1w3]amix=inputs=2:norm" +
            "alize=0,asplit=2[k3l][k3r];[k3l]adelay=24S[k3lo];[k3r]adelay=8S[k3ro];[s0w4][s1w4]amix=inputs=2:norm" +
            "alize=0,asplit=2[k4l][k4r];[k4l]adelay=32S[k4lo];[k4r]adelay=0S[k4ro];[k0lo][k1lo][k2lo][k3lo][k4lo]" +
            "amix=inputs=5:normalize=0,volume=1.5dB,volume=volume='exp(-0.17269*sin((0.502655*if(isnan(t),0,t)+0." +
            "000000))-0.10362*pow(sin((0.502655*if(isnan(t),0,t)+0.000000)),2)+0.00000*(cos((0.502655*if(isnan(t)" +
            ",0,t)+0.000000))-0.4))':eval=frame:precision=float[lowl];[k0ro][k1ro][k2ro][k3ro][k4ro]amix=inputs=5" +
            ":normalize=0,volume=1.5dB,volume=volume='exp(0.17269*sin((0.502655*if(isnan(t),0,t)+0.000000))-0.103" +
            "62*pow(sin((0.502655*if(isnan(t),0,t)+0.000000)),2)+0.00000*(cos((0.502655*if(isnan(t),0,t)+0.000000" +
            "))-0.4))':eval=frame:precision=float[lowr];[wet]pan=mono|c0=0.5*c0+0.5*c1,asplit=2[wl][wr];[wl]volum" +
            "e=volume='0.5*(1-0.3*cos((0.502655*if(isnan(t),0,t)+0.000000))+0.15*sin((0.502655*if(isnan(t),0,t)+0" +
            ".000000)))':eval=frame:precision=float[vl];anoisesrc=r=48000:d=0.9:c=white:seed=11,highpass=f=150,lo" +
            "wpass=f=2500,aeval='val(0)*1.0*exp(-7.5*t)*min(1,t/0.012)':c=same[nl0];anoisesrc=r=48000:d=0.9:c=whi" +
            "te:seed=37,highpass=f=2500,lowpass=f=9000,aeval='val(0)*0.5*exp(-14.0*t)*min(1,t/0.012)':c=same[nl1]" +
            ";[nl0][nl1]amix=inputs=2:normalize=0,aformat=sample_fmts=fltp:channel_layouts=mono[irl];[vl][irl]afi" +
            "r=dry=1:wet=1:irnorm=2:minp=2048:maxp=8192[rooml];[wr]volume=volume='0.5*(1-0.3*cos((0.502655*if(isn" +
            "an(t),0,t)+0.000000))-0.15*sin((0.502655*if(isnan(t),0,t)+0.000000)))':eval=frame:precision=float[vr" +
            "];anoisesrc=r=48000:d=0.9:c=white:seed=23,highpass=f=150,lowpass=f=2500,aeval='val(0)*1.0*exp(-7.5*t" +
            ")*min(1,t/0.012)':c=same[nr0];anoisesrc=r=48000:d=0.9:c=white:seed=41,highpass=f=2500,lowpass=f=9000" +
            ",aeval='val(0)*0.5*exp(-14.0*t)*min(1,t/0.012)':c=same[nr1];[nr0][nr1]amix=inputs=2:normalize=0,afor" +
            "mat=sample_fmts=fltp:channel_layouts=mono[irr];[vr][irr]afir=dry=1:wet=1:irnorm=2:minp=2048:maxp=819" +
            "2[roomr];[bass0][s0b1lo][s0b2lo][s0b3lo][s1b1lo][s1b2lo][s1b3lo][lowl][rooml]amix=inputs=9:normalize" +
            "=0,aformat=channel_layouts=mono[earl];[s0b1ro][s0b2ro][s0b3ro][bass1][s1b1ro][s1b2ro][s1b3ro][lowr][" +
            "roomr]amix=inputs=9:normalize=0,aformat=channel_layouts=mono[earr];[earl][earr]join=inputs=2:channel" +
            "_layout=stereo,alimiter=limit=0.97:attack=5:release=50:level=disabled",
        "hall" to
            "aecho=0.8:0.85:60|90|130:0.35|0.25|0.15",
        "cinema" to
            "aformat=sample_rates=48000:sample_fmts=fltp,asplit=6[screen][front][sides][rear][cross][room];[scree" +
            "n]pan=stereo|FL=0.79*FL+0.72*FC+0.40*LFE|FR=0.79*FR+0.72*FC+0.40*LFE[direct];[front]pan=stereo|FL=0." +
            "14*FR|FR=0.14*FL,lowpass=f=2200,adelay=0.30:all=1[front_far];[sides]pan=stereo|FL=0.80*SL|FR=0.80*SR" +
            ",lowpass=f=7500[side_near];[rear]pan=stereo|FL=0.77*BL+0.42*BC|FR=0.77*BR+0.42*BC,lowpass=f=3900,ade" +
            "lay=2:all=1[rear_near];[cross]pan=stereo|FL=0.24*SR+0.29*BR+0.12*BC|FR=0.24*SL+0.29*BL+0.12*BC,lowpa" +
            "ss=f=1700,adelay=0.65:all=1[surround_far];[room]pan=stereo|FL=0.46*FL-0.38*FR+0.08*FC+0.38*SL+0.42*B" +
            "L+0.18*BC|FR=0.46*FR-0.38*FL+0.08*FC+0.38*SR+0.42*BR+0.18*BC,highpass=f=170,adelay=8|12[room_send];a" +
            "noisesrc=r=48000:d=0.55:c=white:seed=11,highpass=f=150,lowpass=f=2500,aeval='val(0)*1.0*exp(-7.5*t)*" +
            "min(1,t/0.018)':c=same[nl0];anoisesrc=r=48000:d=0.55:c=white:seed=37,highpass=f=2500,lowpass=f=9000," +
            "aeval='val(0)*0.5*exp(-14.0*t)*min(1,t/0.018)':c=same[nl1];[nl0][nl1]amix=inputs=2:normalize=0,aform" +
            "at=sample_fmts=fltp:channel_layouts=mono[irl];anoisesrc=r=48000:d=0.55:c=white:seed=23,highpass=f=15" +
            "0,lowpass=f=2500,aeval='val(0)*1.0*exp(-7.5*t)*min(1,t/0.018)':c=same[nr0];anoisesrc=r=48000:d=0.55:" +
            "c=white:seed=41,highpass=f=2500,lowpass=f=9000,aeval='val(0)*0.5*exp(-14.0*t)*min(1,t/0.018)':c=same" +
            "[nr1];[nr0][nr1]amix=inputs=2:normalize=0,aformat=sample_fmts=fltp:channel_layouts=mono[irr];[irl][i" +
            "rr]join=inputs=2:channel_layout=stereo:map=0.0-FL|1.0-FR[room_ir];[room_send][room_ir]afir=irnorm=2:" +
            "irlink=0:minp=512:maxp=8192,volume=0.65[reflections];[direct][front_far][side_near][rear_near][surro" +
            "und_far][reflections]amix=inputs=6:duration=first:normalize=0,alimiter=limit=0.95:attack=3:release=6" +
            "0:level=0:latency=1",
    )

    private val windowsNormalization = "dynaudnorm=f=100:g=51:p=0.9:m=8:r=0.2"

    private val windowsCompressor = mapOf(
        "light" to "acompressor=threshold=0.178:ratio=2:attack=20:release=250:knee=6:makeup=1.6,alimiter=limit=0.97:attack=5:release=50:level=disabled",
        "strong" to "acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5,alimiter=limit=0.97:attack=5:release=50:level=disabled",
        "night" to "acompressor=threshold=0.016:ratio=6:attack=10:release=400:knee=8:makeup=6,alimiter=limit=0.97:attack=5:release=50:level=disabled",
    )
}
