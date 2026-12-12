from __future__ import annotations

from array import array
import importlib
import pathlib
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from unittest.mock import patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

import player  # noqa: E402

_NEEDED_MODULES = (
    "player.equalizer.backend",
    "player.equalizer.cinema",
    "player.equalizer.dynamics",
    "player.equalizer.effects",
    "player.equalizer.loudness",
    "player.equalizer.spatial",
    "player.save_copy.capabilities",
    "player.save_copy.effects",
    "player.save_copy.filters",
    "player.save_copy.naming",
    "player.save_copy.plan",
    "player.save_copy.runner",
)


def _import_without_wx():
    """Carrega os submódulos do equalizador sem o ``__init__`` dele, que puxa o wx.

    Com o wx instalado (Windows), o pacote de verdade é usado. Sem ele, um pacote
    vazio no lugar de ``player.equalizer`` deixa os submódulos sem wx carregarem;
    depois ele sai, para os outros testes verem o mesmo de sempre.
    """
    try:
        importlib.import_module("player.equalizer")
    except ImportError:
        stub = types.ModuleType("player.equalizer")
        stub.__path__ = [str(SRC_ROOT / "player" / "equalizer")]
        sys.modules["player.equalizer"] = stub
        try:
            for name in _NEEDED_MODULES:
                importlib.import_module(name)
        finally:
            if sys.modules.get("player.equalizer") is stub:
                del sys.modules["player.equalizer"]
            if getattr(player, "equalizer", None) is stub:
                delattr(player, "equalizer")
    return {name: importlib.import_module(name) for name in _NEEDED_MODULES}


_MODULES = _import_without_wx()
backend = _MODULES["player.equalizer.backend"]
cinema = _MODULES["player.equalizer.cinema"]
dynamics = _MODULES["player.equalizer.dynamics"]
eq_effects = _MODULES["player.equalizer.effects"]
spatial = _MODULES["player.equalizer.spatial"]
capabilities = _MODULES["player.save_copy.capabilities"]
effects = _MODULES["player.save_copy.effects"]
filters = _MODULES["player.save_copy.filters"]
naming = _MODULES["player.save_copy.naming"]
plan = _MODULES["player.save_copy.plan"]
save_runner = _MODULES["player.save_copy.runner"]

from player.convert.probe import MediaInfo, StreamInfo, parse_probe_output  # noqa: E402
from player.convert.runner import ConversionCancelled  # noqa: E402
from player.replaygain import REPLAYGAIN_ALBUM, REPLAYGAIN_OFF, REPLAYGAIN_TRACK  # noqa: E402

EffectSnapshot = effects.EffectSnapshot
ALL = effects.EFFECT_IDS


def _equalizer_chain(builtin_key=None):
    catalog = backend.load_equalizer_catalog()
    presets = catalog.builtin_presets
    preset = next((item for item in presets if item.builtin_key == builtin_key), presets[1])
    return backend.build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz)


def _info(*streams, duration=10.0, bit_rate=0, tags=()):
    return MediaInfo(duration_seconds=duration, streams=tuple(streams), bit_rate=bit_rate, tags=tuple(tags))


MP3 = StreamInfo(0, "audio", "mp3", sample_rate=44100, bit_rate=256000, sample_fmt="fltp")
COVER = StreamInfo(1, "video", "mjpeg", attached_pic=True)
FLAC = StreamInfo(0, "audio", "flac", sample_rate=96000, sample_fmt="s32", bits_per_raw_sample=24)
H264 = StreamInfo(0, "video", "h264")
AAC = StreamInfo(1, "audio", "aac", sample_rate=48000, bit_rate=160000, sample_fmt="fltp")
AAC_2 = StreamInfo(2, "audio", "aac", sample_rate=48000, bit_rate=96000)
SUBRIP = StreamInfo(3, "subtitle", "subrip")
MOV_TEXT = StreamInfo(3, "subtitle", "mov_text")


