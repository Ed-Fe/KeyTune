from __future__ import annotations

import pathlib
import sys
import unittest
from unittest.mock import Mock, patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.frames.youtube_music.lifecycle import LifecycleMixin
from player.frames.youtube_music.navigation import ResultsNavigationMixin, YouTubeResultsView


class _Panel:
    def __init__(self, selected_ids=(), focused=False):
        self.selected_ids = list(selected_ids)
        self.focused = focused
        self.focus_calls = 0

    def get_selected_search_result_ids(self):
        return list(self.selected_ids)

    def search_results_have_focus(self):
        return self.focused

    def IsShownOnScreen(self):
        return True

    def focus_search_results(self):
        self.focus_calls += 1


class _Service:
    def has_saved_browser_auth(self):
        return False


class _KeyTubeFrame(LifecycleMixin, ResultsNavigationMixin):
    def __init__(self, panel):
        self.panel = panel
        home = YouTubeResultsView(title="Início")
        self.folder = YouTubeResultsView(title="Inscrições")
        self._youtube_music_results_view_stack = [home, self.folder]
        self.opened = []
        self.detached = Mock()

    def _youtube_music_integration_enabled(self):
        return True

    def _get_youtube_music_service(self):
        return _Service()

    def _get_youtube_music_panel(self):
        return self.panel

    def _create_youtube_music_page(self, parent):
        return self.panel

    def _refresh_youtube_music_screen_later(self):
        pass

    def _open_screen_tab(self, *args, **kwargs):
        self.opened.append(kwargs)

    def _auto_load_youtube_music_library_if_needed(self):
        pass

    def _on_youtube_music_screen_closed(self):
        self.detached()


class KeyTubeReopenTests(unittest.TestCase):
    def test_closing_from_the_list_reopens_on_the_same_item_with_focus(self):
        frame = _KeyTubeFrame(_Panel(selected_ids=["video:abc"], focused=True))

        frame._on_youtube_music_tab_closed()
        frame.panel = None
        with patch("player.frames.youtube_music.lifecycle.wx") as wx_module:
            frame.on_open_youtube_music(None)

        self.assertEqual(frame.folder.selected_id, "video:abc")
        self.assertEqual(frame._youtube_music_pending_result_selection, "video:abc")
        wx_module.CallAfter.assert_called_once_with(frame._focus_youtube_music_results_after_reopen)
        frame.detached.assert_called_once_with()
        self.assertIs(frame.opened[0]["on_close"].__func__, _KeyTubeFrame._on_youtube_music_tab_closed)

    def test_closing_from_the_search_field_keeps_the_selection_but_not_the_focus(self):
        frame = _KeyTubeFrame(_Panel(selected_ids=["video:abc"], focused=False))

        frame._on_youtube_music_tab_closed()
        frame.panel = None
        with patch("player.frames.youtube_music.lifecycle.wx") as wx_module:
            frame.on_open_youtube_music(None)

        self.assertEqual(frame._youtube_music_pending_result_selection, "video:abc")
        wx_module.CallAfter.assert_not_called()

    def test_switching_to_an_open_tab_changes_nothing(self):
        frame = _KeyTubeFrame(_Panel(selected_ids=["video:abc"], focused=True))
        frame._youtube_music_resume_in_results = True

        with patch("player.frames.youtube_music.lifecycle.wx") as wx_module:
            frame.on_open_youtube_music(None)

        self.assertFalse(getattr(frame, "_youtube_music_pending_result_selection", ""))
        wx_module.CallAfter.assert_not_called()

    def test_focus_after_reopen_goes_to_the_list(self):
        panel = _Panel()
        frame = _KeyTubeFrame(panel)

        frame._focus_youtube_music_results_after_reopen()

        self.assertEqual(panel.focus_calls, 1)


if __name__ == "__main__":
    unittest.main()
