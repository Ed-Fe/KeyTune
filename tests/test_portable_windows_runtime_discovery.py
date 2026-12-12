"""The checkout finds only the fixed local build; release builds never use it."""

import hashlib
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

SRC = Path(__file__).resolve().parents[1] / "src"
if str(SRC) not in sys.path:
    sys.path.insert(0, str(SRC))

from player.plugins import portable_windows_runtime as runtime_module


class PortableWindowsRuntimeDiscoveryTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        # Windows may spell the temp directory with an 8.3 short name.
        self.root = Path(temp.name).resolve()
        self.module_path = self.root / "src" / "player" / "plugins" / "portable_windows_runtime.py"
        self.output = self.root / "build" / "portable-plugin-dev"
        self.package = self.output / "portable_plugins"

    def load_source(self):
        with patch.object(runtime_module, "__file__", str(self.module_path)), patch.object(sys, "frozen", False, create=True):
            return runtime_module.PortableWindowsViewRuntime()

    def populate_build(self):
        self.package.mkdir(parents=True)
        files = {}
        for name in (runtime_module._LAUNCHER, runtime_module._WORKER):
            data = name.encode("utf-8")
            (self.package / name).write_bytes(data)
            files[name] = hashlib.sha256(data).hexdigest()
        manifest = json.dumps({"schema_version": 1, "files": files})
        for folder in (self.output, self.package):
            (folder / runtime_module._MANIFEST).write_text(manifest, encoding="ascii")

    def test_source_needs_a_local_build_then_uses_its_checksums(self):
        runtime = self.load_source()
        with patch.object(runtime_module.os, "name", "nt"):
            self.assertFalse(runtime.available())
        self.populate_build()
        expected_launcher = self.package / runtime_module._LAUNCHER
        with patch.object(runtime_module.os, "name", "nt"):
            self.assertTrue(runtime.available())
            self.assertEqual(runtime._paths(verify_bytes=True), expected_launcher)
        expected_launcher.write_bytes(b"tampered")
        with patch.object(runtime_module.os, "name", "nt"):
            with self.assertRaises(runtime_module.PortableRuntimeError):
                runtime._paths(verify_bytes=True)

    def test_frozen_build_never_uses_the_checkout_runtime(self):
        self.populate_build()
        exe = self.root / "dist" / "KeyTune.exe"
        with patch.object(runtime_module, "__file__", str(self.module_path)), patch.object(
            sys, "frozen", True, create=True
        ), patch.object(sys, "executable", str(exe)):
            runtime = runtime_module.PortableWindowsViewRuntime()
        self.assertEqual(runtime._directory, exe.parent / "portable_plugins")
        self.assertIsNone(runtime._checkout_output)
        with patch.object(runtime_module.os, "name", "nt"):
            self.assertFalse(runtime.available())
