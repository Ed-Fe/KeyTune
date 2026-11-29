"""ReplayGain: o modo, a leitura da track-list e a convivência com a normalização."""

from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player import mpv_backend
from player.equalizer.loudness import build_mpv_normalization_filter
from player.preferences import AppSettings
from player.replaygain import (
    DEFAULT_REPLAYGAIN_MODE,
    REPLAYGAIN_ALBUM,
    REPLAYGAIN_MODES,
    REPLAYGAIN_OFF,
    REPLAYGAIN_TRACK,
    mpv_replaygain_value,
    next_replaygain_mode,
    normalize_replaygain_mode,
    remove_filter_from_chain,
    replaygain_mode_descriptions,
    replaygain_mode_labels,
    split_filter_chain,
    track_list_has_replaygain,
)

from test_mpv_backend import _FakeMPVModule


NORMALIZATION = build_mpv_normalization_filter(True)
COMPRESSOR = "lavfi=[acompressor=threshold=0.178:ratio=2]"
CHAIN = f"lavfi=[equalizer=f=60:g=3,equalizer=f=170:g=1],{NORMALIZATION},{COMPRESSOR}"


def _track_list(gain=None, selected=True, kind="audio"):
    track = {"type": kind, "id": 1, "selected": selected}
    if gain is not None:
        track["replaygain-track-gain"] = gain
    return [{"type": "video", "id": 1, "selected": False}, track]


class ReplayGainModeTests(unittest.TestCase):
    def test_off_is_the_default_and_unknown_values_fall_back_to_it(self):
        self.assertEqual(DEFAULT_REPLAYGAIN_MODE, REPLAYGAIN_OFF)
        self.assertEqual(normalize_replaygain_mode(None), REPLAYGAIN_OFF)
        self.assertEqual(normalize_replaygain_mode("qualquer"), REPLAYGAIN_OFF)
        self.assertEqual(normalize_replaygain_mode(" Album "), REPLAYGAIN_ALBUM)

    def test_cycling_goes_through_every_mode_and_back(self):
        self.assertEqual(next_replaygain_mode(REPLAYGAIN_OFF), REPLAYGAIN_TRACK)
        self.assertEqual(next_replaygain_mode(REPLAYGAIN_TRACK), REPLAYGAIN_ALBUM)
        self.assertEqual(next_replaygain_mode(REPLAYGAIN_ALBUM), REPLAYGAIN_OFF)

    def test_each_mode_maps_to_the_mpv_option(self):
        self.assertEqual(mpv_replaygain_value(REPLAYGAIN_OFF), "no")
        self.assertEqual(mpv_replaygain_value(REPLAYGAIN_TRACK), "track")
        self.assertEqual(mpv_replaygain_value(REPLAYGAIN_ALBUM), "album")
        self.assertEqual(mpv_replaygain_value("errado"), "no")

    def test_every_mode_has_a_label_and_a_description(self):
        labels = replaygain_mode_labels()
        descriptions = replaygain_mode_descriptions()
        for mode in REPLAYGAIN_MODES:
            self.assertTrue(labels[mode])
            self.assertTrue(descriptions[mode])


class TrackListTests(unittest.TestCase):
    def test_selected_audio_track_with_track_gain_counts(self):
        self.assertTrue(track_list_has_replaygain(_track_list(gain=-6.0)))

    def test_without_track_gain_it_does_not_count(self):
        # O MPV ignora o ganho do álbum sozinho.
        tracks = _track_list()
        tracks[1]["replaygain-album-gain"] = -4.0
        self.assertFalse(track_list_has_replaygain(tracks))

    def test_only_audio_tracks_count(self):
        self.assertFalse(track_list_has_replaygain(_track_list(gain=-6.0, kind="video")))

    def test_without_a_selected_track_the_first_audio_track_is_used(self):
        self.assertTrue(track_list_has_replaygain(_track_list(gain=-6.0, selected=False)))

    def test_bad_values_count_as_no_replaygain(self):
        self.assertFalse(track_list_has_replaygain(None))
        self.assertFalse(track_list_has_replaygain("texto"))
        self.assertFalse(track_list_has_replaygain([None, 3]))


class FilterChainTests(unittest.TestCase):
    def test_split_keeps_lavfi_groups_whole(self):
        self.assertEqual(
            split_filter_chain(CHAIN),
            ["lavfi=[equalizer=f=60:g=3,equalizer=f=170:g=1]", NORMALIZATION, COMPRESSOR],
        )

    def test_remove_takes_out_only_the_whole_filter(self):
        self.assertEqual(
            remove_filter_from_chain(CHAIN, NORMALIZATION),
            f"lavfi=[equalizer=f=60:g=3,equalizer=f=170:g=1],{COMPRESSOR}",
        )

    def test_remove_leaves_the_chain_alone_when_the_filter_is_not_there(self):
        self.assertEqual(remove_filter_from_chain(COMPRESSOR, NORMALIZATION), COMPRESSOR)
        self.assertEqual(remove_filter_from_chain(CHAIN, ""), CHAIN)
        self.assertEqual(remove_filter_from_chain(NORMALIZATION, NORMALIZATION), "")


