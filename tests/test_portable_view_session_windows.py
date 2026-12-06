"""Windows host contract tests without needing wx or the packaged worker."""

from pathlib import Path
import sys
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.plugins import portable_archive
from player.plugins.manifest import PluginPermission
from player.plugins.portable_view_session import playback_view_snapshot, render_installed_view


class PortableViewSessionWindowsTests(unittest.TestCase):
    def setUp(self):
        self.manifest = SimpleNamespace(id="org.example.source", permissions={PluginPermission.PLAYBACK_READ})
        self.package = SimpleNamespace(manifest=self.manifest, sha256="a" * 64)
        self.runtime = Mock()
        self.stopped = threading.Event()
        self.state = {"event": {"viewId": "example", "controlId": "read", "type": "activate"},
                      "values": {"caption": "text"}, "playback": {"title": "Title", "artist": "Artist", "playing": True}}

    def render(self, *, consent):
        return render_installed_view(self.runtime, Path("."), self.package, self.state,
                                     playback_allowed=consent, stopped=self.stopped)

    def test_rechecks_approved_digest_for_live_events_and_limits_grant_to_consent(self):
        with patch.object(portable_archive, "source_for_view", create=True, return_value=(self.manifest, b"data")) as source, \
             patch.object(portable_archive, "supports_portable_view", create=True, return_value=True):
            self.render(consent=False)
            self.runtime.render.assert_called_with(b"data", {**self.state, "playback": None})
            self.render(consent=True)
            self.runtime.render.assert_called_with(b"data", self.state)
            self.assertEqual(source.call_count, 2)
            self.assertEqual(source.call_args.args[:3], (Path("."), self.manifest.id, self.package.sha256))

    def test_changed_permissions_and_closed_session_do_not_execute(self):
        other = SimpleNamespace(id=self.manifest.id, permissions=set())
        with patch.object(portable_archive, "source_for_view", create=True, return_value=(other, b"replacement")), \
             patch.object(portable_archive, "supports_portable_view", create=True, return_value=True):
            with self.assertRaises(ValueError):
                self.render(consent=True)
        self.stopped.set()
        with patch.object(portable_archive, "source_for_view", create=True, return_value=(self.manifest, b"data")), \
             patch.object(portable_archive, "supports_portable_view", create=True, return_value=True):
            self.assertIsNone(self.render(consent=True))
        self.runtime.render.assert_not_called()

    def test_playback_surface_never_includes_source_location(self):
        frame = SimpleNamespace(player=SimpleNamespace(is_playing=lambda: True,
                                                       get_public_playback_labels=lambda: ("Title", "Artist")))
        frame._get_active_playlist_state = lambda: SimpleNamespace(current_media_path="/home/private/something")
        self.assertEqual(playback_view_snapshot(frame), self.state["playback"])
        frame._get_active_playlist_state = lambda: None
        self.assertIsNone(playback_view_snapshot(frame))
