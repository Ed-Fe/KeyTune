"""A aba de podcasts na janela: reabrir no mesmo lugar, rótulos da lista, baixar e tocar."""

from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.frames.podcasts.actions import PodcastActionsMixin
from player.frames.podcasts.lifecycle import PodcastLifecycleMixin
from player.frames.podcasts.navigation import PodcastNavigationMixin, PodcastResultsView
from player.frames.podcasts.now_playing import PodcastNowPlayingMixin
from player.frames.radio.lifecycle import RadioLifecycleMixin
from player.podcasts.folders import FOLDER_COUNTRY, FOLDER_SHOW
from player.podcasts.models import PodcastEpisode, PodcastFolderItem, PodcastResultPage, PodcastShow

FEED_URL = "https://exemplo.com.br/feed.xml"


def _episode(number, podcast_title="Podcast de Teste"):
    return PodcastEpisode(
        title=f"Episódio {number}",
        enclosure_url=f"https://cdn.exemplo.com.br/ep{number}.mp3",
        feed_url=FEED_URL,
        podcast_title=podcast_title,
        published_epoch=1736157600,
        duration_ms=65000,
    )


class _Panel:
    def __init__(self, selected=(), focused=False):
        self.selected = list(selected)
        self.focused = focused
        self.focus_calls = 0
        self.views = []

    def get_selected_results(self):
        return list(self.selected)

    def get_selected_result_ids(self):
        return [result.stable_id for result in self.selected]

    def results_have_focus(self):
        return self.focused

    def IsShownOnScreen(self):
        return True

    def focus_results(self):
        self.focus_calls += 1

    def update_view(self, **kwargs):
        self.views.append(kwargs)


class _Service:
    def __init__(self, records=None, subscribed=()):
        self._records = records or {}
        self._subscribed = set(subscribed)
        self.remembered = []

    def records(self, episodes):
        return {episode.key: self._records[episode.key] for episode in episodes if episode.key in self._records}

    def subscription_keys(self):
        return set(self._subscribed)

    def subscriptions(self):
        return []

    def in_progress(self):
        return []

    def recents(self):
        return []

    def remember_episode(self, episode):
        self.remembered.append(episode)
        return True

    def episode_for_media_path(self, media_path, fallback_name=""):
        for episode in (_episode(1), _episode(2)):
            if episode.media_path == media_path:
                return episode
        return PodcastEpisode(title=fallback_name, enclosure_url="https://cdn.exemplo.com.br/x.mp3")


class _PodcastsFrame(PodcastLifecycleMixin, PodcastNavigationMixin, PodcastActionsMixin, PodcastNowPlayingMixin):
    def __init__(self, panel, service=None):
        self.panel = panel
        self.service = service or _Service()
        home = PodcastResultsView(title="Início", kind="home")
        self.folder = PodcastResultsView(title="Podcast de Teste", kind=FOLDER_SHOW)
        self._podcast_view_stack = [home, self.folder]
        self.opened = []
        self.announcements = []
        self.downloads = []

    def _get_podcast_service(self):
        return self.service

    def _podcast_region(self):
        return ("BR", "Brasil")

    def _get_podcasts_panel(self):
        return self.panel

    def _sync_podcast_local_views(self):
        pass

    def _open_screen_tab(self, *args, **kwargs):
        self.opened.append(kwargs)

    def _format_time_ms(self, position_ms):
        return f"{position_ms // 60000}:{position_ms // 1000 % 60:02d}"

    def _announce(self, message, *_args):
        self.announcements.append(message)

    def download_media_entries(self, entries, *, folder_name=""):
        self.downloads.append((list(entries), folder_name))

    def _media_label(self, _media_path):
        return "Rótulo"


class PodcastRadioCountryTests(unittest.TestCase):
    class Frame(RadioLifecycleMixin, PodcastLifecycleMixin):
        def __init__(self, podcast_country):
            self.settings = SimpleNamespace(radio_country_code="PT", radio_country_name="Portugal",
                                            podcast_country_code=podcast_country)
            self._save_settings = Mock()
            self._apply_radio_region_change = Mock()
            self._announce = Mock()
            self._podcast_view_stack = [object()]
            self._podcast_home_view = Mock(return_value=object())
            self._cancel_podcast_task = Mock()
            self._refresh_podcasts_screen = Mock()

    def test_setting_radio_country_refreshes_a_following_podcast_catalog(self):
        frame = self.Frame("")
        frame._set_radio_country("BR", "Brasil")
        self.assertEqual(frame._podcast_region(), ("BR", "Brasil"))
        self.assertEqual(frame.settings.podcast_country_code, "")
        frame._refresh_podcasts_screen.assert_called_once()

    def test_setting_radio_country_does_not_override_an_explicit_podcast_country(self):
        frame = self.Frame("US")
        frame._set_radio_country("BR", "Brasil")
        self.assertEqual(frame._podcast_region()[0], "US")
        frame._refresh_podcasts_screen.assert_not_called()


