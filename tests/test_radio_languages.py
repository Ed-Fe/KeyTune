from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.frames.radio.lifecycle import RadioLifecycleMixin
from player.frames.radio.navigation import RadioNavigationMixin, RadioResultsView
from player.radio.client import RadioBrowserError
from player.radio.folders import FOLDER_LANGUAGE, FOLDER_LANGUAGES, open_radio_folder
from player.radio.languages import (
    describe_station_languages,
    group_radio_languages,
    language_codes_for,
)
from player.radio.merge import MergedStationPager
from player.radio.models import RadioFolderItem, RadioResultPage, RadioStation
from player.radio.service import RadioService


def _station(name, clicks, uuid=None):
    return RadioStation(
        name=name,
        stream_url=f"https://example.com/{name}",
        station_uuid=uuid or name,
        click_count=clicks,
    )


def _source(stations):
    calls = []

    def fetch_page(start, count):
        calls.append((start, count))
        chunk = stations[start:start + count]
        return RadioResultPage(results=chunk, has_more=start + count < len(stations))

    fetch_page.calls = calls
    return fetch_page


class LanguageNormalizationTests(unittest.TestCase):
    def test_spellings_of_portuguese_become_one_language(self):
        for name in (
            "portuguese",
            "brazilian portuguese",
            "Português",
            "portugues",
            "português do brasil",
            "portuguese (brazil)",
            "pt",
            "pt-br",
            "PT_BR",
            "por",
            "brasil",
            "portugese",
        ):
            with self.subTest(name=name):
                self.assertEqual(language_codes_for(name), ("pt",))

    def test_a_spelling_with_two_languages_names_both(self):
        self.assertEqual(language_codes_for("portuguese/english"), ("pt", "en"))

    def test_a_phrase_is_not_read_word_by_word(self):
        self.assertEqual(language_codes_for("swiss german"), ("gsw",))

    def test_latin_american_spanish_is_spanish_not_latin(self):
        self.assertEqual(language_codes_for("latin american spanish"), ("es",))
        # "latin" sozinho é mais gênero musical que idioma; o latim vem escrito por extenso.
        self.assertEqual(language_codes_for("latin"), ())
        self.assertEqual(language_codes_for("latin language"), ("la",))
        self.assertEqual(language_codes_for("latim"), ("la",))

    def test_a_spelling_keeps_its_own_spaces_for_the_search(self):
        groups = group_radio_languages([{"name": " brazilian  portuguese ", "stationcount": 4}])
        self.assertEqual(groups[0].variant_names, ("brazilian  portuguese",))

    def test_short_words_inside_a_name_are_not_taken_as_codes(self):
        self.assertEqual(language_codes_for("musica de radio"), ())

    def test_the_directory_code_is_the_fallback(self):
        self.assertEqual(language_codes_for("lingua nossa", "pt"), ("pt",))
        self.assertEqual(language_codes_for("klingon", "tlh"), ())

    def test_groups_join_variants_and_sum_their_stations(self):
        groups = group_radio_languages(
            [
                {"name": "english", "iso_639": "en", "stationcount": 50},
                {"name": "portuguese", "iso_639": "pt", "stationcount": 30},
                {"name": "brazilian portuguese", "iso_639": None, "stationcount": 25},
                {"name": "português", "stationcount": 3},
                {"name": "klingon", "stationcount": 2},
                {"name": "", "stationcount": 9},
                "lixo",
            ]
        )

        self.assertEqual([group.title for group in groups], ["Português", "Inglês", "Klingon"])
        portuguese = groups[0]
        self.assertEqual(portuguese.station_count, 58)
        self.assertEqual(portuguese.variant_names, ("portuguese", "brazilian portuguese", "português"))

    def test_a_two_language_spelling_goes_to_both_groups(self):
        groups = group_radio_languages(
            [
                {"name": "spanish", "stationcount": 5},
                {"name": "english", "stationcount": 4},
                {"name": "english/spanish", "stationcount": 1},
            ]
        )

        by_title = {group.title: group.variant_names for group in groups}
        self.assertEqual(by_title["Espanhol"], ("spanish", "english/spanish"))
        self.assertEqual(by_title["Inglês"], ("english", "english/spanish"))

    def test_station_language_is_described_with_readable_names(self):
        self.assertEqual(
            describe_station_languages("brazilian portuguese,english,portuguese,klingon"),
            "Português, Inglês, Klingon",
        )
        self.assertEqual(describe_station_languages(""), "")


