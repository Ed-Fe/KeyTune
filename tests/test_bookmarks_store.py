from __future__ import annotations

import json
import os
import pathlib
import sys
import tempfile
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.bookmarks.store import (
    Bookmark,
    BookmarkStore,
    bookmark_display_name,
    bookmark_list_label,
    bookmark_media_key,
    bookmark_near,
    clean_bookmark_name,
    next_bookmark,
    previous_bookmark,
)


class MediaKeyTests(unittest.TestCase):
    def test_the_same_youtube_video_gives_the_same_key(self):
        links = (
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://m.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
        )
        self.assertEqual({bookmark_media_key(link) for link in links}, {"youtube:dQw4w9WgXcQ"})

    def test_other_links_stay_as_they_are(self):
        self.assertEqual(bookmark_media_key("https://example.com/ep1.mp3"), "https://example.com/ep1.mp3")
        self.assertEqual(
            bookmark_media_key("https://www.youtube.com/watch?v=curto"), "https://www.youtube.com/watch?v=curto"
        )

    def test_local_paths_are_normalized(self):
        base = tempfile.gettempdir()
        self.assertEqual(
            bookmark_media_key(os.path.join(base, "pasta", "..", "livro.m4b")),
            os.path.normcase(os.path.abspath(os.path.join(base, "livro.m4b"))),
        )

    def test_no_media_has_no_key(self):
        self.assertEqual(bookmark_media_key(""), "")
        self.assertEqual(bookmark_media_key(None), "")


BOOKMARKS = [
    Bookmark("c", 300_000, "", 3),
    Bookmark("a", 10_000, "Começo da entrevista", 1),
    Bookmark("b", 120_000, "", 2),
]


class BookmarkHelpersTests(unittest.TestCase):
    def test_names_fall_back_to_their_order_in_the_track(self):
        self.assertEqual(bookmark_display_name(BOOKMARKS, BOOKMARKS[0]), "Marcador 3")
        self.assertEqual(bookmark_display_name(BOOKMARKS, BOOKMARKS[1]), "Começo da entrevista")
        self.assertEqual(bookmark_list_label(BOOKMARKS, BOOKMARKS[2]), "Marcador 2, 2:00")

    def test_names_are_cleaned_and_capped(self):
        self.assertEqual(clean_bookmark_name("  um\n nome   "), "um nome")
        self.assertEqual(len(clean_bookmark_name("x" * 500)), 200)
        self.assertEqual(clean_bookmark_name(None), "")

    def test_near_duplicate(self):
        self.assertEqual(bookmark_near(BOOKMARKS, 10_600).bookmark_id, "a")
        self.assertIsNone(bookmark_near(BOOKMARKS, 11_500))

    def test_next_and_previous(self):
        self.assertEqual(next_bookmark(BOOKMARKS, 0).bookmark_id, "a")
        # Parado em cima de um marcador, "próximo" vai ao seguinte.
        self.assertEqual(next_bookmark(BOOKMARKS, 10_000).bookmark_id, "b")
        self.assertIsNone(next_bookmark(BOOKMARKS, 300_000))
        self.assertEqual(previous_bookmark(BOOKMARKS, 400_000).bookmark_id, "c")
        # Logo depois de chegar a um marcador, "anterior" vai ao de trás.
        self.assertEqual(previous_bookmark(BOOKMARKS, 120_800).bookmark_id, "a")
        self.assertIsNone(previous_bookmark(BOOKMARKS, 10_500))
        self.assertIsNone(next_bookmark([], 0))
        self.assertIsNone(previous_bookmark([], 0))


