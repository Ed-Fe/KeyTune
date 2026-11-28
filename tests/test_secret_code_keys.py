"""O código secreto na janela: o B e o A dele não chegam aos atalhos."""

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

CODE = "up up down down left right left right B A".split()


class _Event:
    def __init__(self, key):
        self.key = key
        self.Skip = Mock()

    def GetKeyCode(self):
        return getattr(wx, f"WXK_{self.key.upper()}") if len(self.key) > 1 else ord(self.key)

    def _no(self):
        return False

    ControlDown = AltDown = ShiftDown = HasAnyModifiers = CmdDown = MetaDown = _no


@unittest.skipIf(wx is None, "precisa do wxPython")
class SecretCodeKeysTests(unittest.TestCase):
    def setUp(self):
        from player.frames.commands.key_navigation import KeyNavigationMixin

        class Frame(KeyNavigationMixin):
            def __init__(self):
                self._announce = Mock()
                self._unlock_secret_equalizer_presets = Mock(return_value=True)
                self._handle_custom_shortcut = Mock(return_value=True)

            def _get_browser_panel(self):
                return None

            def _get_tab_state(self):
                return None

            def _focused_window_drives_playback(self):
                return True

        self.frame = Frame()
        base = "player.frames.commands.key_navigation."
        for name in ("play_list_edge_sound", "interface_sounds.play_for"):
            patcher = patch(base + name)
            patcher.start()
            self.addCleanup(patcher.stop)
        for name, value in (("is_switch_window_key", False),):
            patcher = patch(base + name, return_value=value)
            patcher.start()
            self.addCleanup(patcher.stop)
        patcher = patch.object(wx.Window, "FindFocus", return_value=None)
        patcher.start()
        self.addCleanup(patcher.stop)

    def _press(self, keys):
        for key in keys:
            self.frame.on_key_down(_Event(key))

    def test_the_code_unlocks_and_its_last_keys_stop_there(self):
        self._press(CODE)

        self.frame._unlock_secret_equalizer_presets.assert_called_once_with()
        reached = [call.args[0].key for call in self.frame._handle_custom_shortcut.call_args_list]
        self.assertEqual(reached, CODE[:6])

    def test_a_alone_is_still_a_shortcut(self):
        self._press(["A"])

        self.frame._handle_custom_shortcut.assert_called_once()
        self.frame._unlock_secret_equalizer_presets.assert_not_called()


if __name__ == "__main__":
    unittest.main()
