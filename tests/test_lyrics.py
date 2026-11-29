import io
import json
import sys
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO_ROOT / "src"))

from player.lyrics import lrclib, service  # noqa: E402
from player.lyrics.lrc import LyricLine, line_index_at, parse_lrc, plain_text_from_lines  # noqa: E402
from player.lyrics.lrclib import (  # noqa: E402
    LrclibLyrics,
    LyricsNetworkError,
    choose_best_record,
    clean_title,
    fetch_lrclib_lyrics,
)


class ParseLrcTests(unittest.TestCase):
    def test_parses_and_sorts_timed_lines(self):
        lines = parse_lrc("[00:12.50]Segunda\n[00:01.00]Primeira\n")
        self.assertEqual(lines, [LyricLine(1.0, "Primeira"), LyricLine(12.5, "Segunda")])

    def test_fraction_precision_and_missing_fraction(self):
        lines = parse_lrc("[01:02]a\n[01:02.5]b\n[01:02.123]c\n[01:02:25]d")
        self.assertEqual([line.time for line in lines], [62.0, 62.123, 62.25, 62.5])

    def test_repeated_chorus_with_several_timestamps(self):
        lines = parse_lrc("[00:10.00][00:30.00]Refrão\n[00:20.00]Verso")
        self.assertEqual([(line.time, line.text) for line in lines], [(10.0, "Refrão"), (20.0, "Verso"), (30.0, "Refrão")])

    def test_metadata_tags_and_untimed_lines_are_skipped(self):
        lines = parse_lrc("[ar:Artista]\n[ti:Música]\nsem tempo\n\n[00:05.00]Letra")
        self.assertEqual(lines, [LyricLine(5.0, "Letra")])

    def test_empty_timed_line_is_kept_as_a_break(self):
        lines = parse_lrc("[00:05.00]Canta\n[00:09.00]\n[00:15.00]Volta")
        self.assertEqual([line.text for line in lines], ["Canta", "", "Volta"])

    def test_offset_shifts_lines_earlier(self):
        lines = parse_lrc("[offset:+500]\n[00:10.00]a\n[00:00.20]b")
        self.assertEqual([line.time for line in lines], [0.0, 9.5])

    def test_word_timestamps_are_removed(self):
        lines = parse_lrc("[00:01.00]<00:01.00>Olá <00:01.50>mundo")
        self.assertEqual(lines[0].text, "Olá mundo")

    def test_windows_line_endings_and_empty_input(self):
        self.assertEqual(len(parse_lrc("[00:01.00]a\r\n[00:02.00]b\r\n")), 2)
        self.assertEqual(parse_lrc(""), [])
        self.assertEqual(parse_lrc(None), [])

    def test_plain_text_from_lines(self):
        self.assertEqual(plain_text_from_lines(parse_lrc("[00:01.00]a\n[00:02.00]\n[00:03.00]b")), "a\n\nb")


class LineIndexTests(unittest.TestCase):
    def setUp(self):
        self.lines = parse_lrc("[00:05.00]a\n[00:10.00]b\n[00:20.00]c")

    def test_before_the_first_line(self):
        self.assertEqual(line_index_at(self.lines, 0.0), -1)
        self.assertEqual(line_index_at(self.lines, 4.99), -1)

    def test_exact_timestamp_and_between_lines(self):
        self.assertEqual(line_index_at(self.lines, 5.0), 0)
        self.assertEqual(line_index_at(self.lines, 9.9), 0)
        self.assertEqual(line_index_at(self.lines, 10.0), 1)
        self.assertEqual(line_index_at(self.lines, 999), 2)

    def test_no_lines_or_no_position(self):
        self.assertEqual(line_index_at([], 3), -1)
        self.assertEqual(line_index_at(self.lines, None), -1)


def _record(**overrides):
    values = {"track_name": "Música", "artist_name": "Artista", "duration": 200.0}
    values.update(overrides)
    return LrclibLyrics(**values)


