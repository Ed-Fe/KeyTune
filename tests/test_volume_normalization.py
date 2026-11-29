from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.equalizer.backend import build_audio_processing_chain, default_audio_filter
from player.equalizer.loudness import (
    build_mpv_normalization_filter,
    volume_normalization_description,
    volume_normalization_label,
)
from player.preferences import AppSettings
from player.silence_skip import SILENCE_DETECT_LABEL


def _settings(**overrides):
    values = dict(
        equalizer_enabled=False,
        audio_effect="none",
        audio_compressor_mode="off",
        audio_normalization_enabled=False,
        audio_skip_silence_enabled=False,
    )
    values.update(overrides)
    return SimpleNamespace(**values)


class NormalizationFilterTests(unittest.TestCase):
    def test_off_adds_no_filter(self):
        self.assertEqual(build_mpv_normalization_filter(False), "")

    def test_on_uses_the_real_time_dynamic_normalizer(self):
        chain = build_mpv_normalization_filter(True)

        self.assertTrue(chain.startswith("lavfi=[dynaudnorm="), chain)
        self.assertNotIn("loudnorm", chain)
        # Short frames keep the position and the end of a skipped silence fine-grained.
        self.assertIn("f=100", chain)

    def test_label_and_both_descriptions_exist(self):
        self.assertTrue(volume_normalization_label())
        self.assertTrue(volume_normalization_description(True))
        self.assertTrue(volume_normalization_description(False))
        self.assertNotEqual(volume_normalization_description(True), volume_normalization_description(False))


class NormalizationSettingsTests(unittest.TestCase):
    def test_both_options_start_off(self):
        settings = AppSettings()

        self.assertFalse(settings.audio_normalization_enabled)
        self.assertFalse(settings.audio_skip_silence_enabled)

    def test_both_options_survive_saving_and_loading(self):
        settings = AppSettings()
        settings.audio_normalization_enabled = True
        settings.audio_skip_silence_enabled = True

        restored = AppSettings.from_dict(settings.to_dict())

        self.assertTrue(restored.audio_normalization_enabled)
        self.assertTrue(restored.audio_skip_silence_enabled)

    def test_old_settings_files_load_with_both_options_off(self):
        data = AppSettings().to_dict()
        data.pop("audio_normalization_enabled")
        data.pop("audio_skip_silence_enabled")

        restored = AppSettings.from_dict(data)

        self.assertFalse(restored.audio_normalization_enabled)
        self.assertFalse(restored.audio_skip_silence_enabled)


class ProcessingChainOrderTests(unittest.TestCase):
    def test_normalization_sits_between_the_effect_and_the_compressor(self):
        settings = _settings(audio_effect="hall", audio_compressor_mode="light", audio_normalization_enabled=True)

        chain = build_audio_processing_chain(settings, equalizer_chain="lavfi=[equalizer=f=60:t=q:w=1:g=3]")

        equalizer = chain.index("equalizer=f=60")
        effect = chain.index("aecho=")
        normalization = chain.index("dynaudnorm=")
        compressor = chain.index("acompressor=")
        limiter = chain.index("alimiter=")
        self.assertLess(equalizer, effect)
        self.assertLess(effect, normalization)
        self.assertLess(normalization, compressor)
        self.assertLess(compressor, limiter)

    def test_the_processing_chain_never_holds_the_silence_detector(self):
        settings = _settings(audio_skip_silence_enabled=True, audio_normalization_enabled=True)

        self.assertNotIn(SILENCE_DETECT_LABEL, build_audio_processing_chain(settings))

    def test_normalization_works_with_the_equalizer_off(self):
        settings = _settings(audio_normalization_enabled=True)

        self.assertEqual(build_audio_processing_chain(settings), build_mpv_normalization_filter(True))

    def test_everything_off_gives_an_empty_chain(self):
        self.assertEqual(build_audio_processing_chain(_settings()), "")
        self.assertEqual(default_audio_filter(_settings()), "")


class QuickPlayerChainTests(unittest.TestCase):
    def test_quick_player_gets_the_normalization(self):
        self.assertIn("dynaudnorm=", default_audio_filter(_settings(audio_normalization_enabled=True)))

    def test_quick_player_puts_the_silence_detector_last(self):
        chain = default_audio_filter(
            _settings(audio_skip_silence_enabled=True, audio_normalization_enabled=True, audio_compressor_mode="night")
        )

        self.assertTrue(chain.endswith("silencedetect=n=-45dB:d=0.6]"), chain)
        self.assertLess(chain.index("alimiter="), chain.index(f"@{SILENCE_DETECT_LABEL}:"))


if __name__ == "__main__":
    unittest.main()
