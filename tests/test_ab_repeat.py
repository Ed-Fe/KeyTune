"""Repetição A-B: os limites do trecho, a tecla no frame e os pontos no MPV."""

from __future__ import annotations

import os
import pathlib
import sys
import tempfile
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player import mpv_backend
from player.ab_repeat import MIN_AB_LENGTH_MS, ab_range_between_bookmarks, ordered_ab_range
from player.announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PLAYBACK
from player.bookmarks.store import Bookmark, BookmarkStore

from test_mpv_backend import _FakeMPVModule

try:
    from player.frames.playback.ab_repeat import AbRepeatMixin
except ImportError as exc:  # pragma: no cover - wx ausente
    AbRepeatMixin = None
    _WX_ERROR = exc


def _bookmarks(*positions):
    return [Bookmark(f"b{index}", position) for index, position in enumerate(positions)]


class RangeTests(unittest.TestCase):
    def test_points_come_back_in_order(self):
        self.assertEqual(ordered_ab_range(9_000, 3_000), (3_000, 9_000))
        self.assertEqual(ordered_ab_range(-5, 1_000), (0, 1_000))

    def test_a_too_short_stretch_is_refused(self):
        self.assertIsNone(ordered_ab_range(1_000, 1_000 + MIN_AB_LENGTH_MS - 1))
        self.assertEqual(ordered_ab_range(1_000, 1_000 + MIN_AB_LENGTH_MS), (1_000, 1_500))
        self.assertIsNone(ordered_ab_range("x", 3))

    def test_between_bookmarks_uses_the_one_before_and_the_one_after(self):
        bookmarks = _bookmarks(60_000, 10_000, 30_000)
        self.assertEqual(ab_range_between_bookmarks(bookmarks, 15_000), (10_000, 30_000))
        # Em cima de um marcador, o trecho começa nele.
        self.assertEqual(ab_range_between_bookmarks(bookmarks, 30_000), (30_000, 60_000))

    def test_before_the_first_bookmark_starts_at_the_beginning(self):
        self.assertEqual(ab_range_between_bookmarks(_bookmarks(10_000), 4_000), (0, 10_000))

    def test_after_the_last_bookmark_there_is_no_stretch(self):
        self.assertIsNone(ab_range_between_bookmarks(_bookmarks(10_000), 12_000))
        self.assertIsNone(ab_range_between_bookmarks([], 0))

    def test_a_bookmark_too_close_is_skipped(self):
        bookmarks = _bookmarks(10_000, 10_200, 20_000)
        self.assertEqual(ab_range_between_bookmarks(bookmarks, 10_000), (10_000, 20_000))


class _Media:
    is_live = False


class _Player:
    def __init__(self):
        self.media = _Media()
        self.time = 0
        self.loop = None
        self.seeks = []

    def get_media(self):
        return self.media

    def get_time(self):
        return self.time

    def set_time(self, value):
        self.time = value
        self.seeks.append(value)

    def set_ab_loop(self, start_ms, end_ms):
        self.loop = (start_ms, end_ms)
        return True

    def clear_ab_loop(self):
        self.loop = None

    def get_ab_loop(self):
        return self.loop


if AbRepeatMixin is not None:

    class _Frame(AbRepeatMixin):
        def __init__(self, player, store, media_path="/musica/faixa.flac"):
            self.player = player
            self.media_path = media_path
            self.announced = []
            self._bookmark_store = store

        def _bookmarks_store(self):
            return self._bookmark_store

        def _player_loaded_media_path(self, player_key=None):
            return self.media_path

        def _announce(self, message, category=None):
            self.announced.append((message, category))

        def _update_time_bar(self):
            pass