def _pairs(command, flag):
    return [command[i + 1] for i, item in enumerate(command) if item == flag]


def _command(source, info, snapshot, selected=ALL, output=None, **kwargs):
    output = output or f"C:\\out\\copia.{plan.output_extension(source, info)}"
    return plan.build_save_copy_command("ffmpeg", source, info, snapshot, selected, output, **kwargs)


class EffectSnapshotTests(unittest.TestCase):
    def test_a_neutral_snapshot_changes_nothing(self):
        self.assertEqual(effects.active_effects(EffectSnapshot()), ())

    def test_active_effects_come_in_a_stable_order(self):
        snapshot = EffectSnapshot(
            pitch_semitones=-1,
            speed=0.75,
            equalizer_chain=_equalizer_chain(),
            special_effect="hall",
            normalization=True,
            compressor_mode="night",
            replaygain_mode=REPLAYGAIN_ALBUM,
        )
        self.assertEqual(effects.active_effects(snapshot), ALL)

    def test_off_values_are_not_active(self):
        snapshot = EffectSnapshot(speed=1.0, special_effect="none", compressor_mode=dynamics.COMPRESSOR_OFF)
        self.assertEqual(effects.active_effects(snapshot), ())
        self.assertEqual(EffectSnapshot().compressor_mode, dynamics.COMPRESSOR_OFF)
        self.assertEqual(EffectSnapshot().replaygain_mode, REPLAYGAIN_OFF)

    def test_selection_keeps_only_active_known_effects_in_order(self):
        snapshot = EffectSnapshot(pitch_semitones=3, compressor_mode="light")
        selected = ["compressor", "speed", "karaoke", "pitch"]
        self.assertEqual(effects.effective_selection(snapshot, selected), ("pitch", "compressor"))


class UnwrapMpvFilterTests(unittest.TestCase):
    def test_bracketed_lavfi_from_the_equalizer(self):
        chain = _equalizer_chain()
        text = filters.unwrap_mpv_filter(chain)
        self.assertTrue(text.startswith("volume=volume="))
        self.assertTrue(text.endswith("alimiter=limit=0.97:attack=5:release=50:level=disabled"))
        self.assertNotIn("lavfi", text)

    def test_labelled_lavfi(self):
        self.assertEqual(filters.unwrap_mpv_filter("@autodj_mix:lavfi=[volume=0.5,afade=t=in]"), "volume=0.5,afade=t=in")

    def test_length_prefixed_graphs_are_restored_byte_for_byte(self):
        self.assertEqual(filters.unwrap_mpv_filter(eq_effects.build_mpv_effect_filter("8d")), spatial.build_8d_graph())
        self.assertEqual(
            filters.unwrap_mpv_filter(eq_effects.build_mpv_effect_filter("cinema")), cinema.build_cinema_graph()
        )

    def test_hall_normalization_and_compressor_are_plain_chains(self):
        for mpv_filter in (
            eq_effects.build_mpv_effect_filter("hall"),
            backend.build_mpv_normalization_filter(True),
            dynamics.build_mpv_compressor_filter("strong"),
        ):
            text = filters.unwrap_mpv_filter(mpv_filter)
            self.assertFalse(filters.is_complex_graph(text), text)
            self.assertNotIn("lavfi", text)

    def test_splitting_keeps_length_prefixed_graphs_whole(self):
        chain = ",".join((_equalizer_chain(), eq_effects.build_mpv_effect_filter("8d"), "lavfi=[dynaudnorm]"))
        parts = filters.split_mpv_chain(chain)
        self.assertEqual(len(parts), 3)
        self.assertEqual(filters.mpv_chain_to_ffmpeg(chain)[1], spatial.build_8d_graph())

    def test_native_mpv_filters_are_refused(self):
        with self.assertRaises(ValueError):
            filters.unwrap_mpv_filter("rubberband=pitch-scale=1.1")


