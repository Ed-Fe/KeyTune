"""Capítulos e marcadores no frame: anúncio da troca, saltos e a busca do YouTube."""

from __future__ import annotations

import os
import pathlib
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

try:
    from player.frames.playback import bookmarks as bookmarks_module
    from player.frames.playback import chapters as chapters_module
except ImportError as exc:  # pragma: no cover - wx ausente
    raise unittest.SkipTest(f"wx indisponível: {exc}")

from player.announcements import (
    ANNOUNCE_CHAPTERS,
    ANNOUNCE_CONFIRMATIONS,
    ANNOUNCE_ERRORS,
    ANNOUNCE_NAVIGATION,
    ANNOUNCE_PLAYBACK,
    ANNOUNCE_PROGRESS,
)
from player.bookmarks.store import BookmarkStore
from player.chapters.models import Chapter


class _Media:
    def __init__(self, is_live=False):
        self.is_live = is_live


class _Player:
    def __init__(self, chapters=(), length=600_000, live=False):
        self.media = _Media(live)
        self.length = length
        self.time = 0
        self.chapters = list(chapters)
        self.seeks = []

    def get_media(self):
        return self.media

    def get_length(self):
        return self.length

    def get_time(self):
        return self.time

    def set_time(self, value):
        self.time = value
        self.seeks.append(value)

    def get_chapter_list(self):
        return self.chapters


class _Frame(chapters_module.ChaptersMixin, bookmarks_module.BookmarksMixin):
    def __init__(self, player, media_path="/livros/um.m4b"):
        self.player = player
        self.media_path = media_path
        self.announced = []
        self._crossfade_state = None

    def _player_loaded_media_path(self, player_key=None):
        return self.media_path

    def _announce(self, message, category=None):
        self.announced.append((message, category))

    def _update_time_bar(self):
        pass

    def _media_label(self, media_path):
        return "Livro"


MPV_CHAPTERS = [
    {"time": 0.0, "title": "Abertura"},
    {"time": 60.0, "title": "Parte um"},
    {"time": 120.0, "title": "Parte dois"},
]


class _ImmediateThread:
    def __init__(self, target=None, **_kwargs):
        self._target = target

    def start(self):
        self._target()


class ChapterTimerTests(unittest.TestCase):
    def test_first_reading_is_silent_and_a_change_is_announced(self):
        frame = _Frame(_Player(MPV_CHAPTERS))
        self.assertFalse(frame._maybe_announce_chapter_change())
        self.assertEqual(frame.announced, [])

        frame.player.time = 65_000
        self.assertTrue(frame._maybe_announce_chapter_change())
        self.assertEqual(frame.announced, [("Parte um, capítulo 2 de 3.", ANNOUNCE_CHAPTERS)])

        # Parado no mesmo capítulo, não repete.
        frame.player.time = 70_000
        self.assertFalse(frame._maybe_announce_chapter_change())
        self.assertEqual(len(frame.announced), 1)

    def test_new_media_starts_over(self):
        frame = _Frame(_Player(MPV_CHAPTERS))
        frame.player.time = 65_000
        frame._maybe_announce_chapter_change()
        frame.media_path = "/livros/dois.m4b"
        frame.player.time = 125_000
        self.assertFalse(frame._maybe_announce_chapter_change())
        self.assertEqual(frame.announced, [])

    def test_live_media_is_ignored(self):
        frame = _Frame(_Player(MPV_CHAPTERS, live=True))
        self.assertFalse(frame._maybe_announce_chapter_change())
        self.assertIsNone(getattr(frame, "_chapter_state", None))


