from dataclasses import replace
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.download.names import InvalidNamePattern, parse_pattern, preferred_stem
from player.download.plan import DownloadChoice, DownloadItem
from player.download.runner import output_template


class DownloadNamesTests(unittest.TestCase):
    def setUp(self):
        self.choice = DownloadChoice("audio", "original", "best", 0, ".")
        self.item = DownloadItem(
            "https://example.invalid/track",
            "Artista — Canção",
            position=7,
            playlist_size=103,
            artist="Artista",
            name_title="Canção",
            playlist="Minha seleção",
        )

    def render(self, *, number=False, pattern="", item=None):
        return preferred_stem(
            self.item if item is None else item,
            replace(self.choice, number_playlist=number, name_pattern=pattern),
            "Artista — Canção",
        )

    def test_existing_name_is_unchanged_when_no_option_is_enabled(self):
        self.assertEqual(self.render(), "Artista — Canção")

    def test_numbers_in_original_list_position_with_enough_digits(self):
        self.assertEqual(self.render(number=True), "007 - Artista — Canção")
        self.assertEqual(self.render(number=True, item=replace(self.item, playlist_size=12)), "07 - Artista — Canção")

    def test_template_number_not_duplicated_and_missing_separators_removed(self):
        self.assertEqual(self.render(number=True, pattern="{playlist} - {number} - {title}"),
                         "Minha seleção - 007 - Canção")
        self.assertEqual(self.render(pattern="{número}_{artista} - {Título}", item=replace(self.item, artist="")),
                         "Canção")
        self.assertEqual(self.render(number=True, pattern="{número}_{artista} - {Título}",
                                     item=replace(self.item, artist="")), "007 - Canção")
        self.assertEqual(self.render(number=True, pattern="pré-fixo - {título}"), "007 - pré-fixo - Canção")

    def test_metadata_cannot_create_path_or_change_output_syntax(self):
        name = self.render(pattern="{title}", item=replace(self.item, name_title="..\\pasta/100% %(id)s"))
        self.assertEqual(name, "_pasta_100% %(id)s")
        self.assertEqual(output_template(name), "_pasta_100%% %%(id)s.%(ext)s")
        self.assertEqual(self.render(pattern="{title}", item=replace(self.item, name_title="nul.txt")), "_nul.txt")
        self.assertEqual(self.render(pattern="{title}", item=replace(self.item, name_title="ab\x9fc")), "ab_c")

    def test_rejects_bad_templates_and_limits_unicode_filename_length(self):
        for pattern in ("", "../{title}", r"nome\{title}", "%(title)s", "{year}", "{title",
                        "model\x7f", "model\x9f", "🎵" * 81):
            with self.subTest(pattern=pattern), self.assertRaises(InvalidNamePattern):
                parse_pattern(pattern)
        name = self.render(number=True, pattern="{title}", item=replace(self.item, name_title="🎵" * 100))
        self.assertTrue(name.startswith("007 - "))
        self.assertLessEqual(len(name.encode("utf-16-le")) // 2, 120)