class ReplayGainSettingsTests(unittest.TestCase):
    def test_starts_off_and_survives_saving(self):
        settings = AppSettings()
        self.assertEqual(settings.audio_replaygain_mode, REPLAYGAIN_OFF)
        settings.audio_replaygain_mode = REPLAYGAIN_ALBUM

        restored = AppSettings.from_dict(settings.to_dict())

        self.assertEqual(restored.audio_replaygain_mode, REPLAYGAIN_ALBUM)

    def test_old_or_damaged_files_load_with_it_off(self):
        data = AppSettings().to_dict()
        data.pop("audio_replaygain_mode")
        self.assertEqual(AppSettings.from_dict(data).audio_replaygain_mode, REPLAYGAIN_OFF)
        data["audio_replaygain_mode"] = 42
        self.assertEqual(AppSettings.from_dict(data).audio_replaygain_mode, REPLAYGAIN_OFF)


class MPVPlayerReplayGainTests(unittest.TestCase):
    def setUp(self):
        self._previous_module = mpv_backend._mpv_module
        self.fake_module = _FakeMPVModule()
        mpv_backend._mpv_module = self.fake_module
        self.player = mpv_backend.MPVPlayer(video_output_enabled=False)
        self.core = self.fake_module.created_players[0]

    def tearDown(self):
        mpv_backend._mpv_module = self._previous_module

    def _load(self, track_list):
        self.core.track_list = track_list
        self.player.set_media(mpv_backend.MPVMedia("faixa.flac"))
        self.player.play()
        self.core.callbacks["file-loaded"](object())

    def _af_writes(self):
        return [value for key, value in self.core.option_sets if key == "af"]

    def test_mode_sets_the_mpv_option_once(self):
        self.player.set_replaygain_mode(REPLAYGAIN_TRACK)
        self.player.set_replaygain_mode(REPLAYGAIN_TRACK)

        self.assertEqual([v for k, v in self.core.option_sets if k == "replaygain"], ["track"])
        self.assertEqual(self.player.get_replaygain_mode(), "track")

    def test_file_with_replaygain_plays_without_the_normalization(self):
        self.player.set_replaygain_mode(REPLAYGAIN_TRACK)
        self.player.set_audio_filters(CHAIN, replaygain_replaces=NORMALIZATION)
        self.assertEqual(self.core.af, CHAIN)

        self._load(_track_list(gain=-6.0))

        self.assertTrue(self.player.media_has_replaygain())
        self.assertNotIn("dynaudnorm", self.core.af)
        self.assertIn("acompressor", self.core.af)

    def test_file_without_replaygain_keeps_the_normalization(self):
        self.player.set_replaygain_mode(REPLAYGAIN_TRACK)
        self.player.set_audio_filters(CHAIN, replaygain_replaces=NORMALIZATION)
        self._load(_track_list(gain=-6.0))

        self._load(_track_list())

        self.assertFalse(self.player.media_has_replaygain())
        self.assertEqual(self.core.af, CHAIN)

    def test_with_the_mode_off_the_normalization_stays_on_every_file(self):
        self.player.set_audio_filters(CHAIN, replaygain_replaces=NORMALIZATION)

        self._load(_track_list(gain=-6.0))

        self.assertEqual(self.core.af, CHAIN)

    def test_turning_the_mode_on_or_off_rewrites_the_chain_for_the_loaded_file(self):
        self.player.set_audio_filters(CHAIN, replaygain_replaces=NORMALIZATION)
        self._load(_track_list(gain=-6.0))

        self.player.set_replaygain_mode(REPLAYGAIN_ALBUM)
        self.assertNotIn("dynaudnorm", self.core.af)

        self.player.set_replaygain_mode(REPLAYGAIN_OFF)
        self.assertEqual(self.core.af, CHAIN)

    def test_the_chain_is_not_rewritten_when_nothing_changes(self):
        self.player.set_replaygain_mode(REPLAYGAIN_TRACK)
        self.player.set_audio_filters(CHAIN, replaygain_replaces=NORMALIZATION)
        self._load(_track_list())
        writes = len(self._af_writes())

        # Um seek dispara playback-restart, que passa pelo mesmo caminho.
        self.core.callbacks["playback-restart"](object())
        self._load(_track_list())

        self.assertEqual(len(self._af_writes()), writes)



class AutoDJGainTests(unittest.TestCase):
    """O ajuste de volume do AutoDJ só sai quando outro ajuste já cuida da faixa."""

    def _frame(self, *, normalization=False, mode=REPLAYGAIN_OFF, has_replaygain=False):
        from player.frames.playback.crossfade import CrossfadeMixin

        player = SimpleNamespace(media_has_replaygain=lambda: has_replaygain)
        frame = CrossfadeMixin()
        frame.settings = SimpleNamespace(audio_normalization_enabled=normalization, audio_replaygain_mode=mode)
        frame._players = {"a": player}
        return frame

    def test_a_file_without_replaygain_keeps_the_autodj_gain(self):
        frame = self._frame(mode=REPLAYGAIN_TRACK, has_replaygain=False)
        self.assertFalse(frame._replaygain_levels_player("a"))
        self.assertFalse(frame._volume_normalization_on())

    def test_a_file_with_replaygain_drops_the_autodj_gain(self):
        self.assertTrue(self._frame(mode=REPLAYGAIN_ALBUM, has_replaygain=True)._replaygain_levels_player("a"))

    def test_with_the_mode_off_the_stored_gain_does_not_count(self):
        self.assertFalse(self._frame(mode=REPLAYGAIN_OFF, has_replaygain=True)._replaygain_levels_player("a"))

    def test_the_gain_is_unknown_until_the_new_file_opens(self):
        player = mpv_backend.MPVPlayer.__new__(mpv_backend.MPVPlayer)
        player._media_has_replaygain = True
        player._media_replaygain_known = False
        self.assertFalse(player.media_has_replaygain())


if __name__ == "__main__":
    unittest.main()
