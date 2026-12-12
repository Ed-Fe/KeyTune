from __future__ import annotations

from array import array
import dataclasses
import base64
import importlib
import importlib.util
import json
import os
import pathlib
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time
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
    "player.save_copy.labels",
    "player.save_copy.naming",
    "player.save_copy.ogg_cover",
    "player.save_copy.output_file",
    "player.save_copy.plan",
    "player.save_copy.runner",
    "player.save_copy.snapshot",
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
labels = _MODULES["player.save_copy.labels"]
naming = _MODULES["player.save_copy.naming"]
ogg_cover = _MODULES["player.save_copy.ogg_cover"]
output_file = _MODULES["player.save_copy.output_file"]
plan = _MODULES["player.save_copy.plan"]
save_runner = _MODULES["player.save_copy.runner"]
snapshot_module = _MODULES["player.save_copy.snapshot"]

from player import process_control  # noqa: E402
from player.convert import probe as probe_module  # noqa: E402
from player.convert.probe import MediaInfo, StreamInfo, parse_probe_output  # noqa: E402
from player.convert.runner import ConversionCancelled  # noqa: E402
from player.process_control import CancelToken  # noqa: E402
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
            media_has_replaygain=True,
        )
        # O ReplayGain da mídia toma o lugar da normalização, como no player.
        self.assertEqual(effects.active_effects(snapshot), tuple(e for e in ALL if e != "normalization"))

    def test_replaygain_counts_only_on_media_that_has_it(self):
        on_untagged = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_TRACK)
        self.assertEqual(effects.active_effects(on_untagged), ("normalization",))
        # Só o modo ligado, numa mídia sem o ganho: nada muda o som.
        self.assertEqual(effects.active_effects(EffectSnapshot(replaygain_mode=REPLAYGAIN_TRACK)), ())
        on_tagged = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        self.assertEqual(effects.active_effects(on_tagged), ("replaygain",))
        # Com o modo desligado, as tags não importam e a normalização vale.
        off_tagged = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_OFF, media_has_replaygain=True)
        self.assertEqual(effects.active_effects(off_tagged), ("normalization",))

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
            "rubberband=tempo=1:pitch=0.5:pitchq=quality:channels=together",
        )
        self.assertEqual(
            filters.build_filter_graph(EffectSnapshot(speed=0.5), ["speed"]),
            "rubberband=tempo=0.5:pitch=1:pitchq=quality:channels=together",
        )

    def test_rubberband_text_matches_android(self):
        # O mesmo texto do EffectCopyPlan.rubberband() do Android, número a número.
        cases = (
            ((2, 1.25), "rubberband=tempo=1.25:pitch=1.122462:pitchq=quality:channels=together"),
            ((-12, 1.0), "rubberband=tempo=1:pitch=0.5:pitchq=quality:channels=together"),
            ((0, 0.75), "rubberband=tempo=0.75:pitch=1:pitchq=quality:channels=together"),
        )
        for (pitch, speed), expected in cases:
            with self.subTest(pitch=pitch, speed=speed):
                self.assertEqual(filters.rubberband_filter(pitch, speed), expected)
        self.assertEqual(filters.rubberband_filter(0, 1.0), "")
        numbers = {1.0: "1", 2.0: "2", 10.0: "10", 0.5: "0.5", 1.1: "1.1", 2 ** (-1 / 12): "0.943874"}
        for value, expected in numbers.items():
            with self.subTest(value=value):
                self.assertEqual(filters.filter_number(value), expected)

    def test_unselected_effects_stay_out(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=1.5, compressor_mode="night")
        self.assertEqual(
            filters.build_filter_graph(snapshot, ["compressor"]),
            filters.unwrap_mpv_filter(dynamics.build_mpv_compressor_filter("night")),
        )

    def test_replaygain_takes_the_place_of_normalization(self):
        tagged = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        self.assertEqual(filters.build_filter_graph(tagged, ALL, replaygain_db=-6.5), "volume=-6.50dB")
        # O player não normaliza um arquivo com ReplayGain, escolhido ou não na cópia.
        self.assertEqual(filters.build_filter_graph(tagged, ["normalization"], replaygain_db=-6.5), "")
        # Sem um ganho que dê para usar, nada entra no lugar.
        self.assertEqual(filters.build_filter_graph(tagged, ALL, replaygain_db=None), "")
        # Numa mídia sem ReplayGain, a normalização vale e o ganho lido não entra.
        untagged = EffectSnapshot(normalization=True, replaygain_mode=REPLAYGAIN_TRACK)
        self.assertNotIn("volume=", filters.build_filter_graph(untagged, ALL, replaygain_db=-6.5))
        self.assertIn("dynaudnorm", filters.build_filter_graph(untagged, ALL, replaygain_db=-6.5))

    def test_replaygain_is_the_last_filter_like_the_mpv_output_gain(self):
        snapshot = EffectSnapshot(
            pitch_semitones=2,
            speed=1.25,
            special_effect="hall",
            compressor_mode="light",
            replaygain_mode=REPLAYGAIN_ALBUM,
            media_has_replaygain=True,
        )
        text = filters.build_filter_graph(snapshot, ALL, replaygain_db=-3.456)
        self.assertTrue(
            text.endswith(",rubberband=tempo=1.25:pitch=1.122462:pitchq=quality:channels=together,volume=-3.46dB")
        )
        self.assertLess(text.index("acompressor="), text.index("rubberband="))
        self.assertEqual(text.count("volume=-3.46dB"), 1)
        # Também depois do rubberband num grafo com rótulos (8D).
        graph = filters.build_filter_graph(
            EffectSnapshot(special_effect="8d", pitch_semitones=1, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True),
            ALL,
            replaygain_db=2.0,
        )
        self.assertTrue(graph.endswith("channels=together,volume=2.00dB"))
        self.assertTrue(filters.wire_complex_graph(graph, 0).endswith(f"volume=2.00dB[{filters.FILTER_OUTPUT_LABEL}]"))

    def test_applied_effects_drop_a_replaygain_without_gain(self):
        snapshot = EffectSnapshot(pitch_semitones=2, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        self.assertEqual(filters.applied_effects(snapshot, ALL, replaygain_db=-1.0), ("pitch", "replaygain"))
        self.assertEqual(filters.applied_effects(snapshot, ALL, replaygain_db=None), ("pitch",))
        self.assertEqual(filters.applied_effects(snapshot, ["replaygain"], replaygain_db=None), ())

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

    def test_a_gain_that_rounds_to_zero_is_no_replaygain(self):
        # Ganho positivo cortado pelo pico 1,0: daria 0,00 dB, que não muda o som.
        capped = _info(MP3, tags=(("REPLAYGAIN_TRACK_GAIN", "+3.50 dB"), ("REPLAYGAIN_TRACK_PEAK", "1.0")))
        self.assertIsNone(filters.replaygain_gain_db(capped, REPLAYGAIN_TRACK))
        tiny = _info(MP3, tags=(("REPLAYGAIN_TRACK_GAIN", "-0.004 dB"),))
        self.assertIsNone(filters.replaygain_gain_db(tiny, REPLAYGAIN_TRACK))
        self.assertEqual(
            filters.replaygain_gain_db(_info(MP3, tags=(("REPLAYGAIN_TRACK_GAIN", "-0.01 dB"),)), REPLAYGAIN_TRACK),
            -0.01,
        )
        snapshot = EffectSnapshot(pitch_semitones=2, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        gain = filters.replaygain_gain_db(capped, snapshot.replaygain_mode)
        self.assertEqual(filters.applied_effects(snapshot, ALL, replaygain_db=gain), ("pitch",))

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
        # A taxa do arquivo inteiro desce para a taxa comum logo abaixo.
        self.assertEqual(_pairs(command, "-b:a"), ["96k"])
        # O Opus fica nos 48 kHz dele.
        self.assertEqual(_pairs(command, "-ar"), [])

        video_aac = StreamInfo(1, "audio", "aac", sample_rate=44100)
        command = _command("C:\\m\\v.mp4", _info(H264, video_aac, bit_rate=5_000_000), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-b:a"), ["192k"])

        loud_mp3 = StreamInfo(0, "audio", "mp3", bit_rate=999000)
        command = _command("C:\\m\\a.mp3", _info(loud_mp3), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-b:a"), ["320k"])

    def test_a_measured_bitrate_beats_the_file_bitrate_with_its_cover(self):
        # Um Opus de 96k com capa: o arquivo inteiro passa de 150k.
        opus = StreamInfo(0, "audio", "opus", sample_rate=48000)
        info = _info(opus, COVER, bit_rate=154372)
        command = _command("C:\\m\\a.opus", info, EffectSnapshot(pitch_semitones=1), measured_bit_rate=96096)
        self.assertEqual(_pairs(command, "-b:a"), ["96k"])
        command = _command("C:\\m\\a.opus", info, EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-b:a"), ["128k"])
        # A taxa do cabeçalho da faixa vale como está.
        vorbis = StreamInfo(0, "audio", "vorbis", sample_rate=44100, bit_rate=187000)
        command = _command("C:\\m\\a.ogg", _info(vorbis), EffectSnapshot(pitch_semitones=1), measured_bit_rate=99000)
        self.assertEqual(_pairs(command, "-b:a"), ["187k"])
        # 640 é uma taxa comum, mas o limite de cada codificador continua valendo.
        command = _command("C:\\m\\a.opus", _info(opus), EffectSnapshot(pitch_semitones=1), measured_bit_rate=650_000)
        self.assertEqual(_pairs(command, "-b:a"), ["512k"])

    def test_bitrates_snap_down_to_a_common_rate(self):
        self.assertEqual(plan.snap_bitrate_kbps(115.3), 112)
        self.assertEqual(plan.snap_bitrate_kbps(134), 128)
        self.assertEqual(plan.snap_bitrate_kbps(63.6), 64)
        self.assertEqual(plan.snap_bitrate_kbps(96), 96)
        self.assertEqual(plan.snap_bitrate_kbps(20), 20)
        # Até 3% abaixo de uma taxa comum sobe para ela; mais que isso desce.
        self.assertEqual(plan.snap_bitrate_kbps(94.5), 96)
        self.assertEqual(plan.snap_bitrate_kbps(92), 80)
        self.assertEqual(plan.snap_bitrate_kbps(625), 640)
        self.assertEqual(plan.snap_bitrate_kbps(700), 640)
        self.assertEqual(plan.snap_bitrate_kbps(600), 512)

    def test_the_common_rates_match_android(self):
        self.assertEqual(
            plan._COMMON_BITRATES_KBPS,
            (32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640),
        )

    def test_only_audio_without_a_header_bitrate_is_measured(self):
        opus = StreamInfo(0, "audio", "opus", sample_rate=48000)
        self.assertTrue(plan.needs_measured_bit_rate(_info(opus, COVER), "opus"))
        self.assertFalse(plan.needs_measured_bit_rate(_info(MP3), "mp3"))
        self.assertFalse(plan.needs_measured_bit_rate(_info(FLAC), "flac"))
        self.assertFalse(plan.needs_measured_bit_rate(_info(H264, StreamInfo(1, "audio", "opus")), "mkv"))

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
        self.assertEqual(plan.output_extension("C:\\m\\a.MP3", _info(MP3)), "mp3")

    def test_lossless_audio_never_goes_lossy(self):
        wma_lossless = _info(StreamInfo(0, "audio", "wmalossless", sample_rate=44100))
        self.assertEqual(plan.output_extension("C:\\m\\a.wma", wma_lossless), "flac")
        command = _command("C:\\m\\a.wma", wma_lossless, EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-c:a"), ["flac"])
        self.assertEqual(_pairs(command, "-b:a"), [])
        self.assertTrue(command[-1].endswith(".flac"))

        truehd = StreamInfo(0, "audio", "truehd", sample_rate=48000)
        self.assertEqual(plan.output_extension("C:\\m\\a.thd", _info(truehd)), "flac")
        # O Matroska e o MP4 guardam um substituto sem perdas.
        self.assertEqual(plan.output_extension("C:\\m\\a.mka", _info(truehd)), "mka")
        self.assertEqual(plan.output_extension("C:\\m\\v.mp4", _info(H264, truehd)), "mp4")
        # Com vídeo num contêiner que não guarda, o vídeo vai junto para um MKV.
        self.assertEqual(plan.output_extension("C:\\m\\v.m2ts", _info(H264, truehd)), "mkv")
        # Um WMA com perdas continua WMA.
        self.assertEqual(plan.output_extension("C:\\m\\a.wma", _info(StreamInfo(0, "audio", "wmapro"))), "wma")

    def test_cover_art_is_kept(self):
        for name in ("a.mp3", "a.m4a", "a.flac"):
            audio = StreamInfo(0, "audio", "mp3" if name.endswith("mp3") else "aac", sample_rate=44100)
            command = _command(f"C:\\m\\{name}", _info(audio, COVER), EffectSnapshot(pitch_semitones=1))
            self.assertIn("0:1", _pairs(command, "-map"), name)
            self.assertEqual(_pairs(command, "-c:v"), ["copy"], name)
            self.assertEqual(_pairs(command, "-disposition:v:0"), ["attached_pic"], name)
        command = _command("C:\\m\\a.ogg", _info(StreamInfo(0, "audio", "vorbis"), COVER), EffectSnapshot(pitch_semitones=1))
        # O FFmpeg não grava a capa no Ogg; o runner a copia depois.
        self.assertNotIn("0:1", _pairs(command, "-map"))

    def test_a_cover_that_is_not_jpeg_or_png_becomes_jpeg(self):
        aac = StreamInfo(0, "audio", "aac", sample_rate=44100, bit_rate=128000)
        for codec in ("gif", "webp", "bmp"):
            cover = StreamInfo(1, "video", codec, attached_pic=True)
            command = _command("C:\\m\\a.m4a", _info(aac, cover), EffectSnapshot(pitch_semitones=1))
            self.assertEqual(_pairs(command, "-c:v"), ["mjpeg"], codec)
            self.assertEqual(_pairs(command, "-disposition:v:0"), ["attached_pic"], codec)
        png = StreamInfo(1, "video", "png", attached_pic=True)
        command = _command("C:\\m\\a.m4a", _info(aac, png), EffectSnapshot(pitch_semitones=1))
        self.assertEqual(_pairs(command, "-c:v"), ["copy"])

    def test_a_matroska_cover_is_attached_again(self):
        flac = StreamInfo(0, "audio", "flac", sample_rate=44100)
        font = StreamInfo(2, "attachment", "ttf")
        info = _info(flac, COVER, font)
        self.assertEqual(plan.matroska_cover_stream(info, "mka"), COVER)
        self.assertIsNone(plan.matroska_cover_stream(info, "webm"))
        self.assertIsNone(plan.matroska_cover_stream(_info(flac), "mka"))
        attachment = plan.cover_attachment_for(COVER, "C:\\tmp\\cover")
        self.assertEqual((attachment.mimetype, attachment.filename), ("image/jpeg", "cover.jpg"))

        command = _command("C:\\m\\a.mka", info, EffectSnapshot(pitch_semitones=1), cover_attachment=attachment)
        # A capa não vira uma faixa de vídeo: ela volta como anexo, depois da fonte.
        self.assertEqual(_pairs(command, "-map"), ["0:0", "0:t?"])
        self.assertEqual(_pairs(command, "-attach"), ["C:\\tmp\\cover"])
        self.assertEqual(_pairs(command, "-metadata:s:t:1"), ["mimetype=image/jpeg", "filename=cover.jpg"])
        self.assertEqual(_pairs(command, "-c:v"), [])

        extract = plan.extract_cover_bytes_command("ffmpeg", "C:\\m\\a.mka", COVER, "C:\\tmp\\cover")
        self.assertEqual(extract[-7:], ["-map", "0:1", "-c", "copy", "-f", "data", "C:\\tmp\\cover"])

    def test_the_command_overwrites_only_its_own_temporary_file(self):
        command = _command("C:\\m\\a.mp3", _info(MP3), EffectSnapshot(pitch_semitones=1))
        self.assertLess(command.index("-y"), command.index("-i"))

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
        with self.assertRaises(ValueError):
            # O player achou o ganho, mas as tags lidas não têm um que sirva.
            _command(
                "C:\\m\\a.mp3",
                _info(MP3),
                EffectSnapshot(replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True),
            )

    def test_replaygain_goes_at_the_end_and_its_tags_go_away(self):
        info = _info(MP3, tags=(("REPLAYGAIN_TRACK_GAIN", "-4.00 dB"),))
        snapshot = EffectSnapshot(pitch_semitones=1, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        command = _command("C:\\m\\a.mp3", info, snapshot)
        self.assertTrue(_pairs(command, "-af")[0].endswith("channels=together,volume=-4.00dB"))
        self.assertIn("REPLAYGAIN_TRACK_GAIN=", _pairs(command, "-metadata"))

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

    def test_decimals_use_the_translated_separator(self):
        self.assertEqual(naming.format_decimal(1.25), "1,25")
        self.assertEqual(naming.format_decimal(2.0), "2")
        with patch.object(naming, "_", side_effect=lambda text: "{whole}.{fraction}" if text == "{whole},{fraction}" else text):
            self.assertEqual(naming.format_speed(0.75), "0.75x")

    def test_a_long_name_is_cut_and_keeps_the_suffix(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=1.25)
        stem = "Ação " * 80
        name = naming.output_file_name(f"/m/{stem}.mp3", snapshot, ALL, "mp3")
        self.assertLessEqual(len(name.encode("utf-8")), naming.MAX_FILE_NAME_BYTES)
        self.assertTrue(name.endswith(" (tom +2, 1,25x).mp3"))
        self.assertTrue(name.startswith("Ação Ação"))
        # O corte não deixa espaço no fim do nome da origem.
        self.assertNotIn("  (", name)
        name = naming.output_file_name(f"/m/{stem}.mp3", snapshot, ALL, "mp3", counter=12)
        self.assertLessEqual(len(name.encode("utf-8")), naming.MAX_FILE_NAME_BYTES)
        self.assertTrue(name.endswith(" (tom +2, 1,25x) (12).mp3"))
        # Nomes que cabem não mudam.
        self.assertEqual(naming.output_file_name("/m/Música.mp3", snapshot, ALL, "mp3"), "Música (tom +2, 1,25x).mp3")
        self.assertEqual(naming.output_file_name("/m/Música.mp3", snapshot, ALL, "mp3", counter=1), "Música (tom +2, 1,25x) (1).mp3")

    def test_cutting_never_splits_a_character(self):
        self.assertEqual(naming.truncate_utf8("aé", 2), "a")
        self.assertEqual(naming.truncate_utf8("日本語", 7), "日本")
        self.assertEqual(naming.truncate_utf8("a😀b", 4), "a")
        # A letra sai junto com o acento combinado que não coube.
        self.assertEqual(naming.truncate_utf8("ae\u0301", 3), "a")
        self.assertEqual(naming.truncate_utf8("curto", 220), "curto")
        for size in range(0, 40):
            cut = naming.truncate_utf8("Canção 日本😀" * 3, size)
            self.assertLessEqual(len(cut.encode("utf-8")), size)

    def test_title_gets_the_same_suffix(self):
        snapshot = EffectSnapshot(pitch_semitones=2, speed=0.75)
        self.assertEqual(naming.title_with_suffix("Canção", snapshot, ALL), "Canção (tom +2, 0,75x)")
        self.assertEqual(naming.title_with_suffix("", snapshot, ALL), "")


class AfirDetectionTests(unittest.TestCase):
    HELP = (
        "Filter afir\n"
        "afir AVOptions:\n"
        "   dry               <float>      ..F.A....T. set dry gain (from 0 to 10) (default 1)\n"
        "   irnorm            <float>      ..F.A...... set IR norm (from -1 to 2) (default 1)\n"
    )
    OLD_HELP = (
        "Filter afir\n"
        "afir AVOptions:\n"
        "   gtype             <int>        ..F.A...... set IR auto gain type (from -1 to 4) (default peak)\n"
        "   irgain            <float>      ..F.A...... set IR gain (from 0 to 1) (default 1)\n"
    )

    def setUp(self):
        capabilities.clear_capability_cache()
        self.addCleanup(capabilities.clear_capability_cache)

    def _completed(self, stdout):
        return subprocess.CompletedProcess(["ffmpeg"], 0, stdout=stdout, stderr="")

    def test_irnorm_is_found_in_the_filter_help_and_cached(self):
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(self.HELP)) as run:
            self.assertTrue(capabilities.has_afir_irnorm("C:\\ff\\ffmpeg.exe"))
            self.assertTrue(capabilities.has_afir_irnorm("C:\\ff\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 1)
        self.assertEqual(run.call_args.args[0][-2:], ["-h", "filter=afir"])

    def test_an_older_afir_has_no_irnorm(self):
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(self.OLD_HELP)):
            self.assertFalse(capabilities.has_afir_irnorm("C:\\velho\\ffmpeg.exe"))

    def test_each_capability_is_cached_on_its_own(self):
        listing = " ... rubberband        A->A       Apply time-stretching and pitch-shifting.\n"
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(listing)) as run:
            self.assertTrue(capabilities.has_rubberband("C:\\ff\\ffmpeg.exe"))
            self.assertFalse(capabilities.has_afir_irnorm("C:\\ff\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 2)


class RubberbandDetectionTests(unittest.TestCase):
    def setUp(self):
        capabilities.clear_capability_cache()
        self.addCleanup(capabilities.clear_capability_cache)

    def _completed(self, stdout):
        return subprocess.CompletedProcess(["ffmpeg"], 0, stdout=stdout, stderr="")

    def test_listing_is_parsed_and_cached_per_path(self):
        listing = " ... rubberband        A->A       Apply time-stretching and pitch-shifting.\n"
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(listing)) as run:
            self.assertTrue(capabilities.has_rubberband("C:\\ff\\ffmpeg.exe"))
            self.assertTrue(capabilities.has_rubberband("C:\\ff\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 1)

        listing = " ... rubberbandx       A->A       Not it.\n ... atempo   A->A  Tempo.\n"
        with patch.object(capabilities.subprocess, "run", return_value=self._completed(listing)):
            self.assertFalse(capabilities.has_rubberband("D:\\other\\ffmpeg.exe"))

    def test_a_failed_check_is_not_cached(self):
        with patch.object(capabilities.subprocess, "run", side_effect=OSError("missing")) as run:
            self.assertFalse(capabilities.has_rubberband("C:\\nope\\ffmpeg.exe"))
            self.assertFalse(capabilities.has_rubberband("C:\\nope\\ffmpeg.exe"))
        self.assertEqual(run.call_count, 2)


class RunSaveCopyTests(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp_dir.cleanup)
        self.directory = pathlib.Path(self.temp_dir.name)
        self.source = self.directory / "Música.mp3"
        self.source.write_bytes(b"fake")
        self.info = _info(MP3, duration=10.0, tags=(("title", "Canção"),))

    def _run(
        self, snapshot, selected=ALL, *, rubberband=True, irnorm=True, run_ffmpeg=None, measured=0, measure=None, **kwargs
    ):
        def render(command, *_args):
            # O FFmpeg de mentira grava no destino do comando, como o de verdade.
            pathlib.Path(command[-1]).write_bytes(b"copia")
            if run_ffmpeg is not None:
                run_ffmpeg(command, *_args)

        with patch.object(save_runner, "has_rubberband", return_value=rubberband), patch.object(
            save_runner, "has_afir_irnorm", return_value=irnorm
        ), patch.object(save_runner, "probe_media", return_value=self.info), patch.object(
            save_runner, "measure_stream_bit_rate", return_value=measured, side_effect=measure
        ) as self.measure_mock, patch.object(
            save_runner, "run_ffmpeg", side_effect=render
        ) as runner_mock:
            path = save_runner.run_save_copy(
                self.source, self.directory / "saida", snapshot, selected, ffmpeg_directory=self.directory, **kwargs
            )
        return path, runner_mock

    def test_missing_rubberband_is_explained(self):
        with self.assertRaises(RuntimeError) as raised:
            self._run(EffectSnapshot(pitch_semitones=2), rubberband=False)
        # Só um FFmpeg do sistema pode faltar o filtro: a mensagem diz qual, sem mandar reinstalar.
        self.assertIn("rubberband", str(raised.exception))
        self.assertIn(str(self.directory), str(raised.exception))
        self.assertNotIn("de novo pelo KeyTune", str(raised.exception))

    def test_an_old_ffmpeg_is_explained_for_8d_and_cinema(self):
        for effect, label in (("8d", "Áudio 8D"), ("cinema", "Cinema imersivo")):
            with self.subTest(effect=effect), self.assertRaises(RuntimeError) as raised:
                self._run(EffectSnapshot(special_effect=effect), irnorm=False)
            self.assertIn(label, str(raised.exception))
            self.assertIn(str(self.directory), str(raised.exception))

    def test_effects_without_afir_do_not_need_a_new_ffmpeg(self):
        path, _runner = self._run(EffectSnapshot(special_effect="hall", speed=1.5), ["special"], irnorm=False)
        self.assertTrue(path.endswith("Música (efeitos).mp3"))
        _path, _runner = self._run(EffectSnapshot(special_effect="8d", speed=1.5), ["speed"], irnorm=False)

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
        # O FFmpeg grava num temporário da mesma pasta, que depois ganha o nome.
        part = pathlib.Path(command[-1])
        self.assertEqual(part.parent, pathlib.Path(path).parent)
        self.assertTrue(part.name.endswith(".part.mp3"))
        self.assertFalse(part.exists())
        self.assertEqual(pathlib.Path(path).read_bytes(), b"copia")

    def test_replaygain_without_a_usable_gain_does_not_name_the_copy(self):
        snapshot = EffectSnapshot(pitch_semitones=2, replaygain_mode=REPLAYGAIN_TRACK, media_has_replaygain=True)
        # As tags lidas não têm ganho: só o tom entra, e o nome não fala em efeitos.
        path, runner_mock = self._run(snapshot)
        self.assertEqual(pathlib.Path(path).name, "Música (tom +2).mp3")
        self.assertIn("title=Canção (tom +2)", _pairs(runner_mock.call_args.args[0], "-metadata"))
        self.assertNotIn("volume=", " ".join(runner_mock.call_args.args[0]))
        with self.assertRaises(RuntimeError):
            self._run(snapshot, ["replaygain"])

        self.info = _info(MP3, tags=(("title", "Canção"), ("REPLAYGAIN_TRACK_GAIN", "-2.5 dB")))
        path, runner_mock = self._run(snapshot)
        self.assertEqual(pathlib.Path(path).name, "Música (tom +2, efeitos).mp3")
        self.assertTrue(_pairs(runner_mock.call_args.args[0], "-af")[0].endswith(",volume=-2.50dB"))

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

    def test_cancelling_while_measuring_stops_before_any_file(self):
        self.source = self.directory / "voz.opus"
        self.source.write_bytes(b"fake")
        self.info = _info(StreamInfo(0, "audio", "opus", sample_rate=48000), bit_rate=154000)
        token = CancelToken()

        def measure(*_args, cancel_token=None):
            # O ffprobe é preso ao token: cancelar o mata e a medida volta vazia.
            self.assertIs(cancel_token, token)
            token.cancel()
            return 0

        with self.assertRaises(ConversionCancelled):
            self._run(EffectSnapshot(pitch_semitones=2), measure=measure, cancel_token=token)
        self.assertEqual(list((self.directory / "saida").iterdir()), [])

    def test_cancelling_while_extracting_the_cover_stops_before_any_file(self):
        self.source = self.directory / "faixa.mka"
        self.source.write_bytes(b"fake")
        self.info = _info(StreamInfo(0, "audio", "flac", sample_rate=44100), COVER)
        token = CancelToken()

        def extract(command, *, timeout, cancel_token=None):
            self.assertIs(cancel_token, token)
            token.cancel()
            return subprocess.CompletedProcess(command, -9, b"", b"")

        with patch.object(save_runner, "run_cancellable", side_effect=extract) as run, self.assertRaises(
            ConversionCancelled
        ):
            self._run(EffectSnapshot(pitch_semitones=2), cancel_token=token)
        run.assert_called_once()
        self.assertEqual(list((self.directory / "saida").iterdir()), [])

    def test_an_existing_file_is_never_overwritten_or_removed(self):
        target = self.directory / "saida"
        target.mkdir()
        (target / "Música (tom +2).mp3").write_bytes(b"de outra pessoa")
        path, _runner = self._run(EffectSnapshot(pitch_semitones=2))
        self.assertEqual(pathlib.Path(path).name, "Música (tom +2) (1).mp3")
        self.assertEqual((target / "Música (tom +2).mp3").read_bytes(), b"de outra pessoa")

        def fail(*_args):
            raise RuntimeError("falhou")

        with self.assertRaises(RuntimeError):
            self._run(EffectSnapshot(pitch_semitones=2), run_ffmpeg=fail)
        self.assertEqual(
            sorted(item.name for item in target.iterdir()), ["Música (tom +2) (1).mp3", "Música (tom +2).mp3"]
        )

    def test_a_file_that_appears_while_rendering_keeps_its_name(self):
        target = self.directory / "saida"

        def someone_else_saves(_command, *_args):
            (target / "Música (tom +2).mp3").write_bytes(b"chegou antes")

        path, _runner = self._run(EffectSnapshot(pitch_semitones=2), run_ffmpeg=someone_else_saves)
        self.assertEqual(pathlib.Path(path).name, "Música (tom +2) (1).mp3")
        self.assertEqual((target / "Música (tom +2).mp3").read_bytes(), b"chegou antes")
        self.assertEqual(pathlib.Path(path).read_bytes(), b"copia")

    def test_the_bitrate_is_measured_only_when_the_header_lacks_it(self):
        self._run(EffectSnapshot(pitch_semitones=2))
        self.measure_mock.assert_not_called()

        self.source = self.directory / "voz.opus"
        self.source.write_bytes(b"fake")
        self.info = _info(StreamInfo(0, "audio", "opus", sample_rate=48000), COVER, bit_rate=154000)
        with patch.object(save_runner, "copy_ogg_pictures", return_value=True) as copy_pictures:
            path, runner_mock = self._run(EffectSnapshot(pitch_semitones=2), measured=96096)
        self.measure_mock.assert_called_once()
        self.assertEqual(self.measure_mock.call_args.args[2:], (0, 10.0))
        command = runner_mock.call_args.args[0]
        self.assertEqual(_pairs(command, "-b:a"), ["96k"])
        # A capa do Ogg vai para o temporário, antes de ele ganhar o nome.
        part = command[-1]
        copy_pictures.assert_called_once_with(self.source, pathlib.Path(part))
        self.assertTrue(path.endswith("voz (tom +2).opus"))


class OutputFileTests(unittest.TestCase):
    def setUp(self):
        self.temp_dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp_dir.cleanup)
        self.directory = pathlib.Path(self.temp_dir.name)

    def test_the_temporary_file_is_ours_and_keeps_the_extension(self):
        first = output_file.create_part_file(self.directory, "m4a")
        second = output_file.create_part_file(self.directory, "m4a")
        self.assertNotEqual(first, second)
        self.assertEqual(first.parent, self.directory)
        self.assertTrue(first.name.endswith(".part.m4a"))
        self.assertEqual(first.stat().st_size, 0)

    def test_the_first_free_name_is_claimed(self):
        (self.directory / "faixa.mp3").write_bytes(b"outra")
        (self.directory / "faixa (1).mp3").mkdir()
        part = output_file.create_part_file(self.directory, "mp3")
        part.write_bytes(b"nova")
        final = output_file.claim_final_name(
            part, self.directory, lambda counter: f"faixa ({counter}).mp3" if counter else "faixa.mp3"
        )
        self.assertEqual(final.name, "faixa (2).mp3")
        self.assertEqual(final.read_bytes(), b"nova")
        self.assertFalse(part.exists())
        self.assertEqual((self.directory / "faixa.mp3").read_bytes(), b"outra")

    def test_a_name_taken_at_the_last_moment_is_skipped(self):
        part = output_file.create_part_file(self.directory, "mp3")
        part.write_bytes(b"nova")
        real_move = output_file._move_without_replacing
        calls = []

        def racing_move(source, target):
            calls.append(target.name)
            if len(calls) == 1:
                target.write_bytes(b"chegou antes")
            return real_move(source, target)

        with patch.object(output_file, "_move_without_replacing", side_effect=racing_move):
            final = output_file.claim_final_name(
                part, self.directory, lambda counter: f"a ({counter}).mp3" if counter else "a.mp3"
            )
        self.assertEqual(calls, ["a.mp3", "a (1).mp3"])
        self.assertEqual(final.name, "a (1).mp3")
        self.assertEqual((self.directory / "a.mp3").read_bytes(), b"chegou antes")

    @unittest.skipIf(sys.platform.startswith("win"), "o Windows usa rename, que não substitui")
    def test_without_hard_links_the_move_still_never_replaces(self):
        part = output_file.create_part_file(self.directory, "mp3")
        taken = self.directory / "a.mp3"
        taken.write_bytes(b"outra")
        with patch.object(output_file.os, "link", side_effect=OSError("sem links")):
            with self.assertRaises(FileExistsError):
                output_file._move_without_replacing(part, taken)
            output_file._move_without_replacing(part, self.directory / "b.mp3")
        self.assertEqual(taken.read_bytes(), b"outra")
        self.assertTrue((self.directory / "b.mp3").exists())
        self.assertFalse(part.exists())

    @unittest.skipIf(sys.platform.startswith("win"), "permissões POSIX")
    def test_the_copy_gets_the_usual_permissions(self):
        # O mkstemp cria 0600; a cópia deve sair como qualquer arquivo novo.
        previous = os.umask(0o027)
        try:
            part = output_file.create_part_file(self.directory, "mp3")
        finally:
            os.umask(previous)
        self.assertEqual(stat.S_IMODE(part.stat().st_mode), 0o640)
        final = output_file.claim_final_name(part, self.directory, lambda counter: f"a{counter}.mp3")
        self.assertEqual(stat.S_IMODE(final.stat().st_mode), 0o640)

    @unittest.skipIf(sys.platform.startswith("win"), "só usada fora do Windows, onde a umask não guarda esses bits")
    def test_the_umask_is_read_without_changing_it(self):
        previous = os.umask(0o027)
        try:
            self.assertEqual(output_file._current_umask(), 0o027)
            with patch("builtins.open", side_effect=OSError("sem /proc")):
                self.assertEqual(output_file._current_umask(), 0o027)
            self.assertEqual(os.umask(0o027), 0o027)
        finally:
            os.umask(previous)

    @unittest.skipIf(sys.platform.startswith("win"), "o Windows usa rename, sem link")
    def test_a_linked_copy_counts_even_if_the_temporary_stays(self):
        part = output_file.create_part_file(self.directory, "mp3")
        part.write_bytes(b"nova")
        real_remove = os.remove

        def refuse_part(path):
            if pathlib.Path(path) == part:
                raise PermissionError("em uso")
            real_remove(path)

        with patch.object(output_file.os, "remove", side_effect=refuse_part), self.assertLogs(
            output_file._logger, "WARNING"
        ):
            final = output_file.claim_final_name(part, self.directory, lambda counter: "a.mp3")
        self.assertEqual(final, self.directory / "a.mp3")
        self.assertEqual(final.read_bytes(), b"nova")

    def test_removing_the_temporary_file_never_fails(self):
        part = output_file.create_part_file(self.directory, "mp3")
        output_file.remove_part_file(part)
        output_file.remove_part_file(part)
        self.assertFalse(part.exists())


class _FakeVComment(dict):
    """Comentários Vorbis do mutagen de mentira: listas de textos por nome."""


def _fake_mutagen():
    """Um ``mutagen`` mínimo: cada teste diz o que o ``File`` dele devolve."""
    module = types.ModuleType("mutagen")

    class OggOpus:
        def __init__(self, tags):
            self.tags = tags
            self.saved = 0

        def add_tags(self):
            self.tags = _FakeVComment()

        def save(self):
            self.saved += 1

    OggOpus.__module__ = "mutagen.oggopus"
    module.OggOpus = OggOpus
    return module


class OggCoverTests(unittest.TestCase):
    def test_the_picture_blocks_are_copied_as_they_are(self):
        module = _fake_mutagen()
        source = module.OggOpus(_FakeVComment(metadata_block_picture=["AAAA", "BBBB"], title=["T"]))
        output = module.OggOpus(_FakeVComment(title=["T (tom +2)"]))
        module.File = {"a.opus": source, "b.opus": output}.get
        with patch.dict(sys.modules, {"mutagen": module}):
            self.assertTrue(ogg_cover.copy_ogg_pictures("a.opus", "b.opus"))
        self.assertEqual(output.tags["metadata_block_picture"], ["AAAA", "BBBB"])
        self.assertEqual(output.tags["title"], ["T (tom +2)"])
        self.assertEqual(output.saved, 1)

    def test_nothing_happens_without_a_cover_or_when_it_fails(self):
        module = _fake_mutagen()
        output = module.OggOpus(None)
        module.File = {"a.opus": module.OggOpus(_FakeVComment()), "b.opus": output}.get
        with patch.dict(sys.modules, {"mutagen": module}):
            self.assertFalse(ogg_cover.copy_ogg_pictures("a.opus", "b.opus"))
        self.assertEqual(output.saved, 0)

        def broken(_path):
            raise ValueError("estragado")

        module.File = broken
        with patch.dict(sys.modules, {"mutagen": module}), self.assertLogs(ogg_cover._logger, "WARNING"):
            self.assertFalse(ogg_cover.copy_ogg_pictures("a.opus", "b.opus"))


class MeasureBitRateTests(unittest.TestCase):
    def test_the_packets_of_the_track_are_summed(self):
        completed = subprocess.CompletedProcess(["ffprobe"], 0, stdout="400,\n600\n\n1000\n", stderr="")
        token = CancelToken()
        with patch.object(process_control, "run_cancellable", return_value=completed) as run:
            self.assertEqual(
                probe_module.measure_stream_bit_rate("ffprobe", "a.opus", 0, 2.0, cancel_token=token), 8000
            )
        command = run.call_args.args[0]
        self.assertEqual(command[command.index("-select_streams") + 1], "0")
        self.assertIn("packet=size", command)
        self.assertIs(run.call_args.kwargs["cancel_token"], token)

    def test_failures_measure_nothing(self):
        failed = subprocess.CompletedProcess(["ffprobe"], 1, stdout="", stderr="erro")
        with patch.object(process_control, "run_cancellable", return_value=failed):
            self.assertEqual(probe_module.measure_stream_bit_rate("ffprobe", "a.opus", 0, 2.0), 0)
        with patch.object(process_control, "run_cancellable", side_effect=OSError("sem ffprobe")):
            self.assertEqual(probe_module.measure_stream_bit_rate("ffprobe", "a.opus", 0, 2.0), 0)
        with patch.object(process_control, "run_cancellable", side_effect=subprocess.TimeoutExpired("ffprobe", 1)):
            self.assertEqual(probe_module.measure_stream_bit_rate("ffprobe", "a.opus", 0, 2.0), 0)
        self.assertEqual(probe_module.measure_stream_bit_rate("ffprobe", "a.opus", 0, 0.0), 0)


class RunCancellableTests(unittest.TestCase):
    def _sleeper(self, seconds):
        return [sys.executable, "-c", f"import time; print('ok', flush=True); time.sleep({seconds})"]

    def test_the_output_is_captured_like_subprocess_run(self):
        completed = process_control.run_cancellable(
            [sys.executable, "-X", "utf8", "-c", "print('olá')"], timeout=30, text=True, encoding="utf-8"
        )
        self.assertEqual(completed.returncode, 0)
        self.assertEqual(completed.stdout.strip(), "olá")

    def test_cancelling_kills_the_process_at_once(self):
        token = CancelToken()
        timer = threading.Timer(0.3, token.cancel)
        timer.start()
        self.addCleanup(timer.cancel)
        started = time.monotonic()
        completed = process_control.run_cancellable(self._sleeper(30), timeout=60, cancel_token=token)
        self.assertLess(time.monotonic() - started, 10)
        self.assertNotEqual(completed.returncode, 0)

    def test_an_already_cancelled_token_kills_it_too(self):
        token = CancelToken()
        token.cancel()
        completed = process_control.run_cancellable(self._sleeper(30), timeout=60, cancel_token=token)
        self.assertNotEqual(completed.returncode, 0)

    def test_the_timeout_kills_the_process(self):
        started = time.monotonic()
        with self.assertRaises(subprocess.TimeoutExpired):
            process_control.run_cancellable(self._sleeper(30), timeout=0.5)
        self.assertLess(time.monotonic() - started, 10)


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

    def _ffmpeg(self, *arguments):
        subprocess.run(
            [str(_REAL_FFMPEG), "-hide_banner", "-loglevel", "error", "-nostdin", "-y", *arguments],
            check=True,
            timeout=60,
        )

    def _streams(self, path):
        probed = subprocess.run(
            [shutil.which("ffprobe"), "-v", "error",
             "-show_streams", "-of", "json", str(path)],
            check=True,
            capture_output=True,
            text=True,
            timeout=60,
        )
        return json.loads(probed.stdout)["streams"]

    def _image(self, name, *codec_args):
        path = self.directory / name
        self._ffmpeg("-f", "lavfi", "-i", "testsrc=s=96x96:d=1", "-frames:v", "1", *codec_args, str(path))
        return path

    def _save(self, source, snapshot=None):
        return save_runner.run_save_copy(
            source,
            self.directory / "saida",
            snapshot or EffectSnapshot(pitch_semitones=2),
            ALL,
            ffmpeg_directory=_REAL_FFMPEG.parent,
        )

    def test_an_opus_cover_does_not_inflate_the_bitrate(self):
        noise = self.directory / "ruido.wav"
        self._ffmpeg("-f", "lavfi", "-i", "anoisesrc=d=6:c=pink:r=48000", "-ac", "2", str(noise))
        cover = self._image("capa.jpg").read_bytes()
        mime = b"image/jpeg"
        block = struct.pack(">II", 3, len(mime)) + mime + struct.pack(">IIIIII", 0, 96, 96, 24, 0, len(cover)) + cover
        source = self.directory / "voz.opus"
        self._ffmpeg(
            "-i", str(noise), "-c:a", "libopus", "-b:a", "96k", "-vbr", "off",
            "-metadata", "METADATA_BLOCK_PICTURE=" + base64.b64encode(block).decode(), str(source),
        )
        self.assertTrue(any(stream["disposition"].get("attached_pic") for stream in self._streams(source)))

        output = self._save(source)
        self.assertTrue(output.endswith("voz (tom +2).opus"))
        probed = subprocess.run(
            [shutil.which("ffprobe"), "-v", "error", "-select_streams", "a:0",
             "-show_entries", "packet=size", "-of", "csv=p=0", output],
            check=True, capture_output=True, text=True, timeout=60,
        )
        payload_kbps = sum(int(line.strip(",")) for line in probed.stdout.split()) * 8 / 6 / 1000
        self.assertLess(payload_kbps, 100)
        streams = self._streams(output)
        has_cover = any(stream["disposition"].get("attached_pic") for stream in streams)
        # Com o mutagen (sempre no KeyTune), a capa passa para a cópia.
        self.assertEqual(has_cover, importlib.util.find_spec("mutagen") is not None)

    def test_a_matroska_cover_stays_an_attachment(self):
        source = self.directory / "faixa.mka"
        cover = self._image("capa.jpg")
        self._ffmpeg(
            "-i", str(self._tone("faixa.wav", 440, 2)), "-c:a", "flac",
            "-attach", str(cover), "-metadata:s:t", "mimetype=image/jpeg", "-metadata:s:t", "filename=cover.jpg",
            str(source),
        )
        output = self._save(source)
        streams = self._streams(output)
        covers = [stream for stream in streams if stream["codec_type"] == "video"]
        self.assertEqual(len(covers), 1)
        self.assertEqual(covers[0]["disposition"]["attached_pic"], 1)
        self.assertEqual(covers[0]["tags"]["mimetype"], "image/jpeg")
        self.assertEqual([stream["codec_name"] for stream in streams if stream["codec_type"] == "audio"], ["flac"])

    def test_a_gif_cover_becomes_jpeg(self):
        # GIF e WebP copiados quebram o MP4 e o FLAC (ou somem); a cópia leva um JPEG.
        source = self.directory / "faixa.mp3"
        self._ffmpeg(
            "-i", str(self._tone("faixa.wav", 440, 2)), "-i", str(self._image("capa.gif")),
            "-map", "0", "-map", "1", "-c:a", "libmp3lame", "-b:a", "128k", "-c:v", "gif",
            "-disposition:v:0", "attached_pic", str(source),
        )
        output = self._save(source)
        covers = [stream for stream in self._streams(output) if stream["codec_type"] == "video"]
        self.assertEqual([(stream["codec_name"], stream["disposition"]["attached_pic"]) for stream in covers], [("mjpeg", 1)])

    def test_truehd_comes_out_lossless_as_flac(self):
        source = self.directory / "filme.thd"
        self._ffmpeg("-i", str(self._tone("filme.wav", 440, 2)), "-ar", "48000", "-c:a", "truehd", "-strict", "-2", str(source))
        output = self._save(source)
        self.assertTrue(output.endswith("filme (tom +2).flac"))
        self.assertEqual([stream["codec_name"] for stream in self._streams(output)], ["flac"])

    def test_no_temporary_file_is_left_behind(self):
        source = self._tone("limpo.wav", 440, 1)
        self._save(source)
        self.assertEqual([item.name for item in (self.directory / "saida").iterdir()], ["limpo (tom +2).wav"])

    def test_every_equalizer_preset_and_plain_effect_runs(self):
        source = self._tone("curto.wav", 440, 0.5)
        catalog = backend.load_equalizer_catalog()
        chains = [
            backend.build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz)
            for preset in catalog.builtin_presets
        ]
        # O preset plano não muda o som e não é oferecido como efeito.
        snapshots = [EffectSnapshot(equalizer_chain=chain) for chain in chains if not effects.is_flat_equalizer_chain(chain)]
        self.assertEqual(len(snapshots), len(chains) - 1)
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


def _builtin_preset(builtin_key):
    catalog = backend.load_equalizer_catalog()
    return next(item for item in catalog.builtin_presets if item.builtin_key == builtin_key), catalog


def _flat_preset_key():
    catalog = backend.load_equalizer_catalog()
    for preset in catalog.builtin_presets:
        chain = backend.build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz)
        if effects.is_flat_equalizer_chain(chain):
            return preset.builtin_key
    raise AssertionError("no flat builtin preset")


class FlatEqualizerTests(unittest.TestCase):
    def _chain(self, preset):
        catalog = backend.load_equalizer_catalog()
        return backend.build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz)

    def test_the_flat_preset_is_not_an_active_effect(self):
        preset, _catalog = _builtin_preset(_flat_preset_key())
        snapshot = EffectSnapshot(equalizer_chain=self._chain(preset), equalizer_name=preset.name)
        self.assertEqual(effects.active_effects(snapshot), ())
        self.assertEqual(labels.active_effect_choices(snapshot), ())

    def test_any_gain_preamp_or_extra_filter_makes_it_active(self):
        flat, catalog = _builtin_preset(_flat_preset_key())
        bands = len(catalog.band_frequencies_hz)
        variants = (
            backend.EqualizerPreset("custom:a", "A", preamp_db=-3.0, band_gains_db=[0.0] * bands),
            backend.EqualizerPreset("custom:b", "B", preamp_db=0.0, band_gains_db=[0.0] * (bands - 1) + [2.0]),
            backend.EqualizerPreset(
                "custom:c", "C", preamp_db=0.0, band_gains_db=[0.0] * bands, pre_filters=("highpass=f=30",)
            ),
        )
        for preset in variants:
            with self.subTest(preset=preset.name):
                snapshot = EffectSnapshot(equalizer_chain=self._chain(preset))
                self.assertEqual(effects.active_effects(snapshot), (effects.EFFECT_EQUALIZER,))
        self.assertTrue(effects.is_flat_equalizer_chain(self._chain(flat)))

    def test_unexpected_chains_are_not_taken_for_flat(self):
        for chain in ("", "lavfi=[]", "lavfi=[volume=volume=-0.0dB,acompressor]", "volume=volume=0.0dB"):
            with self.subTest(chain=chain):
                self.assertFalse(effects.is_flat_equalizer_chain(chain))
        self.assertTrue(effects.is_flat_equalizer_chain("lavfi=[volume=volume=-0.0dB,equalizer=f=31.0:t=o:w=1.000:g=-0.0]"))


class EffectLabelTests(unittest.TestCase):
    def test_pitch_uses_the_singular_for_one_semitone(self):
        cases = {2: "Tom: +2 semitons", 1: "Tom: +1 semitom", -1: "Tom: -1 semitom", -12: "Tom: -12 semitons"}
        for semitones, expected in cases.items():
            with self.subTest(semitones=semitones):
                self.assertEqual(labels.effect_label("pitch", EffectSnapshot(pitch_semitones=semitones)), expected)

    def test_speed_has_a_decimal_comma(self):
        self.assertEqual(labels.effect_label("speed", EffectSnapshot(speed=1.25)), "Velocidade: 1,25x")
        self.assertEqual(labels.effect_label("speed", EffectSnapshot(speed=0.5)), "Velocidade: 0,5x")
        self.assertEqual(labels.effect_label("speed", EffectSnapshot(speed=2.0)), "Velocidade: 2x")

    def test_the_other_effects_use_the_player_labels(self):
        snapshot = EffectSnapshot(
            pitch_semitones=2,
            speed=1.25,
            equalizer_chain=_equalizer_chain("rock"),
            equalizer_name="Rock",
            special_effect="8d",
            normalization=True,
            compressor_mode="light",
            replaygain_mode=REPLAYGAIN_TRACK,
        )
        self.assertEqual(
            labels.active_effect_choices(snapshot),
            (
                ("pitch", "Tom: +2 semitons"),
                ("speed", "Velocidade: 1,25x"),
                ("equalizer", "Equalizador: Rock"),
                ("special", "Efeito especial: Áudio 8D"),
                ("normalization", "Normalização de volume"),
                ("compressor", "Compressor: Leve"),
            ),
        )
        # Numa mídia com ReplayGain, ele aparece no lugar da normalização.
        tagged = labels.active_effect_choices(dataclasses.replace(snapshot, media_has_replaygain=True))
        self.assertIn(("replaygain", "ReplayGain: Por faixa"), tagged)
        self.assertNotIn("normalization", dict(tagged))
        self.assertEqual(
            labels.effect_label("replaygain", EffectSnapshot(replaygain_mode=REPLAYGAIN_ALBUM)), "ReplayGain: Por álbum"
        )
        self.assertEqual(labels.effect_label("equalizer", EffectSnapshot(equalizer_chain=_equalizer_chain())), "Equalizador")

    def test_unknown_effects_are_refused(self):
        with self.assertRaises(ValueError):
            labels.effect_label("karaoke", EffectSnapshot())


class _FakeFrame:
    """Só o que ``snapshot_from_frame`` lê da janela."""

    def __init__(self, *, enabled=True, preset_key="rock", pitch=0, rate=1.0, player=None, **settings):
        self.catalog = backend.load_equalizer_catalog()
        self.presets = {preset.preset_id: preset for preset in self.catalog.builtin_presets}
        self.preset_id = next(
            preset.preset_id for preset in self.catalog.builtin_presets if preset.builtin_key == preset_key
        )
        self.enabled = enabled
        self.state = object()
        self.current_pitch_semitones = pitch
        self.current_playback_rate = rate
        if player is not None:
            self.player = player
        self.settings = types.SimpleNamespace(
            audio_effect=settings.get("audio_effect", "none"),
            audio_normalization_enabled=settings.get("audio_normalization_enabled", False),
            audio_compressor_mode=settings.get("audio_compressor_mode", "off"),
            audio_replaygain_mode=settings.get("audio_replaygain_mode", "off"),
        )

    def _get_equalizer_target_state(self):
        return self.state

    def _equalizer_selection(self, state=None):
        assert state is self.state
        return self.enabled, self.preset_id

    def _equalizer_filter_chain_for_state(self, state=None):
        assert state is self.state
        if not self.enabled:
            return ""
        return backend.build_mpv_equalizer_filter(
            self.presets[self.preset_id], band_frequencies_hz=self.catalog.band_frequencies_hz
        )

    def _get_equalizer_preset(self, preset_id=None):
        return self.presets[preset_id]


class SnapshotFromFrameTests(unittest.TestCase):
    def test_everything_the_player_applies_is_captured(self):
        frame = _FakeFrame(
            pitch=-3,
            rate=0.75,
            audio_effect="hall",
            audio_normalization_enabled=True,
            audio_compressor_mode="night",
            audio_replaygain_mode=REPLAYGAIN_ALBUM,
            player=types.SimpleNamespace(media_has_replaygain=lambda: True),
        )
        snapshot = snapshot_module.snapshot_from_frame(frame)

        self.assertEqual(snapshot.pitch_semitones, -3)
        self.assertEqual(snapshot.speed, 0.75)
        self.assertEqual(snapshot.equalizer_chain, frame._equalizer_filter_chain_for_state(frame.state))
        self.assertEqual(snapshot.equalizer_name, frame.presets[frame.preset_id].name)
        self.assertEqual(
            (snapshot.special_effect, snapshot.normalization, snapshot.compressor_mode, snapshot.replaygain_mode),
            ("hall", True, "night", REPLAYGAIN_ALBUM),
        )
        self.assertTrue(snapshot.media_has_replaygain)
        self.assertEqual(effects.active_effects(snapshot), tuple(e for e in ALL if e != "normalization"))

    def test_replaygain_follows_what_the_player_found_in_the_media(self):
        def failing():
            raise RuntimeError("mpv gone")

        cases = (
            (None, ("normalization",)),
            (types.SimpleNamespace(), ("normalization",)),
            (types.SimpleNamespace(media_has_replaygain=lambda: False), ("normalization",)),
            (types.SimpleNamespace(media_has_replaygain=failing), ("normalization",)),
            (types.SimpleNamespace(media_has_replaygain=lambda: True), ("replaygain",)),
        )
        for fake_player, expected in cases:
            with self.subTest(player=fake_player):
                frame = _FakeFrame(
                    enabled=False,
                    player=fake_player,
                    audio_normalization_enabled=True,
                    audio_replaygain_mode=REPLAYGAIN_TRACK,
                )
                self.assertEqual(effects.active_effects(snapshot_module.snapshot_from_frame(frame)), expected)
        # ReplayGain ligado sozinho numa mídia sem ele: nenhum efeito, nada a salvar.
        frame = _FakeFrame(
            enabled=False,
            player=types.SimpleNamespace(media_has_replaygain=lambda: False),
            audio_replaygain_mode=REPLAYGAIN_TRACK,
        )
        self.assertEqual(effects.active_effects(snapshot_module.snapshot_from_frame(frame)), ())

    def test_a_disabled_or_flat_equalizer_is_not_offered(self):
        off = snapshot_module.snapshot_from_frame(_FakeFrame(enabled=False, pitch=1))
        self.assertEqual((off.equalizer_chain, off.equalizer_name), ("", ""))
        self.assertEqual(effects.active_effects(off), ("pitch",))

        flat = snapshot_module.snapshot_from_frame(_FakeFrame(preset_key=_flat_preset_key()))
        self.assertEqual(effects.active_effects(flat), ())

    def test_nothing_on_means_no_effect(self):
        self.assertEqual(effects.active_effects(snapshot_module.snapshot_from_frame(_FakeFrame(enabled=False))), ())


class SaveCopyAvailabilityTests(unittest.TestCase):
    def test_only_local_audio_and_video_files(self):
        available = snapshot_module.save_copy_command_available
        self.assertTrue(available("C:\\musicas\\faixa.mp3", saving=False))
        self.assertTrue(available("/home/eu/filme.MKV", saving=False))
        for path in ("", "   ", "https://www.youtube.com/watch?v=abc123DEF45", "file:///C:/a.mp3", "C:\\notas.txt"):
            with self.subTest(path=path):
                self.assertFalse(available(path, saving=False))

    def test_a_running_copy_keeps_the_command_to_cancel_it(self):
        self.assertTrue(snapshot_module.save_copy_command_available("", saving=True))
        self.assertTrue(snapshot_module.save_copy_command_available("https://example.invalid/a.mp3", saving=True))


if __name__ == "__main__":
    unittest.main()
