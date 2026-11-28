from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.equalizer.backend import default_audio_filter
from player.equalizer.dynamics import (
    COMPRESSOR_MODES,
    COMPRESSOR_OFF,
    build_mpv_compressor_filter,
    compressor_mode_descriptions,
    compressor_mode_labels,
    normalize_compressor_mode,
)
from player.preferences import AppSettings


class CompressorFilterTests(unittest.TestCase):
    def test_off_adds_no_filter(self):
        self.assertEqual(build_mpv_compressor_filter(COMPRESSOR_OFF), "")

    def test_each_active_mode_compresses_then_limits(self):
        for mode in COMPRESSOR_MODES[1:]:
            chain = build_mpv_compressor_filter(mode)
            self.assertTrue(chain.startswith("lavfi=[acompressor="), mode)
            self.assertLess(chain.index("acompressor="), chain.index("alimiter="), mode)

    def test_unknown_modes_fall_back_to_off(self):
        self.assertEqual(normalize_compressor_mode("turbo"), COMPRESSOR_OFF)
        self.assertEqual(normalize_compressor_mode(None), COMPRESSOR_OFF)
        self.assertEqual(normalize_compressor_mode(" Night "), "night")

    def test_every_mode_has_a_label_and_a_description(self):
        for mode in COMPRESSOR_MODES:
            self.assertTrue(compressor_mode_labels()[mode])
            self.assertTrue(compressor_mode_descriptions()[mode])


class CompressorSettingsTests(unittest.TestCase):
    def test_the_mode_survives_saving_and_loading(self):
        settings = AppSettings()
        settings.audio_compressor_mode = "night"

        restored = AppSettings.from_dict(settings.to_dict())

        self.assertEqual(restored.audio_compressor_mode, "night")

    def test_quick_player_gets_the_compressor_even_without_the_equalizer(self):
        settings = SimpleNamespace(equalizer_enabled=False, audio_compressor_mode="light")

        self.assertIn("acompressor=", default_audio_filter(settings))

    def test_quick_player_gets_nothing_when_both_are_off(self):
        settings = SimpleNamespace(equalizer_enabled=False, audio_compressor_mode="off")

        self.assertEqual(default_audio_filter(settings), "")


if __name__ == "__main__":
    unittest.main()
