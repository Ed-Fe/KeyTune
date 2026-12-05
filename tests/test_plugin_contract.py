import json
import io
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

src = Path(__file__).resolve().parents[1] / "src"
if str(src) not in sys.path:
    sys.path.insert(0, str(src))

from player.plugins.api import PluginAPI, PluginContext
from player.plugins.contract import METHOD_PERMISSIONS, PermissionDeniedError, authorize
from player.plugins.host import PluginHostAdapter
from player.plugins.manifest import PluginManifest, PluginPermission
from player.plugins.registry import InstalledPlugin
from player.plugins.service import PluginCompatibilityError, PluginService
from player.plugins.worker import WorkerBridge


class PluginContractTests(unittest.TestCase):
    def test_every_operation_has_a_real_host_handler(self):
        for method in METHOD_PERMISSIONS:
            self.assertTrue(callable(getattr(PluginHostAdapter, "_" + method.replace(".", "_"), None)), method)
        with self.assertRaises(NotImplementedError):
            authorize("unknown.call", {}, frozenset())
        with self.assertRaises(ValueError):
            authorize("playback.state", [], frozenset())

    def test_optional_account_permission_is_checked_by_the_shared_contract(self):
        permissions = frozenset({PluginPermission.YT_DLP})
        authorize("media.info", {}, permissions)
        with self.assertRaises(PermissionDeniedError):
            authorize("media.info", {"use_account_auth": True}, permissions)

    def test_events_arriving_during_a_host_call_are_not_lost(self):
        output = io.StringIO()
        bridge = WorkerBridge(output)

        class MockHost:
            def __init__(self):
                self.events = iter((
                    {"type": "event", "event": "playback.media_changed", "payload": {"title": "Teste"}},
                    {"type": "response", "result": 123},
                ))

            def readline(self, _limit):
                value = next(self.events)
                value["id"] = json.loads(output.getvalue())["id"]
                return json.dumps(value) + "\n"

        api = PluginAPI(PluginContext("org.test.rpc", Path("."), frozenset({PluginPermission.SETTINGS})), bridge)
        with patch("player.plugins.worker.sys.stdin", MockHost()):
            self.assertEqual(api.storage.get("test"), 123)
            self.assertEqual(bridge.next_message()["payload"]["title"], "Teste")
        self.assertEqual(api.available_methods(), ("storage.get", "storage.set"))
        self.assertFalse(hasattr(api, "get_setting"))

    def test_same_sdk_in_windows_process_and_in_process_hosts(self):
        for mode in ("process", "in_process"):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                plugin = root / "fixture"
                plugin.mkdir()
                (plugin / "plugin.py").write_text(
                    "class Plugin:\n"
                    " def __init__(self, api): self.api = api\n"
                    " def on_start(self):\n"
                    "  self.api.storage.set('runs', int(self.api.storage.get('runs', 0)) + 1)\n"
                    "  self.api.ui.add_menu_action('show', 'Mostrar', self.show)\n"
                    " def show(self): self.api.notifications.show('ready')\n",
                    encoding="utf-8",
                )
                manifest = PluginManifest.from_dict({
                    "id": "org.example.modular", "name": "Fixture", "version": "1.0.0",
                    "api_version": "3.0", "entrypoint": "plugin:Plugin", "author": "Test",
                    "isolation": mode, "permissions": ["settings", "notifications", "ui.menu"],
                })
                notifications, contributed = threading.Event(), threading.Event()
                callbacks, calls = [], []

                def dispatch(method, arguments, _manifest):
                    calls.append((method, arguments))
                    if method == "notifications.show":
                        notifications.set()
                    if method == "ui.register_menu":
                        return arguments
                    return arguments.get("default")

                def contribution(_manifest, _kind, payload):
                    callbacks.append(payload["callback"])
                    contributed.set()

                service = PluginService(root / "plugins", host_dispatch=dispatch, contribution_handler=contribution)
                try:
                    runtime = service.start(InstalledPlugin(manifest, plugin, True, manifest.permissions))
                    self.assertTrue(runtime.ready.wait(8), runtime.error)
                    self.assertTrue(contributed.wait(8), runtime.error)
                    callbacks[0]()
                    self.assertTrue(notifications.wait(8), runtime.error)
                    self.assertIn(("storage.set", {"key": "runs", "value": 1}), calls)
                finally:
                    service.stop_all()

    def test_portable_manifest_cannot_fall_back_to_a_python_host(self):
        manifest = PluginManifest.from_dict({
            "id": "org.example.portable", "name": "Portable", "version": "1.0.0",
            "api_version": "3.0", "entrypoint": "plugin.mjs", "author": "Test",
            "runtime": "javascript", "platforms": ["windows", "android"],
        })
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            service = PluginService(root / "plugins")
            with patch.object(service, "_start_process") as separate, patch.object(service, "_start_in_process") as direct:
                with patch.object(service, "_write_diagnostic"):
                    result = service.start(InstalledPlugin(manifest, root, True, manifest.permissions))
                self.assertIn("javascript", result.error)
                separate.assert_not_called()
                direct.assert_not_called()

    def test_previous_major_is_not_implicitly_activated(self):
        old = PluginManifest.from_dict({
            "id": "org.example.old", "name": "Old", "version": "1.0.0",
            "api_version": "2.0", "entrypoint": "plugin:Plugin", "author": "Test",
        })
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(PluginCompatibilityError):
                PluginService(Path(temp) / "plugins")._check_compatibility(old)


if __name__ == "__main__":
    unittest.main()
