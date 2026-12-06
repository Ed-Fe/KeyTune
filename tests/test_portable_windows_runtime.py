import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from player.plugins import portable_windows_runtime as runtime
from player.plugins.portable_archive import PackageError, source_for_view, store_inactive
from test_portable_plugin_archive import MANIFEST, pack


class WindowsPortableRuntimeTests(unittest.TestCase):
    def test_input_contains_only_bounded_consent_snapshot(self):
        frame = runtime._encode_input({
            "values": {"query": "Canção", "selected": True},
            "event": {"viewId": "view", "controlId": "button", "type": "activate"},
            "playback": {"title": "Audiolivro\nparte 2", "artist": "https://private.example/user",
                         "playing": True, "url": "https://private.example/file", "token": "ignore"},
        })
        value = json.loads(frame)
        self.assertEqual(value["mode"], "view")
        self.assertEqual(value["input"]["playback"], {
            "title": "Audiolivro parte 2", "artist": "", "playing": True})
        self.assertIsNone(json.loads(runtime._encode_input({}))["input"]["playback"])

    def test_rejects_unexpected_shape_invalid_events_and_oversized_input(self):
        for value in (
            {"capability": "network"}, {"values": {"x": {"url": "https://example.test"}}},
            {"event": {"viewId": "a", "controlId": "b", "type": "change"}},
            {"values": {f"field{x}": "😀" * 512 for x in range(32)}},
        ):
            with self.subTest(value=list(value)), self.assertRaises(runtime.PortableRuntimeError):
                runtime._encode_input(value)

    def test_exact_reviewed_install_bytes_only(self):
        manifest = {**MANIFEST, "minimum_keytune_version": "2.6.0",
                    "permissions": ["ui.view", "playback.read"], "network_origins": []}
        payload = pack(manifest)
        digest = hashlib.sha256(payload).hexdigest()
        with tempfile.TemporaryDirectory() as destination:
            store = Path(destination) / "packaged"
            store_inactive(payload, store, approved_sha256=digest, keytune_version="2.6.0")
            selected, script = source_for_view(store, manifest["id"], digest, "2.6.0")
            self.assertEqual(selected.id, manifest["id"])
            self.assertTrue(script)
            target = store / (manifest["id"] + ".ktplugin")
            target.write_bytes(pack({**manifest, "version": "2.0.0"}))
            with self.assertRaisesRegex(PackageError, "changed"):
                source_for_view(store, manifest["id"], digest, "2.6.0")

    def test_network_package_can_be_stored_but_not_launched(self):
        payload = pack({**MANIFEST, "minimum_keytune_version": "2.6.0"})
        digest = hashlib.sha256(payload).hexdigest()
        with tempfile.TemporaryDirectory() as destination:
            store = Path(destination) / "packaged"
            selected = store_inactive(payload, store, approved_sha256=digest, keytune_version="2.6.0")
            with self.assertRaisesRegex(PackageError, "cannot run"):
                source_for_view(store, selected.manifest.id, digest, "2.6.0")

    def test_strict_integrity_manifest(self):
        with tempfile.TemporaryDirectory() as destination:
            manifest = Path(destination) / runtime._MANIFEST
            files = {runtime._LAUNCHER: "a" * 64, runtime._WORKER: "b" * 64}
            manifest.write_text(json.dumps({"schema_version": 1, "files": files}), encoding="utf-8")
            self.assertEqual(runtime._integrity(manifest), files)
            for invalid in (
                '{"schema_version":1,"schema_version":1,"files":{}}',
                json.dumps({"schema_version": True, "files": files}),
                json.dumps({"schema_version": 1, "files": {**files, "foreign.exe": "c" * 64}}),
            ):
                manifest.write_text(invalid, encoding="utf-8")
                with self.assertRaises((ValueError, runtime.PortableRuntimeError)):
                    runtime._integrity(manifest)
