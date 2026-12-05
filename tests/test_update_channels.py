"""Canais de atualização: comparação de versões, escolha da release e número da alfa.

``update/channels.py`` e ``scripts/alpha_release.py`` são carregados pelo caminho
do arquivo, sem passar por ``player.update`` (que precisa do wxPython).
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import tempfile
import unittest
from unittest.mock import patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


channels = _load("keytune_test_update_channels", SRC_ROOT / "player" / "update" / "channels.py")
alpha_release = _load("keytune_test_alpha_release", PROJECT_ROOT / "scripts" / "alpha_release.py")

try:
    from player.update import service
except ModuleNotFoundError:  # wxPython ausente (ambiente sem UI)
    service = None


def _release(tag, *, prerelease=False, draft=False, assets=("KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256")):
    return {
        "tag_name": tag,
        "name": f"KeyTune {tag}",
        "prerelease": prerelease,
        "draft": draft,
        "html_url": f"https://example.invalid/{tag}",
        "body": f"Notas {tag}",
        "assets": [
            {"name": name, "browser_download_url": f"https://example.invalid/{tag}/{name}", "size": 10}
            for name in assets
        ],
    }


class NormalizeVersionTests(unittest.TestCase):
    def test_strips_prefix_and_keeps_prerelease(self):
        self.assertEqual(channels.normalize_version("v2.7.0-alpha.3"), "2.7.0-alpha.3")
        self.assertEqual(channels.normalize_version("v2.6.0"), "2.6.0")
        self.assertEqual(channels.normalize_version(" V2.6 "), "2.6")

    def test_ignores_text_around_and_build_metadata(self):
        self.assertEqual(channels.normalize_version("KeyTune 2.6.0"), "2.6.0")
        self.assertEqual(channels.normalize_version("2.7.0-alpha.3+abc123"), "2.7.0-alpha.3")

    def test_service_normalize_matches(self):
        if service is None:
            self.skipTest("requer wxPython")
        self.assertEqual(service.normalize_version("v2.7.0-alpha.3"), "2.7.0-alpha.3")


class CompareVersionsTests(unittest.TestCase):
    def assertOrdered(self, *versions):
        for older, newer in zip(versions, versions[1:]):
            with self.subTest(older=older, newer=newer):
                self.assertTrue(channels.is_newer_version(newer, older))
                self.assertFalse(channels.is_newer_version(older, newer))

    def test_stable_versions_compare_numerically(self):
        self.assertOrdered("2.5.0", "2.6.0", "2.9.0", "2.10.0", "10.0.0")

    def test_alpha_comes_before_stable_of_the_same_number(self):
        self.assertOrdered("2.6.0", "2.7.0-alpha.1", "2.7.0-alpha.2", "2.7.0")

    def test_alpha_counter_is_numeric(self):
        self.assertOrdered("2.7.0-alpha.9", "2.7.0-alpha.10", "2.7.0-alpha.100")

    def test_alpha_after_a_stable_patch_bump_is_newer_than_the_stable(self):
        self.assertOrdered("2.6.0", "2.6.1-alpha.1", "2.6.1")

    def test_semver_prerelease_precedence(self):
        self.assertOrdered("1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0")

    def test_trailing_zeros_and_prefix_do_not_matter(self):
        self.assertEqual(channels.compare_versions("2.6", "v2.6.0"), 0)
        self.assertFalse(channels.is_newer_version("2.6.0", "2.6"))

    def test_same_alpha_is_not_newer(self):
        self.assertFalse(channels.is_newer_version("v2.7.0-alpha.4", "2.7.0-alpha.4"))

    def test_garbage_is_oldest(self):
        self.assertTrue(channels.is_newer_version("0.0.1", "sem versão"))

    def test_is_prerelease_version(self):
        self.assertTrue(channels.is_prerelease_version("v2.7.0-alpha.3"))
        self.assertFalse(channels.is_prerelease_version("2.7.0"))

    def test_service_uses_the_same_rules(self):
        if service is None:
            self.skipTest("requer wxPython")
        self.assertTrue(service.is_newer_version("2.7.0", "2.7.0-alpha.9"))
        self.assertFalse(service.is_newer_version("2.7.0-alpha.9", "2.7.0"))


class PickReleaseTests(unittest.TestCase):
    def setUp(self):
        self.releases = [
            _release("v2.7.0-alpha.5", prerelease=True),
            _release("v2.6.0"),
            _release("v2.7.0-alpha.4", prerelease=True),
            _release("v2.5.0"),
        ]

    def test_stable_never_picks_a_prerelease(self):
        picked = channels.pick_release(self.releases, channels.STABLE)
        self.assertEqual(picked["tag_name"], "v2.6.0")

    def test_stable_ignores_an_alpha_tag_not_marked_as_prerelease(self):
        releases = [_release("v2.7.0-alpha.6", prerelease=False), _release("v2.6.0")]
        self.assertEqual(channels.pick_release(releases, channels.STABLE)["tag_name"], "v2.6.0")

    def test_alpha_picks_the_newest_alpha(self):
        self.assertEqual(channels.pick_release(self.releases, channels.ALPHA)["tag_name"], "v2.7.0-alpha.5")

    def test_alpha_picks_a_newer_stable(self):
        releases = [_release("v2.7.0"), *self.releases]
        self.assertEqual(channels.pick_release(releases, channels.ALPHA)["tag_name"], "v2.7.0")

    def test_order_of_the_list_does_not_matter(self):
        self.assertEqual(
            channels.pick_release(list(reversed(self.releases)), channels.ALPHA)["tag_name"], "v2.7.0-alpha.5"
        )

    def test_drafts_are_skipped(self):
        releases = [_release("v2.8.0", draft=True), *self.releases]
        self.assertEqual(channels.pick_release(releases, channels.STABLE)["tag_name"], "v2.6.0")
        self.assertEqual(channels.pick_release(releases, channels.ALPHA)["tag_name"], "v2.7.0-alpha.5")

    def test_releases_without_the_needed_files_are_skipped(self):
        releases = [_release("v2.7.0-alpha.6", prerelease=True, assets=("notes.md",)), *self.releases]
        picked = channels.pick_release(
            releases,
            channels.ALPHA,
            has_required_assets=lambda payload: any(
                asset["name"] == "KeyTune-Setup.exe" for asset in payload["assets"]
            ),
        )
        self.assertEqual(picked["tag_name"], "v2.7.0-alpha.5")

    def test_unknown_channel_falls_back_to_stable(self):
        self.assertEqual(channels.normalize_channel("nightly"), channels.STABLE)
        self.assertEqual(channels.normalize_channel(" Alpha "), channels.ALPHA)
        self.assertEqual(channels.pick_release(self.releases, "nightly")["tag_name"], "v2.6.0")

    def test_nothing_to_pick(self):
        self.assertIsNone(channels.pick_release([], channels.ALPHA))
        self.assertIsNone(channels.pick_release([_release("v2.7.0-alpha.1", prerelease=True)], channels.STABLE))

    def test_channel_ids_match_the_app_constants(self):
        from player import constants

        self.assertEqual(constants.UPDATE_CHANNEL_STABLE, channels.STABLE)
        self.assertEqual(constants.UPDATE_CHANNEL_ALPHA, channels.ALPHA)
        self.assertEqual(tuple(constants.UPDATE_CHANNELS), channels.CHANNELS)
        self.assertEqual(constants.DEFAULT_UPDATE_CHANNEL, channels.STABLE)


class AlphaVersionTests(unittest.TestCase):
    def test_base_above_the_newest_stable_is_kept(self):
        self.assertEqual(channels.alpha_version("2.7.0", ["v2.6.0", "v2.5.0"], 12), "2.7.0-alpha.12")

    def test_base_already_released_moves_past_the_newest_stable(self):
        self.assertEqual(channels.alpha_version("2.6.0", ["v2.6.0", "v2.5.0"], 3), "2.6.1-alpha.3")

    def test_base_below_the_newest_stable_moves_past_it(self):
        self.assertEqual(channels.alpha_version("2.5.0", ["v2.6.0"], 3), "2.6.1-alpha.3")

    def test_short_stable_tag_is_padded(self):
        self.assertEqual(channels.alpha_version("2.6", ["v2.6"], 1), "2.6.1-alpha.1")

    def test_alpha_tags_do_not_count_as_stable(self):
        self.assertEqual(
            channels.alpha_version("2.7.0", ["v2.6.0", "v2.7.0-alpha.4", "v2.8.0-alpha.1"], 5), "2.7.0-alpha.5"
        )

    def test_other_tags_are_ignored(self):
        self.assertEqual(channels.alpha_version("2.7.0", ["latest", "", "v2.6.0"], 2), "2.7.0-alpha.2")

    def test_without_tags_uses_the_code_version(self):
        self.assertEqual(channels.alpha_version("2.7.0", [], 1), "2.7.0-alpha.1")

    def test_alpha_is_always_newer_than_every_stable(self):
        stable_tags = ["v2.4.0", "v2.5.0", "v2.6.0"]
        for app_version in ("2.4.0", "2.6.0", "2.7.0"):
            version = channels.alpha_version(app_version, stable_tags, 1)
            for tag in stable_tags:
                with self.subTest(app_version=app_version, tag=tag):
                    self.assertTrue(channels.is_newer_version(version, tag))

    def test_later_builds_are_newer(self):
        first = channels.alpha_version("2.7.0", ["v2.6.0"], 41)
        second = channels.alpha_version("2.7.0", ["v2.6.0"], 42)
        self.assertTrue(channels.is_newer_version(second, first))

    def test_build_number_must_be_positive(self):
        with self.assertRaises(ValueError):
            channels.alpha_version("2.7.0", [], 0)

    def test_numeric_version(self):
        self.assertEqual(channels.numeric_version("2.7.0-alpha.12"), "2.7.0.12")
        self.assertEqual(channels.numeric_version("2.7"), "2.7.0.0")
        # Cada campo do VersionInfo do Windows vai até 65535.
        self.assertEqual(channels.numeric_version("2.7.0-alpha.70000"), "2.7.0.65535")


class AlphaReleaseScriptTests(unittest.TestCase):
    def test_reads_and_replaces_app_version(self):
        text = 'from .i18n import _\n\nAPP_TITLE = "KeyTune"\nAPP_VERSION = "2.6.0"\nAPP_LICENSE = "MIT"\n'
        self.assertEqual(alpha_release.read_app_version(text), "2.6.0")
        replaced = alpha_release.replace_app_version(text, "2.6.1-alpha.3")
        self.assertIn('APP_VERSION = "2.6.1-alpha.3"\n', replaced)
        self.assertIn('APP_LICENSE = "MIT"', replaced)
        self.assertEqual(alpha_release.read_app_version(replaced), "2.6.1-alpha.3")

    def test_reads_the_real_constants_file(self):
        from player import constants

        text = alpha_release.CONSTANTS_PATH.read_text(encoding="utf-8")
        self.assertEqual(alpha_release.read_app_version(text), constants.APP_VERSION)

    def test_parses_ls_remote_output(self):
        output = (
            "9becb45ebc428680e729bde75882d758594de496\trefs/tags/v2.2.0\n"
            "4a066dbb5c3e558c1c121c708e83754bfa25f7f2\trefs/tags/v2.6.0\n"
            "\n"
        )
        self.assertEqual(alpha_release.parse_ls_remote_tags(output), ["v2.2.0", "v2.6.0"])

    def test_notes_in_three_languages_with_the_header(self):
        with tempfile.TemporaryDirectory() as directory:
            changelog_dir = pathlib.Path(directory)
            (changelog_dir / "unreleased.md").write_text("## [Não lançado]\n\n- Coisa nova.\n", encoding="utf-8")
            (changelog_dir / "unreleased.en.md").write_text("## [Unreleased]\n\n- New thing.\n", encoding="utf-8")
            notes = alpha_release.build_notes("2.6.1-alpha.3", "0123456789abcdef", changelog_dir)

        self.assertTrue(notes[""].startswith("Versão alfa 2.6.1-alpha.3, de testes, gerada do commit 0123456."))
        self.assertIn("- Coisa nova.", notes[""])
        self.assertTrue(notes["en"].startswith("Alpha build 2.6.1-alpha.3"))
        self.assertIn("- New thing.", notes["en"])
        # Sem o arquivo em espanhol, fica só o aviso.
        self.assertEqual(notes["es"].strip(), alpha_release.NOTES_HEADERS["es"].format(version="2.6.1-alpha.3", commit="0123456"))

    def test_notes_command_writes_android_notes_beside_windows_notes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            windows_dir = root / "windows"
            android_dir = root / "android"
            output_dir = root / "out"
            windows_dir.mkdir()
            android_dir.mkdir()
            (windows_dir / "unreleased.md").write_text("- Do Windows.\n", encoding="utf-8")
            (android_dir / "unreleased.md").write_text("- Do celular.\n", encoding="utf-8")
            (android_dir / "unreleased.en.md").write_text("- From the phone.\n", encoding="utf-8")
            with patch.object(alpha_release, "CHANGELOG_DIR", windows_dir), patch.object(
                alpha_release, "ANDROID_CHANGELOG_DIR", android_dir
            ):
                alpha_release.main(["notes", "--version", "2.6.1-alpha.3", "--output-dir", str(output_dir)])
            written = sorted(path.name for path in output_dir.iterdir())
            body = (output_dir / "release-body.md").read_text(encoding="utf-8")
            android = (output_dir / "release-notes.android.md").read_text(encoding="utf-8")
            android_en = (output_dir / "release-notes.android.en.md").read_text(encoding="utf-8")

        self.assertEqual(
            written,
            [
                "release-body.md",
                "release-notes.android.en.md",
                "release-notes.android.md",
                "release-notes.en.md",
                "release-notes.es.md",
            ],
        )
        self.assertIn("- Do Windows.", body)
        self.assertNotIn("celular", body)
        self.assertIn("- Do celular.", android)
        self.assertIn("- From the phone.", android_en)

    def test_version_command_writes_github_outputs(self):
        with tempfile.TemporaryDirectory() as directory:
            output_path = pathlib.Path(directory) / "outputs.txt"
            with patch("builtins.print"):
                alpha_release.main(
                    ["version", "--build-number", "7", "--tag", "v2.6.0", "--github-output", str(output_path)]
                )
            outputs = dict(line.split("=", 1) for line in output_path.read_text(encoding="utf-8").splitlines())

        from player import constants

        expected = channels.alpha_version(constants.APP_VERSION, ["v2.6.0"], 7)
        self.assertEqual(
            outputs,
            {"channel": "alpha", "version": expected, "tag": f"v{expected}", "numeric": channels.numeric_version(expected)},
        )


@unittest.skipIf(service is None, "requer wxPython")
class CheckForUpdateChannelTests(unittest.TestCase):
    def setUp(self):
        patcher = patch.object(service, "_in_portable_mode", return_value=False)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.release_list = [
            _release("v2.7.0-alpha.5", prerelease=True),
            _release("v2.6.0"),
        ]

    def test_stable_channel_reads_only_the_latest_release(self):
        with patch.object(service, "APP_VERSION", "2.5.0"), patch.object(
            service, "_fetch_json", return_value=_release("v2.6.0")
        ) as fetch_json, patch.object(service, "_fetch_json_list") as fetch_list:
            update = service.check_for_update(service.CHANNEL_STABLE)
        self.assertEqual(update.latest_version, "2.6.0")
        self.assertFalse(update.prerelease)
        self.assertTrue(fetch_json.call_args.args[0].endswith("/releases/latest"))
        fetch_list.assert_not_called()

    def test_stable_channel_does_not_offer_a_mislabelled_alpha(self):
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json", return_value=_release("v2.7.0-alpha.1")
        ):
            self.assertIsNone(service.check_for_update(service.CHANNEL_STABLE))

    def test_alpha_channel_offers_the_newest_alpha(self):
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json_list", return_value=self.release_list
        ) as fetch_list:
            update = service.check_for_update(service.CHANNEL_ALPHA)
        self.assertEqual(update.latest_version, "2.7.0-alpha.5")
        self.assertTrue(update.prerelease)
        self.assertEqual(update.archive_name, "KeyTune-Setup.exe")
        self.assertIn("/releases?per_page=", fetch_list.call_args.args[0])

    def test_alpha_channel_offers_a_newer_stable_to_an_alpha_build(self):
        releases = [_release("v2.7.0"), *self.release_list]
        with patch.object(service, "APP_VERSION", "2.7.0-alpha.5"), patch.object(
            service, "_fetch_json_list", return_value=releases
        ):
            update = service.check_for_update(service.CHANNEL_ALPHA)
        self.assertEqual(update.latest_version, "2.7.0")
        self.assertFalse(update.prerelease)

    def test_alpha_build_on_stable_channel_is_not_offered_an_older_stable(self):
        with patch.object(service, "APP_VERSION", "2.7.0-alpha.5"), patch.object(
            service, "_fetch_json", return_value=_release("v2.6.0")
        ):
            self.assertIsNone(service.check_for_update(service.CHANNEL_STABLE))

    def test_alpha_without_the_installer_is_skipped(self):
        releases = [_release("v2.7.0-alpha.6", prerelease=True, assets=("release-notes.en.md",)), *self.release_list]
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json_list", return_value=releases
        ):
            self.assertEqual(service.check_for_update(service.CHANNEL_ALPHA).latest_version, "2.7.0-alpha.5")

    def test_alpha_whose_checksum_is_not_uploaded_yet_is_skipped(self):
        # O GitHub mostra a release antes de terminar de enviar os arquivos.
        releases = [_release("v2.7.0-alpha.6", prerelease=True, assets=("KeyTune-Setup.exe",)), *self.release_list]
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json_list", return_value=releases
        ):
            self.assertEqual(service.check_for_update(service.CHANNEL_ALPHA).latest_version, "2.7.0-alpha.5")

    def test_alpha_skips_android_pages_until_it_finds_a_windows_release(self):
        android = _release("v2.7.0-alpha.50", prerelease=True, assets=(
            "KeyTune-Android.apk", "KeyTune-Android.apk.sha256",
        ))
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json_list",
            side_effect=[[android] * service._ALPHA_RELEASES_PAGE_SIZE, self.release_list],
        ) as fetch:
            self.assertEqual(service.check_for_update(service.CHANNEL_ALPHA).latest_version, "2.7.0-alpha.5")
        self.assertTrue(fetch.call_args_list[1].args[0].endswith("&page=2"))

    def test_alpha_with_android_hash_but_no_windows_hash_is_skipped(self):
        partial = _release("v2.7.0-alpha.9", prerelease=True, assets=(
            "KeyTune-Setup.exe", "KeyTune-Android.apk", "KeyTune-Android.apk.sha256",
        ))
        with patch.object(service, "APP_VERSION", "2.6.0"), patch.object(
            service, "_fetch_json_list", return_value=[partial, *self.release_list]
        ):
            self.assertEqual(service.check_for_update(service.CHANNEL_ALPHA).latest_version, "2.7.0-alpha.5")

    def test_default_channel_is_stable(self):
        with patch.object(service, "APP_VERSION", "2.5.0"), patch.object(
            service, "_fetch_json", return_value=_release("v2.6.0")
        ), patch.object(service, "_fetch_json_list") as fetch_list:
            self.assertEqual(service.check_for_update().latest_version, "2.6.0")
        fetch_list.assert_not_called()

    def test_pending_update_to_an_alpha_is_compared_with_prerelease(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        with patch("player.session.get_app_storage_dir", return_value=directory.name):
            with patch.object(service, "APP_VERSION", "2.7.0-alpha.4"):
                service.record_pending_update("v2.7.0-alpha.5")
                failed = service.take_failed_update()
            self.assertEqual(failed.target_version, "2.7.0-alpha.5")
            with patch.object(service, "APP_VERSION", "2.7.0-alpha.5"):
                service.record_pending_update("v2.7.0-alpha.5")
                self.assertIsNone(service.take_failed_update())


if __name__ == "__main__":
    unittest.main()