class FilterGraphTests(unittest.TestCase):
    def test_order_matches_the_player(self):
        snapshot = EffectSnapshot(
            pitch_semitones=2,
            speed=1.25,
            equalizer_chain=_equalizer_chain(),
            special_effect="hall",
            normalization=True,
            compressor_mode="light",
        )
        text = filters.build_filter_graph(snapshot, ALL)
        positions = [
            text.index("equalizer=f="),
            text.index("aecho="),
            text.index("dynaudnorm="),
            text.index("acompressor="),
            text.index("rubberband="),
        ]
        self.assertEqual(positions, sorted(positions))
        self.assertEqual(text.count("rubberband="), 1)
        self.assertTrue(text.endswith("rubberband=tempo=1.25:pitch=1.122462:pitchq=quality:channels=together"))

    def test_pitch_only_and_speed_only(self):
        self.assertEqual(
            filters.build_filter_graph(EffectSnapshot(pitch_semitones=-12), ["pitch"]),
            "rubberband=pitch=0.500000:pitchq=quality:channels=together",
        )
        self.assertEqual(
            filters.build_filter_graph(EffectSnapshot(speed=0.5), ["speed"]),
            "rubberband=tempo=0.5:pitchq=quality:channels=together",
        )

    def test_unselected_effects_stay_out(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=1.5, compressor_mode="night")
        self.assertEqual(
            filters.build_filter_graph(snapshot, ["compressor"]),
            filters.unwrap_mpv_filter(dynamics.build_mpv_compressor_filter("night")),
        )

    def test_replaygain_takes_the_place_of_normalization(self):
        snapshot = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_TRACK)
        self.assertEqual(filters.build_filter_graph(snapshot, ALL, replaygain_db=-6.5), "volume=-6.50dB")
        # Sem o ganho no arquivo, a normalização volta, como no player.
        self.assertIn("dynaudnorm", filters.build_filter_graph(snapshot, ALL, replaygain_db=None))
        # O player não normaliza um arquivo com ReplayGain, escolhido ou não na cópia.
        self.assertEqual(filters.build_filter_graph(snapshot, ["normalization"], replaygain_db=-6.5), "")

    def test_replaygain_gain_follows_the_mode(self):
        tags = (
            ("REPLAYGAIN_TRACK_GAIN", "-7.20 dB"),
            ("REPLAYGAIN_TRACK_PEAK", "0.5"),
            ("replaygain_album_gain", "+8.00 dB"),
            ("REPLAYGAIN_ALBUM_PEAK", "0.9"),
        )
        info = _info(MP3, tags=tags)
        self.assertEqual(filters.replaygain_gain_db(info, REPLAYGAIN_TRACK), -7.2)
        # O pico de 0,9 limita o ganho do álbum a cerca de +0,92 dB.
        self.assertEqual(filters.replaygain_gain_db(info, REPLAYGAIN_ALBUM), 0.92)
        self.assertIsNone(filters.replaygain_gain_db(info, REPLAYGAIN_OFF))
        self.assertIsNone(filters.replaygain_gain_db(_info(MP3, tags=(("REPLAYGAIN_ALBUM_GAIN", "-3 dB"),)), REPLAYGAIN_ALBUM))
        self.assertEqual(filters.replaygain_gain_db(_info(MP3, tags=(("R128_TRACK_GAIN", "-512"),)), REPLAYGAIN_TRACK), 3.0)

    def test_graphs_are_wired_to_the_audio_track(self):
        graph = filters.build_filter_graph(EffectSnapshot(special_effect="8d", pitch_semitones=1), ALL)
        self.assertTrue(filters.is_complex_graph(graph))
        wired = filters.wire_complex_graph(graph, 2)
        self.assertTrue(wired.startswith("[0:2]aformat="))
        self.assertTrue(wired.endswith(f"channels=together[{filters.FILTER_OUTPUT_LABEL}]"))
        with self.assertRaises(ValueError):
            filters.wire_complex_graph("[a]volume=1[b]", 0)


