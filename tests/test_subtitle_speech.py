from __future__ import annotations

import os
import pathlib
import sys
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.keyboard.shortcuts import SCOPE_LOCAL, actions, effective_bindings, find_conflicts
from player.preferences.models import AppSettings
from player.subtitle_text import (
    SubtitleSpeech,
    is_image_subtitle,
    note_seek,
    sibling_subtitle_files,
    subtitle_speech_text,
    take_line,
)


class SubtitleSpeechTextTests(unittest.TestCase):
    def test_strips_ass_html_and_line_breaks(self):
        raw = "{\\an8}<b>Olá</b>\\N<font color=\"white\">ação</font>\nsegunda linha"
        self.assertEqual(subtitle_speech_text(raw), "Olá ação segunda linha")

    def test_empty_and_bytes(self):
        self.assertEqual(subtitle_speech_text(None), "")
        self.assertEqual(subtitle_speech_text("   "), "")
        self.assertEqual(subtitle_speech_text("Ação".encode("utf-8")), "Ação")

    def test_image_tracks(self):
        self.assertTrue(is_image_subtitle({"image": True, "codec": "subrip"}))
        self.assertTrue(is_image_subtitle({"codec": "hdmv_pgs_subtitle"}))
        self.assertTrue(is_image_subtitle({"codec": "dvd_subtitle"}))
        self.assertFalse(is_image_subtitle({"codec": "subrip", "image": False}))
        self.assertFalse(is_image_subtitle(None))


class TakeLineTests(unittest.TestCase):
    def test_speaks_once_until_the_line_changes(self):
        state = SubtitleSpeech()
        self.assertEqual(take_line(state, "Oi", player_key="primary", epoch=1), "Oi")
        self.assertEqual(take_line(state, "Oi", player_key="primary", epoch=1), "")
        self.assertEqual(take_line(state, "Tchau", player_key="primary", epoch=1), "Tchau")

    def test_pause_does_not_repeat_and_a_seek_does(self):
        state = SubtitleSpeech()
        take_line(state, "Oi", player_key="primary", epoch=1)
        self.assertEqual(take_line(state, "Oi", player_key="primary", epoch=1), "")
        note_seek(state)
        self.assertEqual(take_line(state, "", player_key="primary", epoch=1), "")
        self.assertEqual(take_line(state, "Oi", player_key="primary", epoch=1), "Oi")
        self.assertEqual(take_line(state, "Oi", player_key="primary", epoch=1), "")

    def test_the_same_line_after_a_gap_is_spoken_again(self):
        state = SubtitleSpeech()
        spoken = [
            take_line(state, "Nao.", player_key="primary", epoch=1),
            take_line(state, "", player_key="primary", epoch=1),
            take_line(state, "Nao.", player_key="primary", epoch=1),
        ]
        self.assertEqual(spoken, ["Nao.", "", "Nao."])

    def test_a_new_load_forgets_the_previous_line(self):
        state = SubtitleSpeech()
        take_line(state, "Oi", player_key="primary", epoch=1)
        self.assertEqual(take_line(state, "Oi", player_key="secondary", epoch=1), "Oi")
        self.assertEqual(take_line(state, "Oi", player_key="secondary", epoch=2), "Oi")


class SiblingSubtitleTests(unittest.TestCase):
    def test_language_variant_is_kept_and_lyrics_and_other_titles_are_not(self):
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            media = os.path.join(directory, "Filme.mkv")
            open(media, "w").close()
            kept = [
                "Filme.srt",
                "Filme.pt-BR.srt",
                "filme.en.ass",
            ]
            ignored = ["Filme.lrc", "Filme 2.srt", "Filme-extra.srt", "notas.txt"]
            for name in kept + ignored:
                open(os.path.join(directory, name), "w").close()

            found = [os.path.basename(path) for path in sibling_subtitle_files(media)]

        self.assertEqual(found, ["Filme.srt", "Filme.pt-BR.srt", "filme.en.ass"])


class SubtitlePreferenceTests(unittest.TestCase):
    def test_defaults_round_trip(self):
        settings = AppSettings.from_dict({})
        self.assertTrue(settings.read_subtitles)
        self.assertTrue(settings.subtitle_speech_interrupt)
        restored = AppSettings.from_dict(settings.to_dict())
        self.assertTrue(restored.read_subtitles)
        self.assertTrue(restored.subtitle_speech_interrupt)

    def test_stored_values_round_trip(self):
        settings = AppSettings(read_subtitles=False, subtitle_speech_interrupt=False)
        restored = AppSettings.from_dict(settings.to_dict())
        self.assertFalse(restored.read_subtitles)
        self.assertFalse(restored.subtitle_speech_interrupt)


class SubtitleShortcutTests(unittest.TestCase):
    def test_ctrl_alt_g_is_read_subtitles_and_unique(self):
        action = next(item for item in actions(SCOPE_LOCAL) if item.action_id == "toggle_read_subtitles")
        self.assertEqual(action.default, "Ctrl+Alt+G")
        self.assertEqual(action.handler, "on_toggle_read_subtitles")
        bindings = effective_bindings({})
        self.assertEqual(find_conflicts(bindings, "Ctrl+Alt+G"), ["toggle_read_subtitles"])
