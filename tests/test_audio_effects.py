from __future__ import annotations

import math
import pathlib
import sys
import unittest
from types import SimpleNamespace


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.equalizer import spatial
from player.equalizer.room import ROOM_BANDS
from player.equalizer.backend import build_mpv_equalizer_filter, default_audio_filter, load_equalizer_catalog
from player.equalizer.effects import EFFECT_NONE, EFFECTS, build_mpv_effect_filter, effect_descriptions, effect_labels, normalize_effect
from player.preferences import AppSettings


class AudioEffectTests(unittest.TestCase):
    def test_no_effect_adds_no_filter(self):
        self.assertEqual(build_mpv_effect_filter(EFFECT_NONE), "")
        self.assertEqual(normalize_effect("disco"), EFFECT_NONE)

    def test_every_effect_has_a_filter_label_and_description(self):
        for effect in EFFECTS[1:]:
            self.assertTrue(build_mpv_effect_filter(effect).startswith("lavfi="), effect)
        for effect in EFFECTS:
            self.assertTrue(effect_labels()[effect])
            self.assertTrue(effect_descriptions()[effect])

    def test_the_removed_karaoke_becomes_no_effect(self):
        self.assertEqual(AppSettings.from_dict({"audio_effect": "karaoke"}).audio_effect, EFFECT_NONE)

    def test_the_effect_survives_saving_and_loading(self):
        settings = AppSettings()
        settings.audio_effect = "8d"
        self.assertEqual(AppSettings.from_dict(settings.to_dict()).audio_effect, "8d")

    def test_quick_player_puts_the_effect_before_the_compressor(self):
        settings = SimpleNamespace(equalizer_enabled=False, audio_effect="hall", audio_compressor_mode="light")
        chain = default_audio_filter(settings)
        self.assertLess(chain.index("aecho="), chain.index("acompressor="))


class EightDRoomTests(unittest.TestCase):
    def test_the_room_graph_is_passed_with_its_exact_length(self):
        chain = build_mpv_effect_filter("8d")
        prefix, _, rest = chain.partition("lavfi=graph=%")
        length, _, graph = rest.partition("%")
        self.assertEqual(int(length), len(graph.encode("utf-8")))
        self.assertIn("acrossover=", graph)
        self.assertIn("afir=", graph)
        self.assertIn("amix=", graph)


class EightDHeadModelTests(unittest.TestCase):
    """Os ganhos do modelo, avaliados como o FFmpeg os avalia."""

    def _gain(self, side, band, degrees):
        _limit, shadow, front = spatial._BANDS[band]
        expression = spatial._ear_gain(side, shadow, front, str(math.radians(degrees)))
        return 20 * math.log10(eval(expression, {"exp": math.exp, "sin": math.sin, "cos": math.cos, "pow": pow}))

    def test_the_far_ear_hears_less_the_higher_the_sound(self):
        differences = [self._gain(1, band, 90) - self._gain(-1, band, 90) for band in range(len(spatial._BANDS))]
        self.assertEqual(differences, sorted(differences))
        self.assertGreater(differences[-1], 15)

    def test_front_and_back_differ_in_timbre_and_not_between_the_ears(self):
        treble_drop = self._gain(1, 3, 0) - self._gain(1, 3, 180)
        mids_drop = self._gain(1, 1, 0) - self._gain(1, 1, 180)
        self.assertGreater(treble_drop, 8)
        self.assertLess(mids_drop, 0)
        self.assertAlmostEqual(self._gain(1, 3, 180), self._gain(-1, 3, 180))

    def test_the_room_is_diffuse_and_differs_in_each_ear(self):
        self.assertNotIn("aecho", spatial.build_8d_graph())
        seeds = [seed for *_rest, pair in ROOM_BANDS for seed in pair]
        self.assertEqual(len(seeds), len(set(seeds)))

    def test_the_bass_stays_put(self):
        graph = spatial.build_8d_graph()
        for source in (0, 1):
            bass = next(part for part in graph.split(";") if part.startswith(f"[s{source}bass]"))
            self.assertNotIn("eval=frame", bass)

    def test_the_delays_cover_a_head_without_going_negative(self):
        widest = max(spatial._TAPS) * spatial._TAP_SPACING
        self.assertGreaterEqual(widest, spatial._MAX_DELAY)
        self.assertGreaterEqual(spatial._BASE_DELAY - widest, 0)


class AmbiencePresetTests(unittest.TestCase):
    def test_no_preset_uses_the_vibrato_filter(self):
        # O vibrato do FFmpeg solta picos sem limite em sons sustentados.
        catalog = load_equalizer_catalog()
        for preset in catalog.builtin_presets:
            chain = build_mpv_equalizer_filter(preset, band_frequencies_hz=catalog.band_frequencies_hz)
            self.assertNotIn("vibrato=", chain, preset.builtin_key)

    def test_ambience_presets_shape_the_band(self):
        catalog = load_equalizer_catalog()
        presets = {preset.builtin_key: preset for preset in catalog.builtin_presets}
        expected = {
            "amradio": "lowpass=f=4500",
            "telephone": "lowpass=f=3400",
            "vinyl": "lowpass=f=9000",
            "neighborparty": "lowpass=f=350",
            "carsound": "bass=g=8",
        }
        for key, fragment in expected.items():
            chain = build_mpv_equalizer_filter(presets[key], band_frequencies_hz=catalog.band_frequencies_hz)
            self.assertIn(fragment, chain, key)
            self.assertEqual(chain.count("alimiter="), 1, key)


if __name__ == "__main__":
    unittest.main()
