"""Release planning and the assets required to treat a platform as published."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import alpha_platforms as plan


def release(tag, assets, *, draft=False, ready=True):
    return dict(tag_name=tag, prerelease=True, draft=draft, assets=[
        dict(name=name, size=1234, state="uploaded" if ready else "new")
        for name in assets
    ])


class AlphaPlatformsTests(unittest.TestCase):
    def test_selects_platforms_and_skips_repository_only_changes(self):
        cases = [
            ({"android/app/src/main/res/values/strings.xml"}, False, (False, True)),
            ({"src/player/playback/service.py"}, False, (True, False)),
            ({"src/player/constants.py"}, False, (True, False)),
            ({"src/player/constants.py"}, True, (True, True)),
            ({"locale/pt_BR/LC_MESSAGES/keytune.po"}, False, (True, False)),
            ({"locale/es/LC_MESSAGES/keytune.po", "android/app/src/main/res/values-es/strings.xml"},
             False, (True, True)),
            ({"docs/credits.en.md"}, False, (True, True)),
            ({"docs/plugins.md"}, False, (True, False)),
            ({"docs/releases.md", "tests/test_alpha_platforms.py"}, False, (False, False)),
        ]
        for paths, version_changed, expected in cases:
            with self.subTest(paths=paths):
                actual = plan.indicators(paths, version_changed=version_changed)
                self.assertEqual((actual["windows"], actual["android"]), expected)

    def test_android_release_job_changes_do_not_rebuild_windows(self):
        workflow = (
            "name: Release\njobs:\n  build-release:\n    runs-on: windows-latest\n"
            "  build-android:\n    runs-on: ubuntu-latest\n    steps:\n      - run: ./gradlew build\n"
            "  publish-release:\n    steps:\n      - run: publish\n"
        )
        changed = workflow.replace("./gradlew build", "./gradlew assembleRelease")
        self.assertTrue(plan.android_only_workflow_change(workflow, changed))
        paths = {plan.RELEASE_WORKFLOW, plan.ALPHA_PLANNER}
        self.assertEqual(plan.indicators(paths, version_changed=False, android_only_workflow=True),
                         {"windows": False, "android": True})
        self.assertEqual(plan.indicators(paths, version_changed=False),
                         {"windows": True, "android": True})
        self.assertEqual(plan.indicators({plan.ALPHA_PLANNER}, version_changed=False),
                         {"windows": False, "android": False})
        for other in (
            changed.replace("windows-latest", "windows-2025"),
            changed.replace("run: publish", "run: publish-and-sign"),
            changed.replace("name: Release", "name: Alpha"),
            changed.replace("build-android:", "build-app:"),
        ):
            self.assertFalse(plan.android_only_workflow_change(workflow, other))

    def test_windows_release_job_changes_do_not_rebuild_android(self):
        workflow = (
            "name: Release\njobs:\n  plan-release:\n    runs-on: ubuntu-latest\n"
            "  build-release:\n    runs-on: windows-latest\n    steps:\n      - run: build\n"
            "  build-android:\n    runs-on: ubuntu-latest\n    steps:\n      - run: gradle\n"
            "  publish-release:\n    steps:\n      - run: publish\n"
        )
        changed = workflow.replace("run: build", "run: build-and-package")
        self.assertTrue(plan.windows_only_workflow_change(workflow, changed))
        self.assertFalse(plan.android_only_workflow_change(workflow, changed))
        self.assertEqual(plan.indicators({plan.RELEASE_WORKFLOW}, version_changed=False,
                                        windows_only_workflow=True),
                         {"windows": True, "android": False})
        self.assertEqual(plan.indicators({"runtime/portable_plugins/windows/launcher.c"},
                                        version_changed=False),
                         {"windows": True, "android": False})
        for other in (
            changed.replace("run: gradle", "run: new-gradle"),
            changed.replace("run: publish", "run: publish-and-sign"),
            changed.replace("build-release:", "build-app:"),
        ):
            self.assertFalse(plan.windows_only_workflow_change(workflow, other))

    def test_uses_latest_complete_alpha_for_each_platform(self):
        releases = [
            release("v2.7.0-alpha.99", plan.ASSETS["android"], draft=True),
            release("v2.7.0-alpha.98", plan.ASSETS["windows"], ready=False),
            release("v2.7.0-alpha.97", {"KeyTune-Android.apk"}),
            release("v2.7.0-alpha.96", plan.ASSETS["android"]),
            release("v2.7.0-alpha.95", plan.ASSETS["windows"] | plan.ASSETS["android"]),
        ]
        self.assertEqual(plan.published_bases(releases), {
            "windows": "v2.7.0-alpha.95", "android": "v2.7.0-alpha.96",
        })

    def test_windows_releases_past_android_build_are_not_an_android_baseline(self):
        releases = [release("v2.7.0-alpha.40", plan.ASSETS["windows"])]
        self.assertNotIn("android", plan.published_bases(releases))
        self.assertTrue(plan.platform_changed("android", None, "head"))

    def test_pending_platform_changes_are_evaluated_since_its_last_publish(self):
        def git(*args):
            if args[0] == "rev-parse":
                return "last-windows\n" if "alpha.1" in args[2] else "last-android\n"
            if args[0] == "diff":
                return "src/main.py\0" if "last-windows" in args else "README.md\0"
            self.fail(f"unexpected git args: {args}")
        with patch.object(plan, "git", side_effect=git), patch.object(plan.subprocess, "run") as ancestor:
            ancestor.return_value.returncode = 1
            self.assertTrue(plan.platform_changed("windows", "v2.7.0-alpha.1", "head"))
            self.assertFalse(plan.platform_changed("android", "v2.7.0-alpha.2", "head"))

    def test_older_retry_does_not_replace_a_newer_release(self):
        with patch.object(plan, "git", return_value="published\n"), patch.object(plan.subprocess, "run") as ancestor:
            ancestor.return_value.returncode = 0
            self.assertFalse(plan.platform_changed("windows", "v2.7.0-alpha.1", "older"))


if __name__ == "__main__":
    unittest.main()