class ChapterCommandTests(unittest.TestCase):
    def test_next_and_previous_seek_and_announce(self):
        frame = _Frame(_Player(MPV_CHAPTERS))
        frame.player.time = 10_000
        self.assertTrue(frame.go_to_next_chapter())
        self.assertEqual(frame.player.seeks, [60_000])
        self.assertEqual(frame.announced[-1], ("Parte um, capítulo 2 de 3.", ANNOUNCE_PLAYBACK))
        # O timer não repete o que o salto já anunciou.
        self.assertFalse(frame._maybe_announce_chapter_change())

        frame.player.time = 61_000
        self.assertTrue(frame.go_to_previous_chapter())
        self.assertEqual(frame.player.seeks[-1], 0)

    def test_boundaries(self):
        frame = _Frame(_Player(MPV_CHAPTERS))
        frame.player.time = 130_000
        self.assertFalse(frame.go_to_next_chapter())
        self.assertEqual(frame.announced[-1], ("Este é o último capítulo.", ANNOUNCE_NAVIGATION))
        frame.player.time = 1_000
        self.assertFalse(frame.go_to_previous_chapter())
        self.assertEqual(frame.announced[-1], ("Este é o primeiro capítulo.", ANNOUNCE_NAVIGATION))

    def test_media_without_chapters(self):
        frame = _Frame(_Player([]))
        self.assertFalse(frame.go_to_next_chapter())
        self.assertEqual(frame.announced, [("Esta mídia não tem capítulos.", ANNOUNCE_ERRORS)])

    def test_live_and_no_media(self):
        frame = _Frame(_Player(MPV_CHAPTERS, live=True))
        frame.go_to_next_chapter()
        self.assertEqual(frame.announced[-1][1], ANNOUNCE_ERRORS)
        frame.player.media = None
        frame.go_to_next_chapter()
        self.assertEqual(frame.announced[-1], ("Nenhuma mídia carregada.", ANNOUNCE_ERRORS))

    def test_request_before_the_file_opens_runs_when_it_does(self):
        frame = _Frame(_Player(MPV_CHAPTERS, length=0))
        self.assertTrue(frame.go_to_next_chapter())
        self.assertEqual(frame.announced, [("Carregando os capítulos.", ANNOUNCE_PROGRESS)])
        frame.player.length = 600_000
        frame._maybe_announce_chapter_change()
        self.assertEqual(frame.player.seeks, [60_000])

    def test_list_requested_before_the_file_opens_waits_for_the_event_loop(self):
        frame = _Frame(_Player(MPV_CHAPTERS, length=0))
        frame._open_chapter_list = Mock(return_value=True)
        queued = []
        with patch.object(chapters_module.wx, "CallAfter", lambda function, *args: queued.append((function, args))):
            self.assertTrue(frame.show_chapter_list())
            frame.player.length = 600_000
            frame._maybe_announce_chapter_change()
            frame._maybe_announce_chapter_change()
        # Nada abre dentro do timer, e o pedido é entregue uma vez só.
        frame._open_chapter_list.assert_not_called()
        self.assertEqual(len(queued), 1)
        function, args = queued[0]
        function(*args)
        frame._open_chapter_list.assert_called_once()

    def test_list_that_arrives_too_late_does_not_open_by_itself(self):
        frame = _Frame(_Player(MPV_CHAPTERS, length=0))
        frame._open_chapter_list = Mock(return_value=True)
        frame.show_chapter_list()
        frame.player.length = 600_000
        with (
            patch.object(chapters_module.wx, "CallAfter", lambda function, *args: function(*args)),
            patch.object(chapters_module.time, "monotonic", return_value=10**9),
        ):
            frame._maybe_announce_chapter_change()
        frame._open_chapter_list.assert_not_called()
        self.assertEqual(frame.announced[-1], ("Capítulos carregados. Ctrl+Alt+P abre a lista.", ANNOUNCE_PROGRESS))

    def test_youtube_chapters_are_fetched_on_request(self):
        url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        frame = _Frame(_Player([]), media_path=url)
        fetched = (Chapter("Intro", 0), Chapter("Refrão", 45_000))
        with (
            patch.object(chapters_module, "_youtube_chapters_url", return_value=url),
            patch.object(chapters_module, "_youtube_automatic_fetch_allowed", return_value=False),
            patch.object(chapters_module, "_fetch_youtube_chapters", return_value=fetched) as fetch,
            patch.object(chapters_module.threading, "Thread", _ImmediateThread),
            patch.object(chapters_module.wx, "CallAfter", lambda function, *args: function(*args)),
        ):
            frame._maybe_announce_chapter_change()
            fetch.assert_not_called()  # sem o YouTube.js, só quando pedem
            self.assertTrue(frame.go_to_next_chapter())
        fetch.assert_called_once_with(url)
        self.assertEqual(frame.player.seeks, [45_000])
        self.assertEqual(frame.announced[-1], ("Refrão, capítulo 2 de 2.", ANNOUNCE_PLAYBACK))

    def test_failed_youtube_fetch_is_reported_and_can_be_retried(self):
        url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        frame = _Frame(_Player([]), media_path=url)
        with (
            patch.object(chapters_module, "_youtube_chapters_url", return_value=url),
            patch.object(chapters_module, "_fetch_youtube_chapters", side_effect=OSError("offline")) as fetch,
            patch.object(chapters_module.threading, "Thread", _ImmediateThread),
            patch.object(chapters_module.wx, "CallAfter", lambda function, *args: function(*args)),
        ):
            frame.go_to_next_chapter()
            self.assertEqual(frame.announced[-1], ("Não foi possível carregar os capítulos agora.", ANNOUNCE_ERRORS))
            frame.go_to_next_chapter()
        self.assertEqual(fetch.call_count, 2)


