import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from test_portable_plugin_archive import MANIFEST, pack
from player.plugins import portable_marketplace as marketplace
from player.plugins.marketplace import MarketplaceEntry, MarketplaceError
from player.plugins.portable_archive import PackageError, list_inactive, remove_inactive

ARCHIVE = (
    "https://raw.githubusercontent.com/Ed-Fe/keytune-plugins/"
    + "a" * 40 + "/packages/example.ktplugin"
)


class WindowsPortableMarketplaceTests(unittest.TestCase):
    def metadata(self, payload, **kwargs):
        return {
            **MANIFEST, "minimum_keytune_version": "2.6.0",
            "download_url": ARCHIVE, "sha256": hashlib.sha256(payload).hexdigest(), **kwargs,
        }

    def test_feed_to_install_update_and_remove(self):
        data = pack({**MANIFEST, "minimum_keytune_version": "2.6.0"})
        updated = pack({**MANIFEST, "minimum_keytune_version": "2.6.0", "version": "1.1.0"})
        android_only = self.metadata(data, id="android-only", platforms=["android"])
        catalog = json.dumps({"schema_version": 1, "plugins": [self.metadata(data), android_only]}).encode()
        with tempfile.TemporaryDirectory() as tmp, patch.object(marketplace, "_read", side_effect=[catalog, data, updated]):
            store = Path(tmp) / "portable"
            entry, = marketplace.fetch_portable_catalog()
            self.assertTrue(marketplace.plugin_matches(entry, "source example"))
            self.assertFalse(marketplace.plugin_matches(entry, "another source"))
            review = marketplace.download_for_review(entry)
            self.assertFalse(store.exists())
            installed = marketplace.install_reviewed(review, store)
            self.assertEqual(list_inactive(store, keytune_version="2.6.0"), [installed])
            next_entry = MarketplaceEntry.from_dict(self.metadata(updated, version="1.1.0"))
            update = marketplace.download_for_review(next_entry)
            with self.assertRaises(PackageError):
                marketplace.install_reviewed(update, store)
            new = marketplace.install_reviewed(update, store, replace_sha256=installed.sha256)
            self.assertTrue(remove_inactive(store, new.manifest.id, approved_sha256=new.sha256))
            self.assertEqual(list_inactive(store, keytune_version="2.6.0"), [])

    def test_rejects_unofficial_package_hosts_and_unpinned_raw_paths(self):
        for url in (ARCHIVE.replace("/" + "a" * 40 + "/", "/main/"),
                    ARCHIVE + "?another=1", ARCHIVE.replace("Ed-Fe", "someone"),
                    ARCHIVE.replace("/packages/", "/packages/../"),
                    ARCHIVE.replace("https:", "http:"), ARCHIVE.replace("raw.githubusercontent.com", "user@raw.githubusercontent.com"),
                    "https://release-assets.githubusercontent.com/random.ktplugin",
                    "https://example.com/a.ktplugin", "https://github.com/Ed-Fe/keytune-plugins/releases/download/v1/%2e%2e.ktplugin"):
            with self.subTest(url=url), patch.object(marketplace, "_read") as read:
                with self.assertRaises(MarketplaceError):
                    marketplace.download_for_review(MarketplaceEntry.from_dict(self.metadata(b"", download_url=url)))
                read.assert_not_called()
        self.assertTrue(marketplace._download_url_allowed("https://release-assets.githubusercontent.com/random?secret=x", redirected=True))

    def test_declares_unsupported_versions_before_download(self):
        entry = MarketplaceEntry.from_dict(self.metadata(b"", api_version="99.0"))
        with patch.object(marketplace, "_read") as read:
            self.assertIsNotNone(marketplace.portable_compatibility(entry))
            with self.assertRaises(MarketplaceError):
                marketplace.download_for_review(entry)
            read.assert_not_called()

    def test_bad_checksum_never_reaches_install_confirmation(self):
        entry = MarketplaceEntry.from_dict(self.metadata(b"wrong"))
        with patch.object(marketplace, "_read", return_value=b"payload"), self.assertRaisesRegex(PackageError, "checksum mismatch"):
            marketplace.download_for_review(entry)

    def test_catalog_rejects_duplicate_fields(self):
        with patch.object(marketplace, "_read", return_value=b'{"schema_version":1,"plugins":[],"plugins":[]}'):
            with self.assertRaises(MarketplaceError):
                marketplace.fetch_portable_catalog()


if __name__ == "__main__":
    unittest.main()