class BookmarkStoreTests(unittest.TestCase):
    def setUp(self):
        self._directory = tempfile.TemporaryDirectory()
        self.path = os.path.join(self._directory.name, "dados", "bookmarks.json")

    def tearDown(self):
        self._directory.cleanup()

    def test_add_persists_and_reloads_in_order(self):
        store = BookmarkStore(self.path)
        later, saved = store.add("https://youtu.be/dQw4w9WgXcQ", 90_000, label="Vídeo")
        self.assertTrue(saved)
        earlier, _saved = store.add("https://www.youtube.com/watch?v=dQw4w9WgXcQ", 30_000, name="  Refrão ")
        self.assertEqual(earlier.name, "Refrão")

        reloaded = BookmarkStore(self.path).bookmarks_for("https://music.youtube.com/watch?v=dQw4w9WgXcQ")
        self.assertEqual([bookmark.bookmark_id for bookmark in reloaded], [earlier.bookmark_id, later.bookmark_id])
        with open(self.path, encoding="utf-8") as handle:
            payload = json.load(handle)
        self.assertEqual(payload["version"], 1)
        self.assertEqual(payload["media"]["youtube:dQw4w9WgXcQ"]["label"], "Vídeo")

    def test_media_are_kept_apart(self):
        store = BookmarkStore(self.path)
        store.add("/livros/um.m4b", 1_000)
        self.assertEqual(store.bookmarks_for("/livros/dois.m4b"), [])
        self.assertEqual(len(store.bookmarks_for("/livros/um.m4b")), 1)

    def test_rename_and_remove(self):
        store = BookmarkStore(self.path)
        bookmark, _saved = store.add("/livros/um.m4b", 5_000)
        renamed = store.rename("/livros/um.m4b", bookmark.bookmark_id, "Capítulo bom")
        self.assertEqual(renamed.name, "Capítulo bom")
        self.assertEqual(BookmarkStore(self.path).bookmarks_for("/livros/um.m4b")[0].name, "Capítulo bom")
        self.assertEqual(store.rename("/livros/um.m4b", bookmark.bookmark_id, "").name, "")
        self.assertIsNone(store.rename("/livros/um.m4b", "nenhum", "x"))
        self.assertIsNone(store.rename("/livros/outro.m4b", bookmark.bookmark_id, "x"))

        self.assertFalse(store.remove("/livros/um.m4b", "nenhum"))
        self.assertTrue(store.remove("/livros/um.m4b", bookmark.bookmark_id))
        self.assertEqual(BookmarkStore(self.path).bookmarks_for("/livros/um.m4b"), [])
        with open(self.path, encoding="utf-8") as handle:
            self.assertEqual(json.load(handle)["media"], {})

    def test_missing_or_damaged_file_starts_empty(self):
        self.assertEqual(BookmarkStore(self.path).bookmarks_for("/a.mp3"), [])
        os.makedirs(os.path.dirname(self.path))
        with open(self.path, "w", encoding="utf-8") as handle:
            handle.write("{ isto não é json")
        store = BookmarkStore(self.path)
        self.assertEqual(store.bookmarks_for("/a.mp3"), [])
        _bookmark, saved = store.add("/a.mp3", 2_000)
        self.assertTrue(saved)
        self.assertEqual(len(BookmarkStore(self.path).bookmarks_for("/a.mp3")), 1)
        # O arquivo estragado fica guardado ao lado, para não se perder.
        damaged = os.path.join(os.path.dirname(self.path), "bookmarks.damaged.json")
        with open(damaged, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "{ isto não é json")

    def test_unreadable_file_is_never_overwritten(self):
        os.makedirs(self.path)  # um diretório no lugar do arquivo: existe, mas não lê
        store = BookmarkStore(self.path)
        bookmark, saved = store.add("/a.mp3", 2_000)
        self.assertFalse(saved)
        self.assertEqual(store.bookmarks_for("/a.mp3"), [bookmark])
        self.assertTrue(os.path.isdir(self.path))

    def test_invalid_entries_are_skipped(self):
        os.makedirs(os.path.dirname(self.path))
        key = bookmark_media_key("/a.mp3")
        payload = {
            "version": 1,
            "media": {
                key: {
                    "path": "/a.mp3",
                    "bookmarks": [
                        {"id": "ok", "position_ms": 1000, "name": "bom"},
                        {"id": "", "position_ms": 2000},
                        {"id": "sem-posicao"},
                        "texto",
                    ],
                },
                "vazio": {"bookmarks": []},
                "ruim": "texto",
            },
        }
        with open(self.path, "w", encoding="utf-8") as handle:
            json.dump(payload, handle)
        bookmarks = BookmarkStore(self.path).bookmarks_for("/a.mp3")
        self.assertEqual([(bookmark.bookmark_id, bookmark.name) for bookmark in bookmarks], [("ok", "bom")])

    def test_unwritable_location_reports_failure_but_keeps_the_bookmark(self):
        blocker = os.path.join(self._directory.name, "arquivo")
        with open(blocker, "w", encoding="utf-8") as handle:
            handle.write("x")
        store = BookmarkStore(os.path.join(blocker, "bookmarks.json"))
        bookmark, saved = store.add("/a.mp3", 1_000)
        self.assertFalse(saved)
        self.assertEqual(store.bookmarks_for("/a.mp3"), [bookmark])

    def test_no_media_creates_nothing(self):
        store = BookmarkStore(self.path)
        self.assertEqual(store.add("", 1_000), (None, False))
        self.assertFalse(os.path.exists(self.path))


if __name__ == "__main__":
    unittest.main()