class BookmarkCommandTests(unittest.TestCase):
    def setUp(self):
        self._directory = tempfile.TemporaryDirectory()
        self.frame = _Frame(_Player())
        self.frame._bookmark_store = BookmarkStore(os.path.join(self._directory.name, "bookmarks.json"))

    def tearDown(self):
        self._directory.cleanup()

    def test_add_refuses_a_near_duplicate(self):
        self.frame.player.time = 65_000
        first = self.frame.add_bookmark_here()
        self.assertEqual(self.frame.announced[-1], ("Marcador criado em 1:05.", ANNOUNCE_CONFIRMATIONS))
        self.frame.player.time = 65_400
        self.assertEqual(self.frame.add_bookmark_here(), first)
        self.assertEqual(self.frame.announced[-1], ("Já existe um marcador aqui: Marcador 1, 1:05.", ANNOUNCE_ERRORS))

    def test_next_and_previous_bookmark(self):
        for position in (30_000, 90_000):
            self.frame.player.time = position
            self.frame.add_bookmark_here()
        self.frame.player.time = 0
        self.assertTrue(self.frame.go_to_next_bookmark())
        self.assertEqual(self.frame.player.seeks, [30_000])
        self.assertEqual(self.frame.announced[-1], ("Marcador 1, 0:30.", ANNOUNCE_PLAYBACK))
        self.assertTrue(self.frame.go_to_next_bookmark())
        self.assertFalse(self.frame.go_to_next_bookmark())
        self.assertEqual(self.frame.announced[-1], ("Não há marcador depois deste ponto.", ANNOUNCE_NAVIGATION))
        self.assertTrue(self.frame.go_to_previous_bookmark())
        self.assertEqual(self.frame.player.seeks[-1], 30_000)

    def test_jumping_to_a_bookmark_does_not_announce_the_chapter_again(self):
        frame = _Frame(_Player(MPV_CHAPTERS))
        frame._bookmark_store = self.frame._bookmark_store
        frame.player.time = 90_000
        frame.add_bookmark_here()
        frame.player.time = 0
        frame._maybe_announce_chapter_change()  # primeira leitura, silenciosa
        frame.go_to_next_bookmark()
        frame.player.time = 90_000
        announced = len(frame.announced)
        self.assertFalse(frame._maybe_announce_chapter_change())
        self.assertEqual(len(frame.announced), announced)

    def test_media_without_bookmarks_and_live_media(self):
        self.assertFalse(self.frame.go_to_next_bookmark())
        self.assertEqual(self.frame.announced[-1], ("Esta mídia não tem marcadores.", ANNOUNCE_ERRORS))
        self.frame.player.media.is_live = True
        self.assertIsNone(self.frame.add_bookmark_here())
        self.assertEqual(
            self.frame.announced[-1], ("Transmissões ao vivo não aceitam marcadores.", ANNOUNCE_ERRORS)
        )


if __name__ == "__main__":
    unittest.main()
