from __future__ import annotations

import pathlib
import sys
import tempfile
import unittest
from subprocess import CompletedProcess
import threading
from unittest.mock import Mock, patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

import player.youtube_music.yt_dlp_runtime as yt_dlp_runtime


class YouTubeMusicYtDlpRuntimeTests(unittest.TestCase):
    def test_find_all_available_javascript_runtimes_filters_unsupported_versions(self):
        version_outputs = {
            "C:/runtime/deno": "deno 2.3.1\nv8 13.0",
            "C:/runtime/node": "v22.1.0",
            "C:/runtime/qjs": "QuickJS version 2025-04-26",
            "C:/runtime/bun": "1.3.15",
        }

        with patch(
            "player.youtube_music.yt_dlp_runtime._find_javascript_runtime_executable",
            side_effect=lambda executable_name: f"C:/runtime/{executable_name}",
        ), patch(
            "player.youtube_music.yt_dlp_runtime._get_executable_version_output",
            side_effect=lambda executable_path, _args: version_outputs[executable_path],
        ):
            discovered = yt_dlp_runtime.find_all_available_javascript_runtimes()
            incompatible = yt_dlp_runtime.find_incompatible_javascript_runtimes()

        self.assertEqual(
            discovered,
            {
                "deno": "C:/runtime/deno",
                "node": "C:/runtime/node",
                "quickjs": "C:/runtime/qjs",
            },
        )
        self.assertEqual(incompatible, {"bun": "1.3.15"})

    def test_inspect_javascript_runtimes_rejects_outdated_versions(self):
        version_outputs = {
            "C:/runtime/deno": "deno 2.2.9",
            "C:/runtime/node": "v20.19.4",
            "C:/runtime/qjs": "QuickJS version 2023-12-08",
            "C:/runtime/bun": "1.2.10",
        }

        with patch(
            "player.youtube_music.yt_dlp_runtime._find_javascript_runtime_executable",
            side_effect=lambda executable_name: f"C:/runtime/{executable_name}",
        ), patch(
            "player.youtube_music.yt_dlp_runtime._get_executable_version_output",
            side_effect=lambda executable_path, _args: version_outputs[executable_path],
        ):
            runtime_infos = yt_dlp_runtime.inspect_javascript_runtimes()

        self.assertTrue(runtime_infos)
        self.assertTrue(all(not runtime_info.supported for runtime_info in runtime_infos))

    def test_inspect_javascript_runtimes_accepts_quickjs_ng(self):
        with patch(
            "player.youtube_music.yt_dlp_runtime._find_javascript_runtime_executable",
            side_effect=lambda executable_name: "C:/runtime/qjs" if executable_name == "qjs" else "",
        ), patch(
            "player.youtube_music.yt_dlp_runtime._get_executable_version_output",
            return_value="QuickJS-ng version 0.10.1",
        ):
            runtime_infos = yt_dlp_runtime.inspect_javascript_runtimes()

        self.assertEqual(len(runtime_infos), 1)
        self.assertEqual(runtime_infos[0].runtime_name, "quickjs")
        self.assertTrue(runtime_infos[0].supported)

    def test_find_javascript_runtime_executable_checks_yt_dlp_directory(self):
        with tempfile.TemporaryDirectory() as temporary_dir:
            runtime_dir = pathlib.Path(temporary_dir)
            yt_dlp_path = runtime_dir / yt_dlp_runtime.YTDLP_EXECUTABLE_NAME
            runtime_path = runtime_dir / (
                "node.exe" if sys.platform.startswith("win") else "node"
            )
            yt_dlp_path.touch()
            runtime_path.touch()

            with patch("player.youtube_music.yt_dlp_runtime.shutil.which", return_value=None), patch(
                "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
                return_value=yt_dlp_path,
            ), patch(
                "player.optional_resources.get_optional_resource_dir",
                return_value=runtime_dir / "managed-node-not-installed",
            ):
                discovered_path = yt_dlp_runtime._find_javascript_runtime_executable("node")
                self.assertEqual(pathlib.Path(discovered_path), runtime_path.resolve())

    def test_download_media_uses_managed_runtime_and_returns_safe_paths(self):
        with tempfile.TemporaryDirectory() as temporary_dir:
            destination = pathlib.Path(temporary_dir) / "downloads"
            executable = pathlib.Path(temporary_dir) / yt_dlp_runtime.YTDLP_EXECUTABLE_NAME
            executable.touch()

            def run(command, **_kwargs):
                downloaded = destination / "video.mp4"
                downloaded.parent.mkdir(parents=True, exist_ok=True)
                downloaded.write_bytes(b"video")
                self.assertIn("--ignore-config", command)
                self.assertIn("--no-playlist", command)
                self.assertIn("best[ext=mp4]/best", command)
                self.assertEqual(command[-1], "https://youtu.be/example")
                return CompletedProcess(command, 0, stdout=str(downloaded), stderr="")

            with patch(
                "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
                return_value=executable,
            ), patch("player.youtube_music.yt_dlp_runtime.subprocess.run", side_effect=run):
                result = yt_dlp_runtime.download_media(
                    "https://youtu.be/example",
                    destination_directory=str(destination),
                )
                expected_path = str((destination / "video.mp4").resolve())

        self.assertEqual(result, [expected_path])

    def test_download_media_rejects_paths_in_filename_template(self):
        with tempfile.TemporaryDirectory() as temporary_dir, patch(
            "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
            return_value=pathlib.Path(temporary_dir) / "yt-dlp",
        ):
            with self.assertRaises(RuntimeError):
                yt_dlp_runtime.download_media(
                    "https://youtu.be/example",
                    destination_directory=temporary_dir,
                    filename_template="../escape.%(ext)s",
                )

    def test_extract_info_aborts_and_kills_process_when_request_superseded(self):
        from player.youtube_music.youtubejs_runtime import (
            PlaybackRequestSupersededError,
            stream_resolution_context,
        )

        with tempfile.TemporaryDirectory() as temporary_dir:
            executable = pathlib.Path(temporary_dir) / yt_dlp_runtime.YTDLP_EXECUTABLE_NAME
            executable.touch()
            release_comm = threading.Event()
            cancelled = False

            process = Mock()
            process.poll.return_value = None
            process.kill.side_effect = lambda: release_comm.set()
            process.wait.return_value = -9

            def blocked_communicate():
                release_comm.wait(timeout=3)
                return "", ""

            process.communicate.side_effect = blocked_communicate

            def cancel_soon():
                nonlocal cancelled
                cancelled = True

            timer = threading.Timer(0.05, cancel_soon)
            timer.start()
            try:
                with patch(
                    "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
                    return_value=executable,
                ), patch("player.youtube_music.yt_dlp_runtime.subprocess.Popen", return_value=process):
                    with stream_resolution_context(channel="playback", is_cancelled=lambda: cancelled):
                        with self.assertRaises(PlaybackRequestSupersededError):
                            yt_dlp_runtime.extract_info("https://music.youtube.com/watch?v=abc123DEF45")
            finally:
                timer.cancel()
                release_comm.set()

            process.kill.assert_called_once()

    def test_extract_info_raises_a_typed_timeout_in_any_language(self):
        from player import i18n

        self.addCleanup(i18n.setup_translation, "pt_BR")
        self.assertEqual(i18n.setup_translation("en"), "en")
        with tempfile.TemporaryDirectory() as temporary_dir:
            executable = pathlib.Path(temporary_dir) / yt_dlp_runtime.YTDLP_EXECUTABLE_NAME
            executable.touch()
            released = threading.Event()
            process = Mock()
            process.poll.return_value = None
            process.kill.side_effect = released.set
            process.wait.return_value = -9
            process.communicate.side_effect = lambda: (released.wait(timeout=3), ("", ""))[1]
            clock = iter([0.0] + [1000.0] * 50)
            try:
                with patch(
                    "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
                    return_value=executable,
                ), patch("player.youtube_music.yt_dlp_runtime.subprocess.Popen", return_value=process), patch(
                    "player.youtube_music.yt_dlp_runtime.time.monotonic", side_effect=lambda: next(clock)
                ):
                    with self.assertRaises(yt_dlp_runtime.YtDlpTimeoutError) as raised:
                        yt_dlp_runtime.extract_info("https://music.youtube.com/watch?v=abc123DEF45")
            finally:
                released.set()

        self.assertIn("took too long", str(raised.exception))
        # Quem já tratava o tempo esgotado como RuntimeError continua tratando.
        self.assertIsInstance(raised.exception, RuntimeError)
        self.assertIsInstance(raised.exception, TimeoutError)
        process.kill.assert_called()

    def test_extract_info_skips_spawning_process_if_already_cancelled(self):
        from player.youtube_music.youtubejs_runtime import (
            PlaybackRequestSupersededError,
            stream_resolution_context,
        )

        with tempfile.TemporaryDirectory() as temporary_dir:
            executable = pathlib.Path(temporary_dir) / yt_dlp_runtime.YTDLP_EXECUTABLE_NAME
            executable.touch()
            with patch(
                "player.youtube_music.yt_dlp_runtime.find_yt_dlp_executable_path",
                return_value=executable,
            ), patch("player.youtube_music.yt_dlp_runtime.subprocess.Popen") as popen_mock:
                with stream_resolution_context(channel="playback", is_cancelled=lambda: True):
                    with self.assertRaises(PlaybackRequestSupersededError):
                        yt_dlp_runtime.extract_info("https://music.youtube.com/watch?v=abc123DEF45")

            popen_mock.assert_not_called()


