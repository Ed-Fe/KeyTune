"""Ganho de amplificação limitado pelo pico da faixa."""

from __future__ import annotations

import pathlib
import sys
import tempfile
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.volume_boost import (
    DEFAULT_VOLUME_BOOST_LIMIT,
    cached_file_peak,
    chain_with_volume_boost,
    clamp_user_volume,
    describe_volume,
    peak_from_track_list,
    peak_from_volumedetect,
    peak_limits_boost,
    remember_file_peak,
    safe_boost_gain,
    strip_volume_boost,
    volume_boost_filter,
)


class SafeBoostGainTests(unittest.TestCase):
    def test_up_to_100_percent_does_not_add_gain(self):
        self.assertEqual(safe_boost_gain(0.25, 0), 1.0)
        self.assertEqual(safe_boost_gain(0.25, 80), 1.0)
        self.assertEqual(safe_boost_gain(0.25, 100), 1.0)

    def test_quiet_track_accepts_the_requested_boost(self):
        gain = safe_boost_gain(0.5, 150)
        self.assertAlmostEqual(gain, 1.5)
        self.assertLessEqual(gain * 0.5, 1.0)

    def test_hot_track_stops_at_unity(self):
        gain = safe_boost_gain(0.8, 200)
        self.assertAlmostEqual(gain, 1.25)
        self.assertAlmostEqual(gain * 0.8, 1.0)
        self.assertTrue(peak_limits_boost(0.8, 200))
        self.assertFalse(peak_limits_boost(0.5, 150))

    def test_missing_or_full_peak_does_not_amplify(self):
        for peak in (None, 0, -1, 1, 1.2, "alto", float("nan")):
            self.assertEqual(safe_boost_gain(peak, 180), 1.0)
        self.assertFalse(peak_limits_boost(None, 180))
        self.assertTrue(peak_limits_boost(1.0, 180))

    def test_gain_never_exceeds_the_peak_headroom(self):
        cases = ((0.2, 200), (0.4, 180), (0.73, 160), (0.99, 200), (0.01, 150))
        for peak, volume in cases:
            gain = safe_boost_gain(peak, volume)
            self.assertLessEqual(gain * peak, 1.0 + 1e-12)
            self.assertGreaterEqual(gain, 1.0)
            self.assertLessEqual(gain, volume / 100.0)


class PeakSourceTests(unittest.TestCase):
    def test_track_peak_tag_is_used_as_is_when_replaygain_is_off(self):
        tracks = [{"type": "audio", "selected": True, "replaygain-track-peak": "0.6", "replaygain-track-gain": -6}]
        self.assertAlmostEqual(peak_from_track_list(tracks, "no"), 0.6)

    def test_replaygain_track_mode_folds_the_gain_into_the_peak(self):
        tracks = [{"type": "audio", "selected": True, "replaygain-track-peak": 0.5, "replaygain-track-gain": -6.0}]
        peak = peak_from_track_list(tracks, "track")
        self.assertAlmostEqual(peak, 0.5 * 10 ** (-6.0 / 20.0))

    def test_album_mode_prefers_the_album_peak(self):
        tracks = [{
            "type": "audio",
            "selected": True,
            "replaygain-track-peak": 0.9,
            "replaygain-album-peak": 0.4,
            "replaygain-album-gain": 0.0,
        }]
        self.assertAlmostEqual(peak_from_track_list(tracks, "album"), 0.4)

    def test_without_a_peak_tag_there_is_nothing_to_use(self):
        self.assertIsNone(peak_from_track_list([{"type": "audio", "selected": True, "replaygain-track-gain": -3}]))

    def test_volumedetect_db_becomes_a_linear_peak(self):
        text = "[Parsed_volumedetect_0 @ 0x1] max_volume: -6.0 dB\n"
        self.assertAlmostEqual(peak_from_volumedetect(text), 10 ** (-6.0 / 20.0))
        self.assertEqual(peak_from_volumedetect("max_volume: 0.0 dB"), 1.0)
        self.assertIsNone(peak_from_volumedetect("n/a"))


class VolumeBoostFilterTests(unittest.TestCase):
    def test_unity_gain_leaves_the_chain_untouched(self):
        chain = "lavfi=[equalizer=f=60:g=1],lavfi=[dynaudnorm=f=100]"
        self.assertEqual(volume_boost_filter(1), "")
        self.assertEqual(chain_with_volume_boost(chain, 1), chain)

    def test_boost_is_inserted_before_the_existing_filters(self):
        chain = "lavfi=[equalizer=f=60:g=1,acompressor=threshold=0.1]"
        boosted = chain_with_volume_boost(chain, 1.25)
        self.assertTrue(boosted.startswith("@volume_boost:lavfi=[volume=1.250000],"))
        self.assertEqual(strip_volume_boost(boosted), chain)
        self.assertEqual(chain_with_volume_boost(boosted, 1.5), "@volume_boost:lavfi=[volume=1.500000]," + chain)


class VolumeBoostLimitTests(unittest.TestCase):
    def test_user_volume_stays_inside_the_ceiling(self):
        self.assertEqual(DEFAULT_VOLUME_BOOST_LIMIT, 200)
        self.assertEqual(clamp_user_volume(150, 200), 150)
        self.assertEqual(clamp_user_volume(400, 200), 200)
        self.assertEqual(clamp_user_volume(150, 100), 100)
        self.assertEqual(clamp_user_volume(-4, 200), 0)

    def test_screen_reader_text_marks_amplification_and_the_peak_ceiling(self):
        self.assertEqual(describe_volume(40, 0.2, peak_known=True), "40%.")
        amplified = describe_volume(150, 0.4, peak_known=True)
        self.assertIn("150%", amplified)
        self.assertIn("amplificado", amplified.casefold())
        limited = describe_volume(180, 0.9, peak_known=True)
        self.assertIn("pico", limited.casefold())
        unknown = describe_volume(160, None, peak_known=True)
        self.assertIn("100%", unknown)


class VolumePeakCacheTests(unittest.TestCase):
    def test_a_measured_peak_is_remembered_for_the_same_file(self):
        from player import session

        with tempfile.TemporaryDirectory() as directory:
            audio = pathlib.Path(directory) / "faixa.wav"
            audio.write_bytes(b"same-bytes")
            original = session.get_app_storage_dir
            session.get_app_storage_dir = lambda: directory
            try:
                self.assertIsNone(cached_file_peak(audio))
                remember_file_peak(audio, 0.42)
                self.assertAlmostEqual(cached_file_peak(audio), 0.42)
                audio.write_bytes(b"rewritten")
                self.assertIsNone(cached_file_peak(audio))
            finally:
                session.get_app_storage_dir = original
