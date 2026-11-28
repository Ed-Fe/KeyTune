import sys
import unittest
from datetime import date
from pathlib import Path
from unittest.mock import patch

SRC_ROOT = Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.easter_eggs import KonamiDetector, MaxVolumeCounter, special_date_message


class KonamiDetectorTests(unittest.TestCase):
    UP, DOWN, LEFT, RIGHT = range(1, 5)
    SEQUENCE = (UP, UP, DOWN, DOWN, LEFT, RIGHT, LEFT, RIGHT, ord("B"), ord("A"))

    def setUp(self):
        self.detector = KonamiDetector(self.UP, self.DOWN, self.LEFT, self.RIGHT)
        self.now = 100.0

    def feed(self, keys, gap=0.2):
        results = []
        for key in keys:
            self.now += gap
            results.append(self.detector.feed(key, self.now))
        return results

    def test_completes_only_on_final_key_and_can_repeat(self):
        for _ in range(2):
            self.assertEqual([r.completed for r in self.feed(self.SEQUENCE)], [False] * 9 + [True])

    def test_only_the_end_of_the_code_is_kept_from_the_shortcuts(self):
        self.assertEqual([r.consumed for r in self.feed(self.SEQUENCE)], [False] * 6 + [True] * 4)

    def test_a_and_b_outside_the_code_reach_the_shortcuts(self):
        keys = (ord("A"), ord("B"), ord("A"), *self.SEQUENCE[:4], ord("A"), ord("B"))
        self.assertFalse(any(r.consumed for r in self.feed(keys)))

    def test_after_the_code_the_a_is_a_shortcut_again(self):
        self.feed(self.SEQUENCE)
        self.assertFalse(self.feed([ord("A")])[0].consumed)

    def test_a_late_key_is_a_shortcut(self):
        self.feed(self.SEQUENCE[:9])
        late = self.feed([ord("A")], gap=2.5)[0]
        self.assertFalse(late.consumed or late.completed)

    def test_a_modifier_restarts_the_code(self):
        self.feed(self.SEQUENCE[:9])
        self.feed([None])
        self.assertFalse(self.feed([ord("A")])[0].consumed)

    def test_an_extra_up_arrow_still_completes_the_sequence(self):
        self.assertTrue(self.feed((self.UP, *self.SEQUENCE))[-1].completed)


class MaxVolumeCounterTests(unittest.TestCase):
    def test_only_the_fifth_attempt_at_maximum_triggers(self):
        counter = MaxVolumeCounter()
        self.assertFalse(counter.feed(95, 5))
        self.assertEqual(
            [counter.feed(100, 5) for _ in range(6)],
            [False, False, False, False, True, False],
        )

    def test_lowering_volume_restarts_the_count(self):
        counter = MaxVolumeCounter()
        for _ in range(4):
            self.assertFalse(counter.feed(100, 5))
        self.assertFalse(counter.feed(100, -5))
        for _ in range(4):
            self.assertFalse(counter.feed(100, 5))
        self.assertTrue(counter.feed(100, 5))


class SpecialDateTests(unittest.TestCase):
    def test_special_dates_and_an_ordinary_day(self):
        cases = (
            (date(2026, 12, 25), "Feliz Natal! O KeyTune deseja boas festas."),
            (date(2027, 1, 1), "Feliz ano novo!"),
            (date(2027, 4, 1), "Hoje é 1º de abril. Cuidado com o que você ouve!"),
            (date(2027, 4, 2), None),
        )
        with patch("player.easter_eggs._", side_effect=lambda message: message):
            for day, expected in cases:
                with self.subTest(day=day):
                    self.assertEqual(special_date_message(day), expected)
