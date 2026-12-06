import io
import json
import hashlib
from pathlib import Path
import stat
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "src"))

from scripts.package_portable_fixture import build_fixture
from player.plugins.marketplace import MarketplaceEntry
from player.plugins.portable_archive import inspect_package, PackageError, remove_inactive, store_inactive

MANIFEST = {
    "id": "example-source", "name": "Example Source", "author": "Example", "version": "1.0.0",
    "runtime": "javascript", "platforms": ["windows", "android"], "minimum_keytune_version": "3.0.0",
    "api_version": "3.0", "entrypoint": "plugin.mjs",
}
SCRIPT = "throw new Error('Archive inspection must never execute a plugin');"


def pack(manifest=MANIFEST, script=SCRIPT, extra=()):
    target = io.BytesIO()
    with zipfile.ZipFile(target, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("keytune-plugin.json", json.dumps(manifest) if isinstance(manifest, dict) else manifest)
        archive.writestr("plugin.mjs", script)
        for name, data in extra:
            archive.writestr(name, data)
    return target.getvalue()


def inspect(payload, **kwargs):
    return inspect_package(payload, keytune_version="3.0.0", **kwargs)


class PortableArchiveTests(unittest.TestCase):
    def test_checked_in_fixture_is_reproducible_and_cross_platform(self):
        package = build_fixture()
        self.assertEqual(build_fixture(), package)
        native = inspect(package)
        self.assertEqual(inspect(package, platform="android"), native)
        self.assertEqual(native.manifest.id, "org.keytune.example.public-archive")

    def test_inert_archive_remains_compressed_outside_plugin_directory(self):
        data = pack(extra=[("assets/info.txt", "hello")])
        seen = inspect(data)
        with tempfile.TemporaryDirectory() as path:
            store = Path(path) / "inactive"
            self.assertEqual(store_inactive(data, store, keytune_version="3.0.0", approved_sha256=seen.sha256), seen)
            self.assertEqual(list(store.iterdir()), [store / f"{seen.manifest.id}.ktplugin"])
            self.assertEqual(next(store.iterdir()).read_bytes(), data)

    def test_approval_applies_only_to_same_bytes(self):
        digest = inspect(pack()).sha256
        with tempfile.TemporaryDirectory() as path:
            store = Path(path) / "inactive"
            with self.assertRaisesRegex(PackageError, "changed after approval"):
                store_inactive(pack(script=SCRIPT+"\n"), store, keytune_version="3.0.0", approved_sha256=digest)
            self.assertFalse(store.exists())

    def test_replace_and_remove_require_review_of_the_installed_digest(self):
        first = pack()
        update = pack({**MANIFEST, "version": "1.0.1"})
        a = inspect(first)
        b = inspect(update)
        with tempfile.TemporaryDirectory() as path:
            store = Path(path)
            store_inactive(first, store, keytune_version="3.0.0", approved_sha256=a.sha256)
            with self.assertRaisesRegex(PackageError, "replacement was not approved"):
                store_inactive(update, store, keytune_version="3.0.0", approved_sha256=b.sha256)
            store_inactive(update, store, keytune_version="3.0.0", approved_sha256=b.sha256, replace_sha256=a.sha256)
            with self.assertRaisesRegex(PackageError, "changed after approval"):
                remove_inactive(store, b.manifest.id, approved_sha256=a.sha256)
            self.assertTrue(remove_inactive(store, b.manifest.id, approved_sha256=b.sha256))
            self.assertFalse(remove_inactive(store, b.manifest.id, approved_sha256=b.sha256))

    def test_rejects_paths_and_non_regular_entries(self):
        symlink = zipfile.ZipInfo("assets/link")
        symlink.create_system = 3
        symlink.external_attr = (stat.S_IFLNK | 0o777) << 16
        examples = [
            [("../outside", "a")], [("C:windows", "b")], [("assets/CON.txt", "c")],
            [("assets/a", "d"), ("Assets/b", "e")], [("assets", "f"), ("assets/b", "g")],
            [("a//b", "h")], [(symlink, "target")],
        ]
        for paths in examples:
            with self.subTest(paths=paths), self.assertRaises(PackageError):
                inspect(pack(extra=paths))

    def test_validates_profile_and_catalog_metadata(self):
        data = pack()
        entry = {**MANIFEST, "download_url": "https://archive.example/source.ktplugin",
                 "sha256": hashlib.sha256(data).hexdigest()}
        self.assertEqual(inspect(data, catalog_entry=MarketplaceEntry.from_dict(entry)).manifest.id, "example-source")
        for invalid in ({**entry, "version": "1.0.1"}, {**entry, "sha256": "0"*64}):
            with self.assertRaises(PackageError):
                inspect(data, catalog_entry=MarketplaceEntry.from_dict(invalid))
        with self.assertRaises(PackageError):
            inspect(pack({**MANIFEST, "platforms": ["android"]}))

    def test_rejects_oversize_and_malformed_manifest(self):
        for data in (
            pack(script=b"a"*262145), pack(script=b"\xff"), pack(script="  "),
            pack(manifest=json.dumps(MANIFEST)[:-1] + ',"id":"other"}'),
            pack(manifest={k:v for k,v in MANIFEST.items() if k != "minimum_keytune_version"}),
        ):
            with self.assertRaises(PackageError):
                inspect(data)


if __name__ == "__main__":
    unittest.main()
