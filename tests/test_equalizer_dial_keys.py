"""Ctrl+Alt+. e Ctrl+Alt+, giram o dial; sem Alt, continuam Parar e Preferências."""

import pathlib
import sys
import unittest
from unittest.mock import Mock, patch

SRC_ROOT = pathlib.Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

try:
    import wx
except ImportError:
    wx = None


class _Event:
    def __init__(self, key, *, alt):
        self.key, self.alt = key, alt
        self.Skip = Mock()

    def GetKeyCode(self):
        return ord(self.key)

    def ControlDown(self):
        return True

    HasAnyModifiers = CmdDown = ControlDown

    def AltDown(self):
        return self.alt

    def ShiftDown(self):
        return False

    MetaDown = ShiftDown


@unittest.skipIf(wx is None, "precisa do wxPython")
class EqualizerDialKeysTests(unittest.TestCase):
    def setUp(self):
        from player.frames.commands.key_navigation import KeyNavigationMixin

        class Frame(KeyNavigationMixin):
            def __init__(self):
                self.on_next_equalizer_preset = Mock()
                self.on_previous_equalizer_preset = Mock()
                self.on_open_preferences = Mock()
                self.on_stop = Mock()
                self.notebook = Mock()
                self.notebook.GetSelection.return_value = 0

            def _get_browser_panel(self):
                return None

            def _get_tab_state(self):
                return None

            def _get_playlist_state(self, *_args):
                return None

            def _focused_window_drives_playback(self):
                return True

        self.frame = Frame()
        base = "player.frames.commands.key_navigation."
        for target in (
            patch(base + "play_list_edge_sound"),
            patch(base + "is_switch_window_key", return_value=False),
            patch.object(wx.Window, "FindFocus", return_value=None),
        ):
            target.start()
            self.addCleanup(target.stop)

    def _called(self, key, *, alt):
        self.frame.on_key_down(_Event(key, alt=alt))
        names = ("on_next_equalizer_preset", "on_previous_equalizer_preset", "on_open_preferences", "on_stop")
        return [name for name in names if getattr(self.frame, name).called]

    def test_with_alt_they_turn_the_dial_and_nothing_else(self):
        self.assertEqual(self._called(".", alt=True), ["on_next_equalizer_preset"])
        self.frame.on_next_equalizer_preset.reset_mock()
        self.assertEqual(self._called(",", alt=True), ["on_previous_equalizer_preset"])

    def test_without_alt_the_comma_still_opens_the_preferences(self):
        self.assertEqual(self._called(",", alt=False), ["on_open_preferences"])


if __name__ == "__main__":
    unittest.main()