@unittest.skipIf(AbRepeatMixin is None, "wx indisponível")
class FrameTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.store = BookmarkStore(os.path.join(self._tmp.name, "bookmarks.json"))
        self.player = _Player()
        self.frame = _Frame(self.player, self.store)

    def tearDown(self):
        self._tmp.cleanup()

    def test_the_key_marks_start_then_end_then_turns_it_off(self):
        self.player.time = 5_000
        self.assertTrue(self.frame.toggle_ab_repeat())
        self.assertIsNone(self.player.loop)
        self.assertEqual(self.frame.announced[-1][1], ANNOUNCE_CONFIRMATIONS)
        self.assertIn("0:05", self.frame.announced[-1][0])

        self.player.time = 12_000
        self.assertTrue(self.frame.toggle_ab_repeat())
        self.assertEqual(self.player.loop, (5_000, 12_000))
        self.assertEqual(self.player.seeks[-1], 5_000)
        self.assertEqual(self.frame.announced[-1], ("Repetindo de 0:05 a 0:12.", ANNOUNCE_PLAYBACK))
        self.assertTrue(self.frame._ab_repeat_active())

        self.assertTrue(self.frame.toggle_ab_repeat())
        self.assertIsNone(self.player.loop)
        self.assertEqual(self.frame.announced[-1], ("Repetição A-B desligada.", ANNOUNCE_CONFIRMATIONS))

    def test_end_before_start_is_put_in_order(self):
        self.player.time = 20_000
        self.frame.toggle_ab_repeat()
        self.player.time = 8_000
        self.frame.toggle_ab_repeat()
        self.assertEqual(self.player.loop, (8_000, 20_000))

    def test_a_too_short_stretch_keeps_the_start(self):
        self.player.time = 5_000
        self.frame.toggle_ab_repeat()
        self.player.time = 5_100
        self.assertFalse(self.frame.toggle_ab_repeat())
        self.assertIsNone(self.player.loop)
        self.assertEqual(self.frame.announced[-1][1], ANNOUNCE_ERRORS)
        self.player.time = 9_000
        self.frame.toggle_ab_repeat()
        self.assertEqual(self.player.loop, (5_000, 9_000))

    def test_a_start_marked_on_another_file_does_not_carry_over(self):
        self.player.time = 5_000
        self.frame.toggle_ab_repeat()
        self.frame.media_path = "/musica/outra.flac"
        self.player.time = 9_000
        self.frame.toggle_ab_repeat()
        self.assertIsNone(self.player.loop)
        self.assertEqual(self.frame._ab_repeat_pending_start, ("/musica/outra.flac", 9_000))

    def test_clearing_a_pending_start_and_with_nothing_on(self):
        self.assertFalse(self.frame.clear_ab_repeat())
        self.assertEqual(self.frame.announced[-1], ("Nenhuma repetição A-B ligada.", ANNOUNCE_ERRORS))
        self.frame.toggle_ab_repeat()
        self.assertTrue(self.frame.clear_ab_repeat())
        self.assertEqual(self.frame.announced[-1], ("Início da repetição desmarcado.", ANNOUNCE_CONFIRMATIONS))

    def test_repeat_between_bookmarks(self):
        self.store.add(self.frame.media_path, 10_000)
        self.store.add(self.frame.media_path, 40_000)
        self.player.time = 25_000

        self.assertTrue(self.frame.repeat_between_bookmarks())

        self.assertEqual(self.player.loop, (10_000, 40_000))
        self.assertEqual(self.player.seeks[-1], 10_000)

    def test_repeat_between_bookmarks_without_bookmarks_or_after_the_last(self):
        self.assertFalse(self.frame.repeat_between_bookmarks())
        self.assertEqual(self.frame.announced[-1], ("Esta mídia não tem marcadores.", ANNOUNCE_ERRORS))
        self.store.add(self.frame.media_path, 10_000)
        self.player.time = 30_000
        self.assertFalse(self.frame.repeat_between_bookmarks())
        self.assertEqual(self.frame.announced[-1], ("Não há marcador depois deste ponto.", ANNOUNCE_ERRORS))

    def test_live_media_and_no_media_are_refused(self):
        self.player.media.is_live = True
        self.assertFalse(self.frame.toggle_ab_repeat())
        self.assertEqual(self.frame.announced[-1][1], ANNOUNCE_ERRORS)
        self.player.media = None
        self.assertFalse(self.frame.toggle_ab_repeat())
        self.assertEqual(self.frame.announced[-1], ("Nenhuma mídia carregada.", ANNOUNCE_ERRORS))

    def test_status_text(self):
        self.assertEqual(self.frame._ab_repeat_status_text(), "")
        self.player.time = 5_000
        self.frame.toggle_ab_repeat()
        self.assertEqual(self.frame._ab_repeat_status_text(), "Início da repetição em 0:05.")
        self.player.time = 65_000
        self.frame.toggle_ab_repeat()
        self.assertEqual(self.frame._ab_repeat_status_text(), "Repetindo de 0:05 a 1:05.")


class MPVPlayerAbLoopTests(unittest.TestCase):
    def setUp(self):
        self._previous_module = mpv_backend._mpv_module
        self.fake_module = _FakeMPVModule()
        mpv_backend._mpv_module = self.fake_module
        self.player = mpv_backend.MPVPlayer(video_output_enabled=False)
        self.core = self.fake_module.created_players[0]
        self.core.ab_loop_a = "no"
        self.core.ab_loop_b = "no"

    def tearDown(self):
        mpv_backend._mpv_module = self._previous_module

    def test_sets_b_before_a_in_seconds(self):
        self.assertTrue(self.player.set_ab_loop(1_500, 4_000))

        loop_sets = [(k, v) for k, v in self.core.option_sets if k.startswith("ab-loop")]
        self.assertEqual(loop_sets, [("ab-loop-b", 4.0), ("ab-loop-a", 1.5)])
        self.assertEqual(self.player.get_ab_loop(), (1_500, 4_000))

    def test_refuses_an_empty_or_reversed_stretch(self):
        self.assertFalse(self.player.set_ab_loop(4_000, 4_000))
        self.assertFalse(self.player.set_ab_loop(4_000, 1_000))
        self.assertIsNone(self.player.get_ab_loop())

    def test_clear_and_a_new_file_take_the_points_away(self):
        self.player.set_ab_loop(1_000, 2_000)
        self.player.clear_ab_loop()
        self.assertIsNone(self.player.get_ab_loop())

        self.player.set_ab_loop(1_000, 2_000)
        self.player.set_media(mpv_backend.MPVMedia("outra.mp3"))
        self.player.play()
        self.assertIsNone(self.player.get_ab_loop())


if __name__ == "__main__":
    unittest.main()
