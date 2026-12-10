from __future__ import annotations

import pathlib
from subprocess import CompletedProcess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music import youtubejs_runtime
from test_youtubejs_worker import FakeProcess


class YouTubeJSRuntimeTests(unittest.TestCase):
    def test_managed_node_is_refreshed_only_when_resource_is_outdated(self):
        node_dir = pathlib.Path("C:/keytune/resources/node")
        for installed in (True, False):
            with self.subTest(installed=installed), patch.object(
                youtubejs_runtime, "get_optional_resource_dir", return_value=node_dir,
            ), patch.object(
                youtubejs_runtime, "find_all_available_javascript_runtimes", return_value={"node": str(node_dir / "node.exe")},
            ), patch.object(
                youtubejs_runtime, "optional_resource_installed", return_value=installed,
            ), patch.object(youtubejs_runtime, "youtubejs_dependency_versions", return_value={}), patch.object(
                youtubejs_runtime, "install_optional_resource",
            ) as install:
                youtubejs_runtime.install_nodejs_dependency(force=True)
                self.assertEqual(install.call_count, 0 if installed else 1)

    def setUp(self):
        youtubejs_runtime._stop_worker()
        self.addCleanup(youtubejs_runtime._stop_worker)

    @patch("player.youtube_music.youtubejs_runtime._request_worker")
    def test_resolve_stream_parses_direct_audio_result(self, request_worker):
        request_worker.return_value = {
            "stream_url": "https://example.googlevideo.com/audio.m4a",
            "title": "Faixa",
            "artist": "Artista",
        }

        result = youtubejs_runtime.resolve_stream(
            "https://www.youtube.com/watch?v=abc123DEF45",
            cookie_header="SID=abc",
            user_agent="Teste/1.0",
        )

        self.assertEqual(result.stream_url, "https://example.googlevideo.com/audio.m4a")
        self.assertEqual(result.display_title, "Faixa")
        self.assertEqual(result.display_artist, "Artista")
        request = request_worker.call_args.args[0]
        self.assertEqual(request["cookie"], "SID=abc")

    @patch("player.youtube_music.youtubejs_runtime.os.path.isdir", return_value=True)
    @patch("player.youtube_music.youtubejs_runtime.os.path.isfile", return_value=True)
    @patch(
        "player.youtube_music.youtubejs_runtime.find_all_available_javascript_runtimes",
        return_value={"node": "C:/Program Files/nodejs/node.exe"},
    )
    @patch("player.youtube_music.youtubejs_runtime.subprocess.Popen")
    def test_worker_process_is_reused(self, start_process, _find_runtimes, _is_file, _is_dir):
        process = FakeProcess(lambda request, respond: respond({"stream_url": "https://example.com/audio"}))
        start_process.return_value = process

        first = youtubejs_runtime._request_worker({"media_url": "primeira"})
        second = youtubejs_runtime._request_worker({"media_url": "segunda"})

        self.assertEqual(first["stream_url"], "https://example.com/audio")
        self.assertEqual(second["stream_url"], "https://example.com/audio")
        start_process.assert_called_once()
        self.assertIs(start_process.call_args.kwargs["stderr"], youtubejs_runtime.subprocess.STDOUT)
        self.assertTrue(start_process.call_args.args[0][1].endswith("resolve.mjs"))

    def test_validate_dependencies_checks_script_and_package_import(self):
        with tempfile.TemporaryDirectory() as temporary:
            resolver_dir = pathlib.Path(temporary)
            package_dir = resolver_dir / "node_modules" / "youtubei.js"
            (resolver_dir / "lib").mkdir()
            for name in ("resolve.mjs", "actions.mjs", "lib/text.mjs"):
                (resolver_dir / name).write_text("export {};", encoding="utf-8")
            package_dir.mkdir(parents=True)
            (package_dir / "ignored.mjs").write_text("syntax error", encoding="utf-8")
            with patch.object(
                youtubejs_runtime,
                "find_all_available_javascript_runtimes",
                return_value={"node": "C:/Node/node.exe"},
            ), patch.object(
                youtubejs_runtime,
                "_youtubejs_resolver_dir",
                return_value=resolver_dir,
            ), patch.object(
                youtubejs_runtime,
                "_youtubejs_package_dir",
                return_value=package_dir,
            ), patch.object(
                youtubejs_runtime.subprocess,
                "run",
                side_effect=lambda command, **_kwargs: CompletedProcess(command, 0, "", ""),
            ) as run:
                youtubejs_runtime.validate_youtubejs_dependencies()

        commands = [call.args[0] for call in run.call_args_list]
        checked = [pathlib.Path(command[-1]).name for command in commands if "--check" in command]
        self.assertEqual(checked, ["actions.mjs", "text.mjs", "resolve.mjs"])
        import_check = commands[-1][-1]
        self.assertIn("await import('youtubei.js')", import_check)
        self.assertIn("await import('googlevideo/sabr-stream')", import_check)
        self.assertIn("await import('googlevideo/utils')", import_check)

    @patch("player.youtube_music.youtubejs_runtime.os.path.isfile", return_value=True)
    @patch("player.youtube_music.youtubejs_runtime.os.path.isdir", return_value=False)
    @patch("player.youtube_music.youtubejs_runtime._youtubejs_cache_dir", return_value="C:/tmp/youtubejs")
    @patch(
        "player.youtube_music.youtubejs_runtime.find_all_available_javascript_runtimes",
        return_value={"node": "C:/Program Files/nodejs/node.exe"},
    )
    def test_resolve_stream_reports_missing_package(self, _find_runtimes, _cache_dir, _is_dir, _is_file):
        with self.assertRaisesRegex(RuntimeError, "não está instalado"):
            youtubejs_runtime.resolve_stream("https://www.youtube.com/watch?v=abc123DEF45")

    def test_node_resource_is_downloaded_only_when_no_compatible_node_exists(self):
        with patch.object(
            youtubejs_runtime,
            "find_all_available_javascript_runtimes",
            return_value={},
        ), patch.object(youtubejs_runtime, "install_optional_resource") as install_resource:
            youtubejs_runtime.install_nodejs_dependency()

        install_resource.assert_called_once_with("node", progress_callback=None)

    def test_system_node_is_reused_without_downloading_portable_node(self):
        with patch.object(
            youtubejs_runtime,
            "find_all_available_javascript_runtimes",
            return_value={"node": "C:/Program Files/nodejs/node.exe"},
        ), patch.object(youtubejs_runtime, "install_optional_resource") as install_resource:
            youtubejs_runtime.install_nodejs_dependency()

        install_resource.assert_not_called()

    @patch("player.youtube_music.youtubejs_runtime.os.path.isdir", return_value=True)
    @patch("player.youtube_music.youtubejs_runtime.os.path.isfile", return_value=True)
    @patch(
        "player.youtube_music.youtubejs_runtime.find_all_available_javascript_runtimes",
        return_value={"node": "C:/Program Files/nodejs/node.exe"},
    )
    @patch("player.youtube_music.youtubejs_runtime.subprocess.Popen")
    def test_prefetch_channel_does_not_block_playback_channel(self, start_process, _find_runtimes, _is_file, _is_dir):
        import threading

        prefetch_entered = threading.Event()
        release_prefetch = threading.Event()

        def handle(request, respond):
            if request.get("media_url") == "p":
                prefetch_entered.set()
                release_prefetch.wait(timeout=3)
                respond({"stream_url": "https://example.com/prefetch"})
                return
            respond({"stream_url": "https://example.com/playback"})

        start_process.return_value = FakeProcess(handle)
        prefetch_result = {}

        def run_prefetch():
            with youtubejs_runtime.stream_resolution_context(channel="prefetch"):
                prefetch_result["data"] = youtubejs_runtime._request_worker({"media_url": "p"})

        prefetch_thread = threading.Thread(target=run_prefetch, daemon=True)
        prefetch_thread.start()
        self.assertTrue(prefetch_entered.wait(timeout=2))

        with youtubejs_runtime.stream_resolution_context(channel="playback"):
            playback_result = youtubejs_runtime._request_worker({"media_url": "m"})

        self.assertEqual(playback_result["stream_url"], "https://example.com/playback")
        release_prefetch.set()
        prefetch_thread.join(timeout=2)
        self.assertEqual(prefetch_result["data"]["stream_url"], "https://example.com/prefetch")

    @patch("player.youtube_music.youtubejs_runtime.os.path.isdir", return_value=True)
    @patch("player.youtube_music.youtubejs_runtime.os.path.isfile", return_value=True)
    @patch(
        "player.youtube_music.youtubejs_runtime.find_all_available_javascript_runtimes",
        return_value={"node": "C:/Program Files/nodejs/node.exe"},
    )
    @patch("player.youtube_music.youtubejs_runtime.subprocess.Popen")
    def test_cancelled_request_aborts_without_killing_shared_worker(self, start_process, _find_runtimes, _is_file, _is_dir):
        import threading

        release_slow = threading.Event()

        def handle(request, respond):
            if request.get("media_url") == "slow":
                release_slow.wait(timeout=3)
            respond({"stream_url": f"https://example.com/{request.get('media_url')}"})

        process = FakeProcess(handle)
        start_process.return_value = process
        cancelled = False

        def cancel_soon():
            nonlocal cancelled
            cancelled = True

        timer = threading.Timer(0.05, cancel_soon)
        timer.start()
        try:
            with youtubejs_runtime.stream_resolution_context(
                channel="playback",
                is_cancelled=lambda: cancelled,
            ):
                with self.assertRaises(youtubejs_runtime.PlaybackRequestSupersededError):
                    youtubejs_runtime._request_worker({"media_url": "slow"})
        finally:
            timer.cancel()
            release_slow.set()

        self.assertIsNone(process.poll())
        start_process.assert_called_once()


if __name__ == "__main__":
    unittest.main()