class YtDlpForcedUpdateTests(unittest.TestCase):
    def _run_forced_update(self, installed_version, release_version):
        release = yt_dlp_runtime.YtDlpReleaseInfo(
            version=release_version,
            executable_url="https://example.invalid/yt-dlp.exe",
            checksum_url="https://example.invalid/SHA2-256SUMS",
        )
        with tempfile.TemporaryDirectory() as temporary_dir:
            target_dir = pathlib.Path(temporary_dir)
            target_path = target_dir / "yt-dlp.exe"
            target_path.write_bytes(b"old")
            with patch.object(yt_dlp_runtime, "get_managed_yt_dlp_dir", return_value=target_dir), patch.object(
                yt_dlp_runtime, "get_managed_yt_dlp_executable_path", return_value=target_path
            ), patch.object(yt_dlp_runtime, "_fetch_latest_release", return_value=release), patch.object(
                yt_dlp_runtime, "get_yt_dlp_version", return_value=installed_version
            ), patch.object(
                yt_dlp_runtime, "_download_binary_file", side_effect=RuntimeError("download")
            ) as download:
                try:
                    result = yt_dlp_runtime.install_or_update_yt_dlp_executable(force=True)
                except RuntimeError:
                    result = None
                return result, download.called

    def test_forced_update_skips_download_when_already_latest(self):
        result, downloaded = self._run_forced_update("2026.10.10.232412", "2026.10.10.232412")
        self.assertEqual(result, "2026.10.10.232412")
        self.assertFalse(downloaded)

    def test_forced_update_downloads_when_release_is_newer(self):
        _result, downloaded = self._run_forced_update("2026.10.10", "2026.11.20")
        self.assertTrue(downloaded)

    def test_version_comparison_ignores_channel_prefix(self):
        self.assertTrue(yt_dlp_runtime._same_yt_dlp_version("2026.10.10", "v2026.10.10"))
        self.assertTrue(yt_dlp_runtime._same_yt_dlp_version("2026.10.10.1", "nightly@2026.10.10.1"))
        self.assertFalse(yt_dlp_runtime._same_yt_dlp_version("", "2026.10.10"))


if __name__ == "__main__":
    unittest.main()