class SaveCopyCommandTests(unittest.TestCase):
    def test_linear_chain_uses_af(self):
        snapshot = EffectSnapshot(pitch_semitones=2, special_effect="hall")
        command = _command("C:\\m\\a.mp3", _info(MP3), snapshot)
        self.assertNotIn("-filter_complex", command)
        self.assertEqual(_pairs(command, "-map")[0], "0:0")
        self.assertIn("aecho=", _pairs(command, "-af")[0])

    def test_8d_and_cinema_use_filter_complex(self):
        for effect in ("8d", "cinema"):
            info = _info(H264, AAC, AAC_2)
            command = _command("C:\\m\\v.mkv", info, EffectSnapshot(special_effect=effect, normalization=True))
            graph = _pairs(command, "-filter_complex")[0]
            self.assertTrue(graph.startswith("[0:1]aformat="), effect)
            self.assertTrue(graph.endswith(f"[{filters.FILTER_OUTPUT_LABEL}]"), effect)
            self.assertNotIn("-af", command)
            # Imagem e a primeira faixa de áudio com os efeitos; a segunda fica de fora.
            self.assertEqual(_pairs(command, "-map")[:2], ["0:0", f"[{filters.FILTER_OUTPUT_LABEL}]"])
            self.assertNotIn("0:2", _pairs(command, "-map"))

    def test_lossy_audio_keeps_codec_bitrate_and_sample_rate(self):
        command = _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-c:a"), ["libmp3lame"])
        self.assertEqual(_pairs(command, "-b:a"), ["256k"])
        self.assertEqual(_pairs(command, "-ar"), ["44100"])
        self.assertEqual(_pairs(command, "-id3v2_version"), ["3"])
        self.assertTrue(command[-1].endswith(".mp3"))

    def test_bitrate_falls_back_to_the_file_then_to_a_default(self):
        opus = StreamInfo(0, "audio", "opus", sample_rate=48000)
        command = _command("C:\\m\\a.opus", _info(opus, bit_rate=97000), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-c:a"), ["libopus"])
        self.assertEqual(_pairs(command, "-b:a"), ["97k"])
        # O Opus fica nos 48 kHz dele.
        self.assertEqual(_pairs(command, "-ar"), [])

        video_aac = StreamInfo(1, "audio", "aac", sample_rate=44100)
        command = _command("C:\\m\\v.mp4", _info(H264, video_aac, bit_rate=5_000_000), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-b:a"), ["192k"])

        loud_mp3 = StreamInfo(0, "audio", "mp3", bit_rate=999000)
        command = _command("C:\\m\\a.mp3", _info(loud_mp3), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-b:a"), ["320k"])

    def test_codec_family_follows_the_source(self):
        cases = {
            ("a.m4a", "aac"): "aac",
            ("a.ogg", "vorbis"): "libvorbis",
            ("a.m4a", "alac"): "alac",
            ("a.wav", "pcm_s24le"): "pcm_s24le",
            ("a.wma", "wmav2"): "wmav2",
            ("a.ape", "ape"): "flac",
            ("a.wma", "wmapro"): "wmav2",
        }
        for (name, codec), encoder in cases.items():
            info = _info(StreamInfo(0, "audio", codec, sample_rate=44100))
            command = _command(f"C:\\m\\{name}", info, EffectSnapshot(compressor_mode="light"))
            self.assertEqual(_pairs(command, "-c:a"), [encoder], name)

    def test_lossless_stays_lossless(self):
        command = _command("C:\\m\\a.flac", _info(FLAC), EffectSnapshot(equalizer_chain=_equalizer_chain()))
        self.assertEqual(_pairs(command, "-c:a"), ["flac"])
        self.assertEqual(_pairs(command, "-b:a"), [])
        self.assertEqual(_pairs(command, "-sample_fmt"), ["s32"])
        self.assertEqual(_pairs(command, "-bits_per_raw_sample"), ["24"])
        self.assertEqual(_pairs(command, "-ar"), ["96000"])

        wav = StreamInfo(0, "audio", "pcm_s16le", sample_rate=22050)
        command = _command("C:\\m\\a.wav", _info(wav), EffectSnapshot(speed=2.0))
        self.assertEqual(_pairs(command, "-c:a"), ["pcm_s16le"])
        self.assertEqual(_pairs(command, "-b:a"), [])

    def test_ape_becomes_flac(self):
        info = _info(StreamInfo(0, "audio", "ape", sample_rate=44100))
        self.assertEqual(plan.output_extension("C:\\m\\a.ape", info), "flac")
        self.assertEqual(plan.output_extension("C:\\m\\a.MP3", info), "mp3")

    def test_cover_art_is_kept(self):
        for name in ("a.mp3", "a.m4a", "a.flac"):
            audio = StreamInfo(0, "audio", "mp3" if name.endswith("mp3") else "aac", sample_rate=44100)
            command = _command(f"C:\\m\\{name}", _info(audio, COVER), EffectSnapshot(pitch_semitones=1))
            self.assertIn("0:1", _pairs(command, "-map"), name)
            self.assertEqual(_pairs(command, "-c:v"), ["copy"], name)
            self.assertEqual(_pairs(command, "-disposition:v:0"), ["attached_pic"], name)
        command = _command("C:\\m\\a.ogg", _info(StreamInfo(0, "audio", "vorbis"), COVER), EffectSnapshot(pitch_semitones=1))
        self.assertNotIn("0:1", _pairs(command, "-map"))

    def test_metadata_title_and_key_tags(self):
        command = _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(pitch_semitones=2), title="Música (tom +2)")
        metadata = _pairs(command, "-metadata")
        self.assertEqual(_pairs(command, "-map_metadata"), ["0"])
        self.assertEqual(_pairs(command, "-map_metadata:s:a:0"), ["0:s:0"])
        self.assertIn("title=Música (tom +2)", metadata)
        for tag in ("TKEY=", "initialkey=", "key="):
            self.assertIn(tag, metadata)
        # Só o tom: o ReplayGain continua valendo.
        self.assertNotIn("REPLAYGAIN_TRACK_GAIN=", metadata)

    def test_key_tags_stay_without_pitch_and_replaygain_goes_with_loudness_changes(self):
        command = _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(speed=1.5, compressor_mode="light"))
        metadata = _pairs(command, "-metadata")
        self.assertNotIn("TKEY=", metadata)
        self.assertIn("REPLAYGAIN_TRACK_GAIN=", metadata)
        self.assertIn("R128_TRACK_GAIN=", metadata)
        self.assertEqual(_pairs(command, "-map_chapters"), ["-1"])
        self.assertFalse(any(item.startswith("title=") for item in metadata))

    def test_vorbis_comments_get_the_title_on_the_track(self):
        info = _info(StreamInfo(0, "audio", "vorbis", sample_rate=44100, bit_rate=128000))
        command = _command("C:\\m\\a.ogg", info, EffectSnapshot(pitch_semitones=1), title="T (tom +1)")
        self.assertIn("title=T (tom +1)", _pairs(command, "-metadata:s:a:0"))

    def test_video_is_copied_when_the_speed_does_not_change(self):
        info = _info(H264, AAC, SUBRIP)
        command = _command("C:\\m\\v.mkv", info, EffectSnapshot(pitch_semitones=1, speed=1.5), selected=["pitch"])
        self.assertEqual(_pairs(command, "-c:v"), ["copy"])
        self.assertEqual(_pairs(command, "-map"), ["0:0", "0:1", "0:3", "0:t?"])
        self.assertEqual(_pairs(command, "-c:s"), ["copy"])
        self.assertNotIn("-filter:v", command)
        self.assertEqual(_pairs(command, "-map_chapters"), [])

    def test_video_is_retimed_and_reencoded_when_the_speed_changes(self):
        info = _info(H264, AAC, MOV_TEXT)
        command = _command("C:\\m\\v.mp4", info, EffectSnapshot(speed=1.25), selected=["speed"])
        self.assertEqual(_pairs(command, "-filter:v"), ["setpts=PTS/1.25"])
        self.assertEqual(_pairs(command, "-c:v"), ["libx264"])
        self.assertNotIn("0:3", _pairs(command, "-map"))
        self.assertEqual(_pairs(command, "-c:s"), [])
        self.assertEqual(_pairs(command, "-movflags"), ["+faststart"])

        webm = _info(StreamInfo(0, "video", "vp9"), StreamInfo(1, "audio", "opus", sample_rate=48000))
        command = _command("C:\\m\\v.webm", webm, EffectSnapshot(speed=2.0), selected=["speed"])
        self.assertEqual(_pairs(command, "-c:v"), ["libvpx-vp9"])
        self.assertEqual(_pairs(command, "-c:a"), ["libopus"])

    def test_hevc_in_mp4_is_tagged_and_m4v_is_written_as_mp4(self):
        info = _info(StreamInfo(0, "video", "hevc"), AAC)
        command = _command("C:\\m\\v.m4v", info, EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-tag:v"), ["hvc1"])
        self.assertEqual(_pairs(command, "-f"), ["mp4"])

    def test_nothing_to_do_is_refused(self):
        with self.assertRaises(ValueError):
            _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(pitch_semitones=1), selected=())
        with self.assertRaises(ValueError):
            # ReplayGain ligado num arquivo sem o ganho gravado.
            _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(replaygain_mode=REPLAYGAIN_TRACK))

    def test_audio_track_is_required(self):
        with self.assertRaises(RuntimeError):
            _command("C:\\m\\v.mp4", _info(H264), EffectSnapshot(pitch_semitones=1))