class MergedStationPagerTests(unittest.TestCase):
    def test_sources_are_interleaved_by_audience_without_repeats(self):
        shared = _station("shared", 70)
        first = _source([_station("a", 100), shared, _station("b", 10)])
        second = _source([_station("c", 90), shared, _station("d", 5)])
        pager = MergedStationPager([first, second], chunk_size=2)

        page = pager.page(0, 3)
        rest = pager.page(3, 3)

        self.assertEqual([station.name for station in page.results], ["a", "c", "shared"])
        self.assertTrue(page.has_more)
        self.assertEqual([station.name for station in rest.results], ["b", "d"])
        self.assertFalse(rest.has_more)

    def test_a_failure_reaches_the_caller_and_the_next_request_retries(self):
        attempts = []
        healthy = _source([_station("b", 3)])

        def flaky(start, count):
            attempts.append(start)
            if len(attempts) == 1:
                raise RadioBrowserError("fora do ar")
            return _source([_station("a", 5)])(start, count)

        pager = MergedStationPager([flaky, healthy])

        with self.assertRaises(RadioBrowserError):
            pager.page(0, 50)
        page = pager.page(0, 50)

        self.assertEqual([station.name for station in page.results], ["a", "b"])
        self.assertEqual(attempts, [0, 0])
        self.assertEqual(healthy.calls, [(0, 50)])

    def test_a_failed_load_more_keeps_the_first_page_and_does_not_end_the_list(self):
        stations = [_station(str(index), 100 - index) for index in range(4)]
        fail = {"now": False}

        def source(start, count):
            if fail["now"]:
                raise RadioBrowserError("fora do ar")
            return _source(stations)(start, count)

        pager = MergedStationPager([source], chunk_size=2)
        first = pager.page(0, 2)
        fail["now"] = True
        with self.assertRaises(RadioBrowserError):
            pager.page(2, 2)
        fail["now"] = False

        self.assertTrue(first.has_more)
        self.assertEqual([station.name for station in pager.page(2, 2).results], ["2", "3"])

    def test_each_source_asks_only_for_its_own_chunk(self):
        big = _source([_station(f"big{index}", 100 - index) for index in range(10)])
        small = _source([_station("small", 1)])
        pager = MergedStationPager([big, small], chunk_size=5, chunk_sizes=[40, 1])

        pager.page(0, 3)

        self.assertEqual(big.calls, [(0, 5)])
        self.assertEqual(small.calls, [(0, 1)])

    def test_error_reaches_the_caller_when_nothing_answers(self):
        def broken(_start, _count):
            raise RadioBrowserError("fora do ar")

        with self.assertRaises(RadioBrowserError):
            MergedStationPager([broken, broken]).page(0, 50)

    def test_a_source_that_repeats_itself_ends_instead_of_looping(self):
        def stuck(_start, count):
            return RadioResultPage(results=[_station("a", 5)], has_more=True)

        page = MergedStationPager([stuck], chunk_size=1).page(0, 50)

        self.assertEqual([station.name for station in page.results], ["a"])
        self.assertFalse(page.has_more)

    def test_a_page_already_built_is_not_fetched_again(self):
        source = _source([_station(str(index), 100 - index) for index in range(5)])
        pager = MergedStationPager([source], chunk_size=10)

        pager.page(0, 2)
        pager.page(0, 2)

        self.assertEqual(source.calls, [(0, 10)])


