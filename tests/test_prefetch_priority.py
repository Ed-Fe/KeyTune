"""A busca antecipada da próxima faixa não disputa o processador com a faixa atual."""

from __future__ import annotations

import pathlib
import subprocess
import sys
import threading
import unittest
from unittest.mock import patch

SRC_ROOT = pathlib.Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music import stream_cache, yt_dlp_runtime
from player.youtube_music.youtubejs_runtime import stream_resolution_context


def _popen_flags(channel):
    seen = {}

    def popen(*_args, **kwargs):
        seen["flags"] = kwargs.get("creationflags", 0)
        raise OSError("não abre de verdade no teste")

    with patch.object(yt_dlp_runtime, "find_yt_dlp_executable_path", return_value="C:/fake/yt-dlp.exe"), patch.object(
        yt_dlp_runtime.subprocess, "Popen", side_effect=popen
    ), stream_resolution_context(channel=channel):
        try:
            yt_dlp_runtime.extract_info("https://music.youtube.com/watch?v=abc123DEF45")
        except Exception:
            pass
    return seen.get("flags")


class YtDlpPriorityTests(unittest.TestCase):
    @unittest.skipUnless(hasattr(subprocess, "BELOW_NORMAL_PRIORITY_CLASS"), "prioridade só no Windows")
    def test_prefetch_runs_ytdlp_below_normal_priority(self):
        below_normal = subprocess.BELOW_NORMAL_PRIORITY_CLASS
        self.assertTrue(_popen_flags("prefetch") & below_normal)
        self.assertFalse(_popen_flags("playback") & below_normal)


class PrefetchWaitTests(unittest.TestCase):
    def test_prefetch_starts_only_after_the_current_track_has_its_link(self):
        manager = stream_cache.YouTubeMusicStreamCache()
        order = []
        resolving, release, done = threading.Event(), threading.Event(), threading.Event()

        def playback():
            with stream_resolution_context(channel="playback"):
                resolving.set()
                release.wait(5)
                order.append("faixa atual")

        def resolve_next(_path):
            order.append("próxima")
            done.set()
            raise RuntimeError("sem cache no teste")

        thread = threading.Thread(target=playback)
        thread.start()
        resolving.wait(5)
        manager.prefetch_stream_url("https://music.youtube.com/watch?v=abc123DEF45", resolve_fn=resolve_next)
        self.assertFalse(done.wait(0.2))
        release.set()
        self.assertTrue(done.wait(5))
        thread.join(5)
        self.assertEqual(order, ["faixa atual", "próxima"])


if __name__ == "__main__":
    unittest.main()