class NamingTests(unittest.TestCase):
    def test_stem_lists_pitch_speed_and_other_effects(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=1.25, compressor_mode="light")
        self.assertEqual(naming.output_stem("/m/Música.mp3", snapshot, ["pitch", "speed"]), "Música (tom +2, 1,25x)")
        self.assertEqual(naming.output_stem("/m/Música.mp3", snapshot, ["pitch", "compressor"]), "Música (tom +2, efeitos)")
        self.assertEqual(naming.output_stem("/m/Música.mp3", snapshot, ["compressor"]), "Música (efeitos)")
        self.assertEqual(naming.output_stem("/m/Música.mp3", EffectSnapshot(pitch_semitones=-3), ALL), "Música (tom -3)")
        self.assertEqual(naming.output_stem("/m/Música.mp3", EffectSnapshot(speed=2.0), ALL), "Música (2x)")
        self.assertEqual(naming.output_stem("/m/Música.mp3", snapshot, ()), "Música")

    def test_title_gets_the_same_suffix(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=0.75)
        self.assertEqual(naming.title_with_suffix("Canção", snapshot, ALL), "Canção (tom +2, 0,75x)")
        self.assertEqual(naming.title_with_suffix("", snapshot, ALL), "")


class RubberbandDetectionTests(unittest.TestCase):
    def setUp(self):
        capabilities.clear_capability_cache()
        self.addCleanup(capabilities.clear_capability_cache)

    def _completed(self, stdout):
        return subprocess.CompletedProcess(["ffmpeg"], 0, stdout=stdout, stderr="")

    def test_listing_is_parsed_and_cached_per_path(self):
        listing = " ... rubberband        A->A       Apply time-stretching and pitch-shifting.\n"
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(listing)) as run:
            self.assertTrue(plan.has_rubberband("C:\\ff\\ffmpeg.exe"))
            self.assertTrue(plan.has_rubberband("C:\\ff\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 1)

        listing = " ... rubberbandx       A->A       Not it.\n ... atempo   A->A  Tempo.\n"
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(listing)):
            self.assertFalse(plan.has_rubberband("D:\\other\\ffmpeg.exe"))

    def test_a_failed_check_is_not_cached(self):
        with patch.object(capabilities.subprocess, "run", side_effect=OSError("missing")) as run:
            self.assertFalse(plan.has_rubberband("C:\\nope\\ffmpeg.exe"))
            self.assertFalse(plan.has_rubberband("C:\\nope\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 2)


class RunSaveCopyTests(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp_dir.cleanup)
        self.directory = pathlib.Path(self.temp_dir.name)
        self.source = self.directory / "Música.mp3"
        self.source.write_bytes(b"fake")
        self.info = _info(MP3, duration=10.0, tags=(("title", "Canção"),))

    def _run(self, snapshot, selected=ALL, *, rubberband=True, run_ffmpeg=None, **kwargs):
        with patch.object(save_runner, "has_rubberband", return_value=rubberband), patch.object(
            save_runner, "probe_media", return_value=self.info
        ), patch.object(save_runner, "run_ffmpeg", side_effect=run_ffmpeg) as runner_mock:
            path = save_runner.run_save_copy(
                self.source, self.directory / "saida", snapshot, selected, ffmpeg_directory=self.directory, **kwargs
            )
        return path, runner_mock

    def test_missing_rubberband_is_explained(self):
        with self.assertRaises(RuntimeError) as raised:
            self._run(EffectSnapshot(pitch_semitones=2), rubberband=False)
        self.assertIn("FFmpeg", str(raised.exception))

    def test_effects_without_rubberband_do_not_need_it(self):
        path, _runner = self._run(EffectSnapshot(pitch_semitones=2, compressor_mode="light"), ["compressor"], rubberband=False)
        self.assertTrue(path.endswith("Música (efeitos).mp3"))

    def test_empty_selection_is_refused(self):
        with self.assertRaises(RuntimeError):
            self._run(EffectSnapshot(pitch_semitones=2), ())
        with self.assertRaises(RuntimeError):
            self._run(EffectSnapshot(), ALL)

    def test_progress_counts_the_output_duration_and_title_gets_the_suffix(self):
        progress = []
        path, runner_mock = self._run(
            EffectSnapshot(pitch_semitones=2, speed=1.25), progress_callback=progress.append
        )
        self.assertEqual(pathlib.Path(path).name, "Música (tom +2, 1,25x).mp3")
        command, duration, callback, _token = runner_mock.call_args.args
        self.assertAlmostEqual(duration, 8.0)
        self.assertEqual(callback, progress.append)
        self.assertIn("title=Canção (tom +2, 1,25x)", _pairs(command, "-metadata"))
        self.assertEqual(command[-1], path)

    def test_an_explicit_title_wins(self):
        _path, runner_mock = self._run(EffectSnapshot(pitch_semitones=2), title="Outro")
        self.assertIn("title=Outro", _pairs(runner_mock.call_args.args[0], "-metadata"))

    def test_failure_leaves_no_partial_file(self):
        def fail(command, *_args):
            pathlib.Path(command[-1]).write_bytes(b"half")
            raise ConversionCancelled("cancelada")

        with self.assertRaises(ConversionCancelled):
            self._run(EffectSnapshot(pitch_semitones=2), run_ffmpeg=fail)
        self.assertEqual(list((self.directory / "saida").iterdir()), [])


def _real_ffmpeg():
    ffmpeg = shutil.which("ffmpeg")
    ffprobe = shutil.which("ffprobe")
    if not ffmpeg or not ffprobe or pathlib.Path(ffmpeg).parent != pathlib.Path(ffprobe).parent:
        return None
    if not capabilities.has_rubberband(ffmpeg):
        return None
    return pathlib.Path(ffmpeg)


_REAL_FFMPEG = _real_ffmpeg()


@unittest.skipIf(_REAL_FFMPEG is None, "ffmpeg with rubberband is not on PATH")
class RealFfmpegSaveCopyTests(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp_dir.cleanup)
        self.directory = pathlib.Path(self.temp_dir.name)

    def _tone(self, name, frequency, seconds):
        path = self.directory / name
        subprocess.run(
            [
                str(_REAL_FFMPEG), "-hide_banner", "-loglevel", "error", "-nostdin",
                "-f", "lavfi", "-i", f"sine=f={frequency}:d={seconds}:r=44100",
                "-ac", "2", "-c:a", "pcm_s16le", str(path),
            ],
            check=True,
            timeout=60,
        )
        return path

    def _samples(self, path):
        decoded = subprocess.run(
            [str(_REAL_FFMPEG), "-hide_banner", "-loglevel", "error", "-nostdin", "-i", str(path),
             "-ac", "1", "-f", "s16le", "-"],
            check=True,
            capture_output=True,
            timeout=60,
        ).stdout
        return array("h", decoded)

    @staticmethod
    def _frequency(samples, sample_rate):
        # Só o miolo, longe das bordas onde o rubberband acomoda o som.
        middle = samples[len(samples) // 4: 3 * len(samples) // 4]
        crossings = sum(1 for before, after in zip(middle, middle[1:]) if (before < 0) != (after < 0))
        return crossings / 2 / (len(middle) / sample_rate)

    def test_pitch_up_an_octave_and_faster(self):
        source = self._tone("tom.wav", 440, 4)
        output = save_runner.run_save_copy(
            source,
            self.directory / "saida",
            EffectSnapshot(pitch_semitones=12, speed=1.25),
            ["pitch", "speed"],
            ffmpeg_directory=_REAL_FFMPEG.parent,
        )
        self.assertEqual(pathlib.Path(output).name, "tom (tom +12, 1,25x).wav")
        samples = self._samples(output)
        self.assertAlmostEqual(len(samples) / 44100, 4 / 1.25, delta=0.1)
        self.assertAlmostEqual(self._frequency(samples, 44100), 880, delta=15)

    def test_every_equalizer_preset_and_plain_effect_runs(self):
        source = self._tone("curto.wav", 440, 0.5)
        catalog = backend.load_equalizer_catalog()
        snapshots = [
            EffectSnapshot(equalizer_chain=backend.build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz))
            for preset in catalog.builtin_presets
        ]
        snapshots.append(EffectSnapshot(special_effect="hall", normalization=True))
        snapshots.extend(EffectSnapshot(compressor_mode=mode) for mode in dynamics.COMPRESSOR_MODES[1:])
        for snapshot in snapshots:
            output = save_runner.run_save_copy(
                source, self.directory / "lote", snapshot, ALL, ffmpeg_directory=_REAL_FFMPEG.parent
            )
            self.assertTrue(pathlib.Path(output).stat().st_size > 0, snapshot)


class ProbeExtrasTests(unittest.TestCase):
    def test_sample_rate_bitrate_and_tags_are_read_defensively(self):
        info = parse_probe_output(
            """{
              "streams": [
                {"index": 0, "codec_type": "audio", "codec_name": "vorbis", "sample_rate": "44100",
                 "bit_rate": "N/A", "sample_fmt": "fltp", "tags": {"TITLE": "Faixa", "REPLAYGAIN_TRACK_GAIN": "-2 dB"}},
                {"index": 1, "codec_type": "audio", "codec_name": "aac", "sample_rate": "x", "bit_rate": "128000",
                 "tags": {"title": "Outra"}}
              ],
              "format": {"duration": "3.5", "bit_rate": "130000", "tags": {"artist": "Alguém"}}
            }"""
        )
        first, second = info.audio_streams
        self.assertEqual((first.sample_rate, first.bit_rate, first.sample_fmt), (44100, 0, "fltp"))
        self.assertEqual((second.sample_rate, second.bit_rate), (0, 128000))
        self.assertEqual(info.bit_rate, 130000)
        self.assertEqual(info.tag("title"), "Faixa")
        self.assertEqual(info.tag("ARTIST"), "Alguém")
        self.assertEqual(info.tag("replaygain_track_gain"), "-2 dB")
        self.assertEqual(info.tag("missing"), "")


if __name__ == "__main__":
    unittest.main()