class ChooseBestRecordTests(unittest.TestCase):
    def test_prefers_matching_duration_then_synced(self):
        plain_far = _record(plain_lyrics="a", duration=100.0)
        synced_far = _record(synced_lyrics="[00:01.00]a", duration=120.0)
        plain_near = _record(plain_lyrics="a", duration=201.5)
        self.assertIs(choose_best_record([plain_far, synced_far, plain_near], 200), plain_near)
        self.assertIs(choose_best_record([plain_far, synced_far], 200), synced_far)

    def test_keeps_lrclib_order_when_equal(self):
        first = _record(plain_lyrics="1")
        second = _record(plain_lyrics="2")
        self.assertIs(choose_best_record([first, second]), first)

    def test_skips_instrumental_and_empty_records(self):
        self.assertIsNone(choose_best_record([_record(instrumental=True), _record(), None]))


class CleanTitleTests(unittest.TestCase):
    def test_drops_video_decorations(self):
        self.assertEqual(clean_title("Yellow (Official Video)"), "Yellow")
        self.assertEqual(clean_title("Evidências [Áudio Oficial]"), "Evidências")
        self.assertEqual(clean_title("Song (Lyrics) [4K]"), "Song")

    def test_keeps_meaningful_parentheses(self):
        self.assertEqual(clean_title("Song (feat. Someone)"), "Song (feat. Someone)")


class _FakeResponse(io.BytesIO):
    def __init__(self, payload, status=200):
        super().__init__(json.dumps(payload).encode("utf-8"))
        self._status = status

    def getcode(self):
        return self._status

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


def _http_error(code):
    return urllib.error.HTTPError("https://lrclib.net", code, "error", {}, None)


class FetchLrclibLyricsTests(unittest.TestCase):
    def _run(self, responses):
        calls = []

        def fake_urlopen(request, timeout=None):
            calls.append(request)
            answer = responses.pop(0)
            if isinstance(answer, Exception):
                raise answer
            return answer

        with mock.patch.object(lrclib.urllib.request, "urlopen", side_effect=fake_urlopen):
            return calls

    def test_exact_match_with_duration_uses_get(self):
        payload = {"trackName": "Yellow", "artistName": "Coldplay", "duration": 267, "syncedLyrics": "[00:01.00]Look"}
        calls = []

        def fake_urlopen(request, timeout=None):
            calls.append(request)
            return _FakeResponse(payload)

        with mock.patch.object(lrclib.urllib.request, "urlopen", side_effect=fake_urlopen):
            record = fetch_lrclib_lyrics("Coldplay", "Yellow", 267.4)
        self.assertEqual(record.synced_lyrics, "[00:01.00]Look")
        self.assertEqual(len(calls), 1)
        self.assertIn("/api/get?", calls[0].full_url)
        self.assertIn("duration=267", calls[0].full_url)
        self.assertIn("KeyTune", calls[0].get_header("User-agent"))

    def test_not_found_on_get_falls_back_to_search(self):
        search = [{"trackName": "Yellow", "artistName": "Coldplay", "duration": 267, "plainLyrics": "Look"}]
        answers = [_http_error(404), _FakeResponse(search)]
        calls = []

        def fake_urlopen(request, timeout=None):
            calls.append(request)
            answer = answers.pop(0)
            if isinstance(answer, Exception):
                raise answer
            return answer

        with mock.patch.object(lrclib.urllib.request, "urlopen", side_effect=fake_urlopen):
            record = fetch_lrclib_lyrics("Coldplay", "Yellow", 267)
        self.assertEqual(record.plain_lyrics, "Look")
        self.assertIn("/api/search?", calls[1].full_url)
        self.assertIn("track_name=Yellow", calls[1].full_url)

    def test_without_duration_the_free_query_uses_the_cleaned_title(self):
        answers = [_FakeResponse([]), _FakeResponse([{"trackName": "Yellow", "plainLyrics": "Look"}])]
        calls = []

        def fake_urlopen(request, timeout=None):
            calls.append(request)
            return answers.pop(0)

        with mock.patch.object(lrclib.urllib.request, "urlopen", side_effect=fake_urlopen):
            record = fetch_lrclib_lyrics("Coldplay", "Yellow (Official Video)")
        self.assertEqual(record.plain_lyrics, "Look")
        self.assertEqual(len(calls), 2)
        self.assertIn("q=Coldplay+Yellow", calls[1].full_url)
        self.assertNotIn("Official", calls[1].full_url)

    def test_no_connection_raises_network_error(self):
        with mock.patch.object(
            lrclib.urllib.request, "urlopen", side_effect=urllib.error.URLError("offline")
        ):
            with self.assertRaises(LyricsNetworkError):
                fetch_lrclib_lyrics("Coldplay", "Yellow")

    def test_busy_server_counts_as_network_error(self):
        with mock.patch.object(lrclib.urllib.request, "urlopen", side_effect=_http_error(429)):
            with self.assertRaises(LyricsNetworkError):
                fetch_lrclib_lyrics("Coldplay", "Yellow")

    def test_nothing_to_search(self):
        with mock.patch.object(lrclib.urllib.request, "urlopen") as urlopen:
            self.assertIsNone(fetch_lrclib_lyrics("", ""))
        urlopen.assert_not_called()


