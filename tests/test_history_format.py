"""Textos das colunas do histórico: dia relativo e tipo de cada item."""

from __future__ import annotations

import os
import pathlib
import sys
import tempfile
import unittest
from datetime import datetime


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.smart_library.history_format import format_media_type, format_played_when
from player.smart_library.media_type import (
    MEDIA_TYPE_LINK,
    MEDIA_TYPE_LOCAL,
    MEDIA_TYPE_PODCAST,
    MEDIA_TYPE_RADIO,
    MEDIA_TYPE_YOUTUBE_MUSIC,
    MEDIA_TYPE_YOUTUBE_VIDEO,
    classify_media_type,
)


def _epoch(year, month, day, hour, minute):
    """Epoch de um horário local, como o histórico grava e exibe."""
    return datetime(year, month, day, hour, minute).timestamp()


# Sábado, 12/12/2026, 20:00 no horário local.
NOW = _epoch(2026, 12, 12, 20, 0)


class FormatPlayedWhenTests(unittest.TestCase):
    def test_today_shows_only_the_time(self):
        self.assertEqual(format_played_when(_epoch(2026, 12, 12, 14, 32), NOW), "hoje, 14:32")

    def test_just_after_midnight_is_still_today(self):
        self.assertEqual(format_played_when(_epoch(2026, 12, 12, 0, 5), NOW), "hoje, 00:05")

    def test_yesterday_is_named(self):
        self.assertEqual(format_played_when(_epoch(2026, 12, 11, 9, 10), NOW), "ontem, 09:10")

    def test_yesterday_late_at_night_counts_by_calendar_day(self):
        now = _epoch(2026, 12, 12, 0, 30)
        self.assertEqual(format_played_when(_epoch(2026, 12, 11, 23, 50), now), "ontem, 23:50")

    def test_two_to_six_days_ago_show_the_weekday(self):
        cases = {
            10: "quinta-feira, 08:00",
            9: "quarta-feira, 08:00",
            8: "terça-feira, 08:00",
            7: "segunda-feira, 08:00",
            6: "domingo, 08:00",
        }
        for day, expected in cases.items():
            with self.subTest(day=day):
                self.assertEqual(format_played_when(_epoch(2026, 12, day, 8, 0), NOW), expected)

    def test_saturday_and_friday_names(self):
        now = _epoch(2026, 12, 16, 12, 0)  # quarta-feira
        self.assertEqual(format_played_when(_epoch(2026, 12, 12, 7, 0), now), "sábado, 07:00")
        self.assertEqual(format_played_when(_epoch(2026, 12, 11, 7, 0), now), "sexta-feira, 07:00")

    def test_a_week_or_more_ago_shows_the_date(self):
        self.assertEqual(format_played_when(_epoch(2026, 12, 5, 14, 32), NOW), "05/12/2026 14:32")
        self.assertEqual(format_played_when(_epoch(2025, 3, 1, 7, 5), NOW), "01/03/2025 07:05")

    def test_a_future_play_shows_the_date(self):
        self.assertEqual(format_played_when(_epoch(2026, 12, 13, 10, 0), NOW), "13/12/2026 10:00")

    def test_an_unknown_epoch_says_so(self):
        self.assertEqual(format_played_when(0, NOW), "data desconhecida")
        self.assertEqual(format_played_when(None, NOW), "data desconhecida")
        self.assertEqual(format_played_when("inválido", NOW), "data desconhecida")

    def test_now_defaults_to_the_current_time(self):
        self.assertTrue(format_played_when(datetime.now().timestamp()).startswith("hoje, "))


class MediaTypeTests(unittest.TestCase):
    def test_each_kind_of_media(self):
        local_path = os.path.join(tempfile.gettempdir(), "Música", "faixa.mp3")
        cases = {
            local_path: MEDIA_TYPE_LOCAL,
            "C:\\Musica\\faixa.flac": MEDIA_TYPE_LOCAL,
            "file:///C:/Musica/faixa.flac": MEDIA_TYPE_LOCAL,
            "https://music.youtube.com/watch?v=abcdefghijk": MEDIA_TYPE_YOUTUBE_MUSIC,
            "ytmusic://playlist/PLabcdefgh": MEDIA_TYPE_YOUTUBE_MUSIC,
            "https://www.youtube.com/watch?v=abcdefghijk": MEDIA_TYPE_YOUTUBE_VIDEO,
            "https://youtu.be/abcdefghijk": MEDIA_TYPE_YOUTUBE_VIDEO,
            "https://m.youtube.com/watch?v=abcdefghijk": MEDIA_TYPE_YOUTUBE_VIDEO,
            "https://cdn.exemplo.com/ep1.mp3#keytune-podcast=abc123": MEDIA_TYPE_PODCAST,
            "http://stream.exemplo.com:8000/live#keytune-radio=uuid-1": MEDIA_TYPE_RADIO,
            "https://exemplo.com/video.mp4": MEDIA_TYPE_LINK,
            "rtsp://camera.local/stream": MEDIA_TYPE_LINK,
        }
        for media_path, expected in cases.items():
            with self.subTest(media_path=media_path):
                self.assertEqual(classify_media_type(media_path), expected)

    def test_an_old_entry_recorded_as_youtube_music_shows_its_real_type(self):
        # Antes, todo endereço com "youtube" era gravado com a origem
        # "youtube_music"; o tipo vem do endereço, então o vídeo comum aparece certo.
        self.assertEqual(format_media_type("https://www.youtube.com/watch?v=abcdefghijk"), "vídeo do YouTube")
        self.assertEqual(format_media_type("https://music.youtube.com/watch?v=abcdefghijk"), "YouTube Music")

    def test_a_podcast_hosted_on_a_youtube_like_address_is_still_a_podcast(self):
        self.assertEqual(
            classify_media_type("https://www.youtube.com/audio.mp3#keytune-podcast=feed"),
            MEDIA_TYPE_PODCAST,
        )

    def test_labels(self):
        self.assertEqual(format_media_type("C:\\Musica\\faixa.mp3"), "arquivo local")
        self.assertEqual(format_media_type("https://exemplo.com/ep.mp3#keytune-podcast=x"), "podcast")
        self.assertEqual(format_media_type("https://exemplo.com/live#keytune-radio=x"), "rádio")
        self.assertEqual(format_media_type("https://exemplo.com/arquivo.mp3"), "link")

    def test_an_empty_path_counts_as_local(self):
        self.assertEqual(classify_media_type(""), MEDIA_TYPE_LOCAL)
        self.assertEqual(classify_media_type(None), MEDIA_TYPE_LOCAL)


if __name__ == "__main__":
    unittest.main()
