from __future__ import annotations

import pathlib
import sys
import unittest

SRC_ROOT = pathlib.Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music.youtubejs_health import YouTubeJSHealth


class FakeClock:
    def __init__(self):
        self.now = 1000.0

    def __call__(self):
        return self.now


class YouTubeJSHealthTests(unittest.TestCase):
    def setUp(self):
        self.clock = FakeClock()
        self.health = YouTubeJSHealth(failures_before_pause=3, pause_seconds=300, clock=self.clock)

    def test_three_failures_in_a_row_pause_youtubejs_for_a_while(self):
        for _ in range(2):
            self.health.record_failure("blocked")
        self.assertFalse(self.health.is_paused())
        self.health.record_failure("timeout")
        self.assertTrue(self.health.is_paused())

        self.clock.now += 299
        self.assertTrue(self.health.is_paused())
        self.clock.now += 2
        self.assertFalse(self.health.is_paused())

    def test_a_success_starts_the_count_again(self):
        self.health.record_failure("connection")
        self.health.record_failure("unavailable")
        self.health.record_success()
        self.health.record_failure("blocked")
        self.health.record_failure("blocked")
        self.assertFalse(self.health.is_paused())

    def test_failures_caused_by_the_video_do_not_count(self):
        for reason in ("live", "age", "live", "age", ""):
            self.health.record_failure(reason)
        self.assertFalse(self.health.is_paused())

    def test_after_the_pause_it_takes_three_new_failures_to_pause_again(self):
        for _ in range(3):
            self.health.record_failure("blocked")
        self.clock.now += 301
        self.health.record_failure("blocked")
        self.health.record_failure("blocked")
        self.assertFalse(self.health.is_paused())


if __name__ == "__main__":
    unittest.main()