class LanguageFolderTests(unittest.TestCase):
    def test_languages_come_whole_and_each_opens_every_spelling(self):
        client = Mock()
        client.languages.return_value = [
            {"name": "portuguese", "stationcount": 2},
            {"name": "brazilian portuguese", "stationcount": 1},
        ]
        # Como o diretório, a busca respeita offset e limit.
        client.search_stations.side_effect = lambda **search: {
            "portuguese": [
                {"name": "Lisboa FM", "url": "https://example.com/lisboa", "stationuuid": "1", "clickcount": 9},
            ],
            "brazilian portuguese": [
                {"name": "Rio FM", "url": "https://example.com/rio", "stationuuid": "2", "clickcount": 20},
            ],
        }[search["language"]][search.get("offset", 0):search.get("offset", 0) + search.get("limit", 50)]
        service = RadioService(Mock(), client=client)

        languages = open_radio_folder(RadioFolderItem(FOLDER_LANGUAGES, "Idiomas"), service)
        page = languages.fetch_page(0, 50)

        self.assertFalse(page.has_more)
        self.assertEqual([(item.kind, item.title, item.detail_text) for item in page.results],
                         [(FOLDER_LANGUAGE, "Português", "cerca de 3 rádios")])
        self.assertEqual(languages.fetch_page(50, 50).results, [])
        self.assertEqual(client.languages.call_args.kwargs["limit"], 5000)

        stations = open_radio_folder(page.results[0], service)
        self.assertEqual(stations.title, "Idioma Português")
        self.assertEqual([station.name for station in stations.fetch_page(0, 50).results], ["Rio FM", "Lisboa FM"])
        self.assertEqual(
            sorted({call.kwargs["language"] for call in client.search_stations.call_args_list}),
            ["brazilian portuguese", "portuguese"],
        )


class _Panel:
    def __init__(self, selected_ids=(), focused=False):
        self.selected_ids = list(selected_ids)
        self.focused = focused
        self.focus_calls = 0

    def get_selected_result_ids(self):
        return list(self.selected_ids)

    def results_have_focus(self):
        return self.focused

    def IsShownOnScreen(self):
        return True

    def focus_results(self):
        self.focus_calls += 1


class _RadioFrame(RadioLifecycleMixin, RadioNavigationMixin):
    def __init__(self, panel):
        self.panel = panel
        home = RadioResultsView(title="Início")
        self.folder = RadioResultsView(title="Idioma Português")
        self._radio_view_stack = [home, self.folder]
        self.opened = []

    def _get_radio_panel(self):
        return self.panel

    def _sync_radio_local_views(self):
        pass

    def _open_screen_tab(self, *args, **kwargs):
        self.opened.append(kwargs)


class RadioReopenTests(unittest.TestCase):
    def test_closing_from_the_list_reopens_on_the_same_station_with_focus(self):
        panel = _Panel(selected_ids=["station:rio"], focused=True)
        frame = _RadioFrame(panel)

        frame._on_radio_screen_closed()
        frame.panel = None
        with patch("player.frames.radio.lifecycle.wx") as wx_module:
            frame.on_open_radio()

        self.assertEqual(frame.folder.selected_id, "station:rio")
        self.assertEqual(frame._radio_pending_result_selection, "station:rio")
        wx_module.CallAfter.assert_called_once_with(frame._focus_radio_results_after_reopen)

    def test_closing_from_the_search_field_keeps_the_selection_but_not_the_focus(self):
        frame = _RadioFrame(_Panel(selected_ids=["station:rio"], focused=False))

        frame._on_radio_screen_closed()
        frame.panel = None
        with patch("player.frames.radio.lifecycle.wx") as wx_module:
            frame.on_open_radio()

        self.assertEqual(frame._radio_pending_result_selection, "station:rio")
        wx_module.CallAfter.assert_not_called()

    def test_switching_to_an_open_tab_changes_nothing(self):
        frame = _RadioFrame(_Panel(selected_ids=["station:rio"], focused=True))
        frame._radio_resume_in_results = True

        with patch("player.frames.radio.lifecycle.wx") as wx_module:
            frame.on_open_radio()

        self.assertFalse(getattr(frame, "_radio_pending_result_selection", ""))
        wx_module.CallAfter.assert_not_called()


if __name__ == "__main__":
    unittest.main()