class PodcastCountryNavigationTests(unittest.TestCase):
    def test_country_opens_while_loading_and_repeated_open_keeps_the_first_request(self):
        country = PodcastFolderItem(FOLDER_COUNTRY, "Portugal", payload="PT")
        panel = _Panel(selected=[country])
        frame = _PodcastsFrame(panel)
        show = PodcastShow(title="Podcast", feed_url=FEED_URL)
        frame.service.fetch_top_shows = Mock(return_value=PodcastResultPage(results=[show]))
        with patch("player.frames.podcasts.navigation.threading.Thread") as thread:
            with patch("player.frames.podcasts.navigation.wx.CallAfter", side_effect=lambda callback, *args: callback(*args)):
                self.assertTrue(frame.on_browse_podcast_result())
                self.assertEqual(frame._podcast_current_view().country_code, "PT")
                self.assertTrue(panel.views[-1]["loading"])
                self.assertFalse(frame.on_browse_podcast_result(country))
                self.assertFalse(frame.on_refresh_podcast_results())
                thread.assert_called_once()
                thread.call_args.kwargs["target"]()

        frame.service.fetch_top_shows.assert_called_once_with(country_code="PT")
        self.assertEqual(frame._podcast_current_view().results, [show])
        self.assertFalse(panel.views[-1]["loading"])
        self.assertTrue(frame.on_podcast_results_back())
        self.assertEqual(frame._podcast_current_view().selected_id, country.stable_id)


class PodcastReopenTests(unittest.TestCase):
    def test_closing_from_the_list_reopens_on_the_same_item_with_focus(self):
        episode = _episode(1)
        frame = _PodcastsFrame(_Panel(selected=[episode], focused=True))

        frame._on_podcasts_screen_closed()
        frame.panel = None
        with patch("player.frames.podcasts.lifecycle.wx") as wx_module:
            frame.on_open_podcasts(None)

        self.assertEqual(frame.folder.selected_id, episode.stable_id)
        self.assertEqual(frame._podcast_pending_result_selection, episode.stable_id)
        wx_module.CallAfter.assert_called_once_with(frame._focus_podcast_results_after_reopen)
        self.assertIs(frame.opened[0]["on_close"].__func__, _PodcastsFrame._on_podcasts_screen_closed)

    def test_closing_from_the_search_field_keeps_the_selection_but_not_the_focus(self):
        episode = _episode(1)
        frame = _PodcastsFrame(_Panel(selected=[episode], focused=False))

        frame._on_podcasts_screen_closed()
        frame.panel = None
        with patch("player.frames.podcasts.lifecycle.wx") as wx_module:
            frame.on_open_podcasts(None)

        self.assertEqual(frame._podcast_pending_result_selection, episode.stable_id)
        wx_module.CallAfter.assert_not_called()

    def test_switching_to_an_open_tab_changes_nothing(self):
        frame = _PodcastsFrame(_Panel(selected=[_episode(1)], focused=True))
        frame._podcast_resume_in_results = True

        with patch("player.frames.podcasts.lifecycle.wx") as wx_module:
            frame.on_open_podcasts(None)

        self.assertFalse(getattr(frame, "_podcast_pending_result_selection", ""))
        wx_module.CallAfter.assert_not_called()

    def test_focus_after_reopen_goes_to_the_list(self):
        panel = _Panel()
        _PodcastsFrame(panel)._focus_podcast_results_after_reopen()
        self.assertEqual(panel.focus_calls, 1)


class PodcastLabelTests(unittest.TestCase):
    def test_episode_labels_say_where_it_stopped_or_that_it_was_heard(self):
        stopped, heard, new = _episode(1), _episode(2), _episode(3)
        records = {
            stopped.key: SimpleNamespace(resume_position_ms=125000, last_played_epoch=10),
            heard.key: SimpleNamespace(resume_position_ms=0, last_played_epoch=10),
        }
        frame = _PodcastsFrame(_Panel(), _Service(records=records))
        view = PodcastResultsView(title="Podcast de Teste", kind=FOLDER_SHOW, results=[stopped, heard, new])

        labels = frame._podcast_result_labels(view)

        self.assertEqual(labels[0], "Episódio 1 — 06/01/2025 — 1:05 — parou em 2:05")
        self.assertEqual(labels[1], "Episódio 2 — 06/01/2025 — 1:05 — já ouvido")
        self.assertEqual(labels[2], "Episódio 3 — 06/01/2025 — 1:05")

    def test_lists_mixing_podcasts_name_the_podcast_and_mark_subscriptions(self):
        show = PodcastShow(title="Podcast de Teste", feed_url=FEED_URL)
        frame = _PodcastsFrame(_Panel(), _Service(subscribed={show.key}))
        view = PodcastResultsView(title="Busca", results=[show, _episode(1)])

        labels = frame._podcast_result_labels(view)

        self.assertEqual(labels[0], "Podcast de Teste — assinado")
        self.assertEqual(labels[1], "Episódio 1 — Podcast de Teste — 06/01/2025 — 1:05")


class PodcastActionTests(unittest.TestCase):
    def test_download_puts_each_episode_in_its_podcast_folder(self):
        frame = _PodcastsFrame(_Panel(selected=[_episode(1), _episode(2, "Outro: podcast?")]))

        self.assertTrue(frame.download_selected_podcast_episodes())

        entries, _folder = frame.downloads[0]
        self.assertEqual(
            entries,
            [
                (_episode(1).media_path, "Episódio 1", "Podcast de Teste"),
                (_episode(2, "Outro: podcast?").media_path, "Episódio 2", "Outro_ podcast_"),
            ],
        )

    def test_download_without_episodes_explains(self):
        frame = _PodcastsFrame(_Panel(selected=[PodcastShow(title="Podcast", feed_url=FEED_URL)]))
        self.assertFalse(frame.download_selected_podcast_episodes())
        self.assertEqual(frame.downloads, [])
        self.assertEqual(frame.announcements, ["Selecione ao menos um episódio para baixar."])

    def test_playing_an_episode_remembers_it(self):
        service = _Service()
        frame = _PodcastsFrame(_Panel(), service)

        frame._remember_podcast_playback(_episode(1).media_path)
        frame._remember_podcast_playback("https://cdn.exemplo.com.br/musica.mp3")

        self.assertEqual(service.remembered, [_episode(1)])


if __name__ == "__main__":
    unittest.main()
