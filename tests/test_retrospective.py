import unittest
from datetime import datetime
from unittest.mock import patch

from player import i18n
from player.smart_library.models import HistoryEntry
from player.smart_library.retrospective import (
    build_retrospective,
    format_retrospective,
    history_years,
)


def play(entry_id, day, title, *, path=None, duration=0):
    return HistoryEntry(
        entry_id=entry_id,
        media_path=path or title,
        label=title,
        played_epoch=int(datetime.fromisoformat(day).timestamp()),
        position_ms=5000,
        duration_ms=duration,
    )


class RetrospectiveTests(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.object(i18n, "_active_translation", i18n._gettext.NullTranslations()))

    def test_empty_year_has_friendly_text(self):
        entries = [play(1, "2024-12-31T23:59:59", "Última faixa")]
        report = build_retrospective(entries, 2025)

        self.assertEqual(report.total_plays, 0)
        self.assertIsNone(report.duration_ms)
        self.assertIsNone(report.first_track)
        self.assertIn("2025 ainda está em silêncio", format_retrospective(report))
        self.assertEqual(history_years(entries), [2024])

    def test_ties_use_alphabetical_and_calendar_order(self):
        entries = [
            play(4, "2025-02-04", "Zeca - Sul"),
            play(3, "2025-02-04", "Ana - Norte"),
            play(2, "2025-01-06", "ana - Leste"),
            play(1, "2025-01-06", "Zeca - Oeste"),
        ]
        report = build_retrospective(entries, 2025)
        self.assertEqual(report.first_track, "Zeca - Oeste")
        self.assertEqual(report.favorite_month, 1)
        self.assertEqual(report.favorite_weekday, 0)
        self.assertEqual(report.top_artists, (("ana", 2), ("Zeca", 2)))
        self.assertEqual(
            report.top_tracks,
            (("ana - Leste", 1), ("Ana - Norte", 1), ("Zeca - Oeste", 1), ("Zeca - Sul", 1)),
        )
        self.assertEqual(build_retrospective(reversed(entries), 2025), report)

    def test_rankings_are_limited_and_only_count_the_selected_year(self):
        entries = [
            play(i, "2025-01-01", f"Artista {i:02} - Faixa")
            for i in range(1, 12)
        ]
        entries.extend([
            play(12, "2025-12-31T23:59:59", "Artista 11 - Faixa", duration=62000),
            play(13, "2025-12-31", "Artista 11 - Faixa", duration=62000),
            play(14, "2026-01-01", "Outra faixa", duration=120000),
        ])
        report = build_retrospective(entries, 2025)

        self.assertEqual(history_years(entries), [2026, 2025])
        self.assertEqual(report.total_plays, 13)
        self.assertEqual(report.duration_ms, 124000)
        self.assertEqual(len(report.top_tracks), 10)
        self.assertEqual(len(report.top_artists), 5)
        self.assertEqual(report.top_tracks[0], ("Artista 11 - Faixa", 3))
        self.assertEqual(report.top_artists[0], ("Artista 11", 3))

        sections = format_retrospective(report).split("\n\n")
        self.assertEqual(sections[0], "Sua trilha sonora de 2025")
        self.assertIn("13 reproduções", sections[1])
        self.assertIn("2 minutos", sections[2])
        self.assertIn("1. Artista 11 - Faixa — 3 reproduções", sections[3])
        self.assertIn("10. Artista 09 - Faixa — 1 reprodução", sections[3])
        self.assertIn("1. Artista 11 — 3 reproduções", sections[4])
        self.assertIn("Mês com mais reproduções: Janeiro.", sections[5])
        self.assertIn("Dia da semana favorito: Quarta-feira.", sections[5])
        self.assertEqual(sections[6], "A faixa de abertura\nArtista 01 - Faixa")

    def test_missing_artist_and_duration_are_omitted(self):
        report = build_retrospective([play(1, "2025-03-01", "Faixa avulsa")], 2025)
        self.assertEqual(report.top_artists, ())
        self.assertIsNone(report.duration_ms)
        text = format_retrospective(report)
        self.assertIn("registrou 1 reprodução.", text)
        self.assertNotIn("Tempo estimado", text)
        self.assertNotIn("Artistas mais ouvidos", text)


class ListeningTimeTests(unittest.TestCase):
    def test_hours_and_minutes_are_spelled_out(self):
        from player.smart_library.retrospective import _listening_time

        self.assertEqual(_listening_time(62 * 60000), "1 hora e 2 minutos")
        self.assertEqual(_listening_time(120 * 60000), "2 horas")
        self.assertEqual(_listening_time(1000), "1 minuto")