class FetchLyricsServiceTests(unittest.TestCase):
    def test_synced_lyrics_keep_lines_aligned_with_the_text(self):
        record = _record(synced_lyrics="[00:01.00]Um\n[00:02.00]\n[00:03.00]Três", plain_lyrics="Um\n\nTrês")
        with mock.patch.object(service, "fetch_lrclib_lyrics", return_value=record):
            result = service.fetch_lyrics("Artista", "Música", duration_seconds=200)
        self.assertEqual(result.status, service.STATUS_FOUND)
        self.assertTrue(result.is_synced)
        text_lines = result.text.split("\r\n")
        for index, line in enumerate(result.synced_lines):
            self.assertEqual(text_lines[service.HEADER_LINE_COUNT + index], line.text)

    def test_plain_lyrics_when_there_is_no_sync(self):
        with mock.patch.object(service, "fetch_lrclib_lyrics", return_value=_record(plain_lyrics="Só texto")):
            result = service.fetch_lyrics("Artista", "Música")
        self.assertEqual(result.status, service.STATUS_FOUND)
        self.assertFalse(result.is_synced)
        self.assertTrue(result.text.endswith("Só texto"))

    def test_instrumental(self):
        with mock.patch.object(service, "fetch_lrclib_lyrics", return_value=_record(instrumental=True)):
            result = service.fetch_lyrics("Artista", "Música")
        self.assertEqual(result.status, service.STATUS_INSTRUMENTAL)

    def test_youtube_music_fallback(self):
        with mock.patch.object(service, "fetch_lrclib_lyrics", return_value=None), mock.patch.object(
            service, "fetch_ytmusic_lyrics", return_value=("Letra", "Música", "Artista")
        ):
            progress = []
            result = service.fetch_lyrics("Artista", "Música", on_progress=progress.append)
        self.assertEqual(result.status, service.STATUS_FOUND)
        self.assertFalse(result.is_synced)
        self.assertEqual(len(progress), 1)

    def test_offline_is_reported_apart_from_not_found(self):
        with mock.patch.object(service, "fetch_lrclib_lyrics", side_effect=LyricsNetworkError("x")), mock.patch.object(
            service, "fetch_ytmusic_lyrics", return_value=None
        ):
            self.assertEqual(service.fetch_lyrics("A", "B").status, service.STATUS_NETWORK_ERROR)
        with mock.patch.object(service, "fetch_lrclib_lyrics", return_value=None), mock.patch.object(
            service, "fetch_ytmusic_lyrics", return_value=None
        ):
            self.assertEqual(service.fetch_lyrics("A", "B").status, service.STATUS_NOT_FOUND)

    def test_empty_track_is_not_looked_up(self):
        with mock.patch.object(service, "fetch_lrclib_lyrics") as lookup:
            self.assertEqual(service.fetch_lyrics("", " ").status, service.STATUS_NOT_FOUND)
        lookup.assert_not_called()


if __name__ == "__main__":
    unittest.main()
