import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
import zipfile

SRC_ROOT = Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.plugins.installer import InstallationError, install_archive, verify_archive
from player.plugins.manifest import ManifestError, PluginManifest
from player.plugins.marketplace import MarketplaceEntry, MarketplaceError

WINDOWS = {
    "platform": "windows", "api_version": "3.0", "keytune_version": "2.6.1",
    "runtimes": frozenset({"python"}),
}


def package_manifest(**overrides):
    return {
        "id": "org.example.source", "name": "Fixture", "author": "Tests",
        "api_version": "3.0", "version": "1.0.0", "entrypoint": "plugin:Plugin",
        **overrides,
    }


def catalog_entry(**overrides):
    return {
        "id": "org.example.source", "name": "Fixture", "author": "Tests",
        "version": "1.0.0", "download_url": "https://example.com/fixture.ktplugin",
        "sha256": "a" * 64, **overrides,
    }


def write_package(path, manifest, member, source="pass"):
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("keytune-plugin.json", json.dumps(manifest))
        if member:
            archive.writestr(member, source)


class PluginMarketplaceCompatibilityTests(unittest.TestCase):
    def test_legacy_catalog_metadata_is_unknown_until_manifest_is_read(self):
        entry = MarketplaceEntry.from_dict(catalog_entry())
        self.assertIsNone(entry.api_version)
        self.assertEqual(entry.platforms, {"windows"})
        self.assertIsNone(entry.compatibility_error(**WINDOWS))
        old = PluginManifest.from_dict(package_manifest(api_version="2.0"))
        entry.validate_manifest(old)
        self.assertIn("API 2.0", old.compatibility_error(**WINDOWS))

    def test_explicit_catalog_requires_complete_and_valid_profile(self):
        explicit = dict(
            runtime="javascript", platforms=["windows", "android"],
            api_version="3.0", minimum_keytune_version="2.0.0",
        )
        accepted = MarketplaceEntry.from_dict(catalog_entry(**explicit))
        for bad in (
            {"runtime": "javascript"},
            dict(explicit, platforms=["windows", "windows"]),
            dict(explicit, runtime="python"),
            dict(explicit, api_version="3"),
            dict(explicit, minimum_keytune_version=True),
        ):
            with self.subTest(bad=bad), self.assertRaises(MarketplaceError):
                MarketplaceEntry.from_dict(catalog_entry(**bad))
        self.assertIn("javascript", accepted.compatibility_error(**WINDOWS))
        self.assertIsNone(accepted.compatibility_error(**dict(WINDOWS, runtimes=frozenset({"javascript"}))))

    def test_catalog_rejects_manifest_runtime_and_compatibility_mismatch(self):
        entry = MarketplaceEntry.from_dict(catalog_entry(
            runtime="javascript", platforms=["windows", "android"],
            api_version="3.0", minimum_keytune_version="2.0.0",
        ))
        javascript = dict(runtime="javascript", platforms=["android", "windows"], entrypoint="code/plugin.mjs")
        entry.validate_manifest(PluginManifest.from_dict(package_manifest(**javascript)))
        for value in (
            package_manifest(),
            package_manifest(**javascript, api_version="3.1"),
            package_manifest(**javascript, minimum_keytune_version="2.1.0"),
            package_manifest(**dict(javascript, platforms=["android"])),
        ):
            with self.subTest(value=value), self.assertRaises(MarketplaceError):
                entry.validate_manifest(PluginManifest.from_dict(value))

    def test_javascript_requires_safe_module_and_network_origins(self):
        js = dict(runtime="javascript", platforms=["android", "windows"], entrypoint="code/plugin.mjs")
        supported = PluginManifest.from_dict(package_manifest(
            **js, permissions=["network", "media.source"], network_origins=["https://ARCHIVE.example:443"],
        ))
        self.assertEqual(supported.isolation, "sandbox")
        self.assertEqual(supported.network_origins, ("https://archive.example",))
        self.assertEqual(PluginManifest.from_dict(supported.to_dict()), supported)
        for entrypoint in ("../plugin.mjs", "dir/../plugin.mjs", "/plugin.mjs", "plugin.py", "plugin:Plugin"):
            with self.subTest(entrypoint=entrypoint), self.assertRaises(ManifestError):
                PluginManifest.from_dict(package_manifest(**dict(js, entrypoint=entrypoint)))
        for origins in (
            ["http://example.com"], ["https://user@example.com"], ["https://*.example.com"],
            ["https://example.com?scope=x"], ["https://example.com/path"], ["https://example.com:65536"],
            ["https://example.com:443", "https://EXAMPLE.com"],
        ):
            with self.subTest(origins=origins), self.assertRaises(ManifestError):
                PluginManifest.from_dict(package_manifest(**js, permissions=["network"], network_origins=origins))
        with self.assertRaises(ManifestError):
            PluginManifest.from_dict(package_manifest(**js, network_origins=["https://example.com"]))
        with self.assertRaises(ManifestError):
            PluginManifest.from_dict(package_manifest(**js, isolation="in_process"))

    def test_archive_entrypoint_and_approval_checksum(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "fixture.ktplugin"
            js = package_manifest(runtime="javascript", platforms=["android", "windows"], entrypoint="plugin.mjs")
            write_package(archive, js, "plugin.py")
            with self.assertRaises(InstallationError):
                verify_archive(archive)
            write_package(archive, js, "plugin.mjs", "export const value = 1")
            manifest, digest = verify_archive(archive)
            self.assertEqual(manifest.runtime, "javascript")
            self.assertEqual(digest, hashlib.sha256(archive.read_bytes()).hexdigest())
            write_package(archive, js, "plugin.mjs", "export const value = 2")
            with self.assertRaisesRegex(InstallationError, "SHA-256"):
                install_archive(archive, root / "plugins", expected_sha256=digest)
            self.assertFalse((root / "plugins").exists())

    def test_incompatible_catalog_never_downloads_in_windows_manager(self):
        try:
            from player.plugins import dialog
        except ModuleNotFoundError as exc:
            if exc.name == "wx":
                self.skipTest("wxPython not available on this test host")
            raise
        entry = MarketplaceEntry.from_dict(catalog_entry(
            runtime="javascript", platforms=["windows", "android"],
            api_version="3.0", minimum_keytune_version="2.0.0",
        ))
        manager = Mock()
        with patch.object(dialog, "download_package") as download, patch.object(dialog.wx, "CallAfter") as after:
            dialog.PluginManagerDialog._download_entry(manager, entry)
            download.assert_not_called()
            after.assert_called_once()
        self.assertIn("Incompatível", dialog.marketplace_details(entry))


if __name__ == "__main__":
    unittest.main()
