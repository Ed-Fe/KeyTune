from __future__ import annotations

import math
import pathlib
import sys
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.chapters.models import (
    Chapter,
    chapter_announcement,
    chapter_index_at,
    chapter_list_label,
    chapter_title,
    chapters_from_mpv,
    chapters_from_seconds,
    next_chapter_index,
    normalize_chapters,
    previous_chapter_index,
)
from player.keyboard.shortcuts import SCOPE_LOCAL, action_by_id, effective_bindings, find_conflicts
from player.position_text import format_position


CHAPTERS = (
    Chapter("Abertura", 0),
    Chapter("Parte um", 60_000),
    Chapter("", 120_000),
    Chapter("Final", 3_725_000),
)


class ReadingChaptersTests(unittest.TestCase):
    def test_mpv_chapter_list_becomes_sorted_chapters(self):
        entries = [
            {"time": 120.0, "title": "  Parte   dois "},
            {"time": 0.0, "title": "Abertura"},
            {"time": 60.5},
            {"title": "sem tempo"},
            {"time": "x"},
            {"time": math.nan, "title": "inválido"},
            "não é um dicionário",
        ]
        self.assertEqual(
            chapters_from_mpv(entries),
            (Chapter("Abertura", 0), Chapter("", 60_500), Chapter("Parte dois", 120_000)),
        )

    def test_empty_or_missing_list_has_no_chapters(self):
        self.assertEqual(chapters_from_mpv(None), ())
        self.assertEqual(chapters_from_mpv([]), ())

    def test_duplicates_keep_the_titled_one_and_negatives_start_at_zero(self):
        chapters = normalize_chapters(
            [Chapter("", 10_000), Chapter("Com nome", 10_000), Chapter("Antes", -500), Chapter("Outro", 10_000)]
        )
        self.assertEqual(chapters, (Chapter("Antes", 0), Chapter("Com nome", 10_000)))

    def test_youtube_pairs_become_chapters(self):
        self.assertEqual(
            chapters_from_seconds([("Fim", 90), ("Início", 0), ("ruim", "x")]),
            (Chapter("Início", 0), Chapter("Fim", 90_000)),
        )


class ChapterNavigationTests(unittest.TestCase):
    def test_index_at_position(self):
        self.assertEqual(chapter_index_at(CHAPTERS, 0), 0)
        self.assertEqual(chapter_index_at(CHAPTERS, 59_999), 0)
        self.assertEqual(chapter_index_at(CHAPTERS, 60_000), 1)
        self.assertEqual(chapter_index_at(CHAPTERS, 5_000_000), 3)
        self.assertEqual(chapter_index_at((Chapter("Depois", 5_000),), 1_000), -1)
        self.assertEqual(chapter_index_at((), 1_000), -1)

    def test_next_chapter(self):
        self.assertEqual(next_chapter_index(CHAPTERS, 0), 1)
        self.assertEqual(next_chapter_index(CHAPTERS, 70_000), 2)
        # Logo antes do início, por arredondamento: não fica parado no mesmo capítulo.
        self.assertEqual(next_chapter_index(CHAPTERS, 59_900), 2)
        self.assertIsNone(next_chapter_index(CHAPTERS, 3_725_000))
        self.assertIsNone(next_chapter_index((), 0))

    def test_previous_chapter_restarts_the_current_one_after_a_few_seconds(self):
        self.assertEqual(previous_chapter_index(CHAPTERS, 90_000), 1)
        self.assertEqual(previous_chapter_index(CHAPTERS, 61_000), 0)
        self.assertIsNone(previous_chapter_index(CHAPTERS, 1_000))
        self.assertEqual(previous_chapter_index(CHAPTERS, 10_000), 0)
        self.assertIsNone(previous_chapter_index((Chapter("Depois", 5_000),), 1_000))
        self.assertIsNone(previous_chapter_index((), 1_000))

    def test_titles_announcement_and_list_label(self):
        self.assertEqual(chapter_title(CHAPTERS, 2), "Capítulo 3")
        self.assertEqual(chapter_announcement(CHAPTERS, 1), "Parte um, capítulo 2 de 4.")
        self.assertEqual(chapter_list_label(CHAPTERS, 3), "Final, 1:02:05")
        self.assertEqual(chapter_list_label(CHAPTERS, 1), "Parte um, 1:00")


class PositionTextTests(unittest.TestCase):
    def test_format_position(self):
        self.assertEqual(format_position(0), "0:00")
        self.assertEqual(format_position(65_400), "1:05")
        self.assertEqual(format_position(3_725_000), "1:02:05")
        self.assertEqual(format_position(-10), "0:00")
        self.assertEqual(format_position(None), "0:00")


class ChapterShortcutTests(unittest.TestCase):
    def test_defaults_and_their_handlers(self):
        expected = {
            "PageUp": ("previous_chapter", "go_to_previous_chapter"),
            "PageDown": ("next_chapter", "go_to_next_chapter"),
            "Ctrl+Alt+P": ("media_chapters", "on_show_media_chapters"),
            "Ctrl+M": ("add_bookmark", "add_bookmark_here"),
            "Shift+PageUp": ("previous_bookmark", "go_to_previous_bookmark"),
            "Shift+PageDown": ("next_bookmark", "go_to_next_bookmark"),
            "Ctrl+Alt+M": ("bookmarks_list", "show_bookmark_list"),
        }
        bindings = effective_bindings({}, SCOPE_LOCAL)
        for shortcut, (action_id, handler) in expected.items():
            self.assertEqual(find_conflicts(bindings, shortcut), [action_id], shortcut)
            self.assertEqual(action_by_id(action_id, SCOPE_LOCAL).handler, handler)

    def test_track_shortcuts_are_untouched(self):
        bindings = effective_bindings({}, SCOPE_LOCAL)
        self.assertEqual(find_conflicts(bindings, "Ctrl+PageUp"), ["previous_track"])
        self.assertEqual(find_conflicts(bindings, "Ctrl+PageDown"), ["next_track"])


if __name__ == "__main__":
    unittest.main()
