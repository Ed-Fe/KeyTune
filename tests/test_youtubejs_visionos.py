"""O pedido como visionOS (lib/visionos.mjs), rodando no Node de verdade, sem rede."""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
MODULE = (PROJECT_ROOT / "src" / "player" / "youtube_music" / "youtubejs" / "lib" / "visionos.mjs").as_uri()


def run_node(body):
    script = f"const v = await import({json.dumps(MODULE)});\n{body}"
    completed = subprocess.run(
        [shutil.which("node"), "--input-type=module", "-e", script],
        cwd=PROJECT_ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=20,
    )
    if completed.returncode != 0:
        raise AssertionError(completed.stderr)
    return json.loads(completed.stdout.strip().splitlines()[-1])


@unittest.skipUnless(shutil.which("node"), "precisa do Node.js")
class VisionosRequestTests(unittest.TestCase):
    def test_the_request_looks_like_ytdlps_visionos_client(self):
        sent = run_node(
            """
            let call;
            const fakeFetch = async (url, options) => { call = { url, options }; return { ok: true, json: async () => ({}) }; };
            await v.requestVisionosPlayer("abc123DEF45", { fetchFunction: fakeFetch, session: async () => "VISITANTE" });
            const body = JSON.parse(call.options.body);
            console.log(JSON.stringify({ url: call.url, headers: call.options.headers, body }));
            """
        )
        self.assertTrue(sent["url"].startswith("https://www.youtube.com/youtubei/v1/player"))
        self.assertEqual(sent["headers"]["x-youtube-client-name"], "101")
        self.assertEqual(sent["headers"]["x-goog-visitor-id"], "VISITANTE")
        client = sent["body"]["context"]["client"]
        self.assertEqual(client["clientName"], "VISIONOS")
        self.assertEqual(client["visitorData"], "VISITANTE")
        self.assertEqual(sent["headers"]["user-agent"], client["userAgent"])
        self.assertEqual(sent["body"]["videoId"], "abc123DEF45")

    def test_an_http_error_is_a_failure(self):
        result = run_node(
            """
            const fakeFetch = async () => ({ ok: false, status: 429 });
            try { await v.requestVisionosPlayer("abc123DEF45", { fetchFunction: fakeFetch, session: async () => "V" }); console.log(JSON.stringify("ok")); }
            catch (error) { console.log(JSON.stringify(error.message)); }
            """
        )
        self.assertEqual(result, "HTTP 429")

    def test_the_answer_is_read_like_a_youtubejs_video_info(self):
        info = run_node(
            """
            console.log(JSON.stringify(v.asVideoInfo({
              videoDetails: { title: "Faixa", author: "Artista", isLive: true },
              playabilityStatus: { status: "LOGIN_REQUIRED", reason: "Sign in to confirm you’re not a bot" },
            })));
            """
        )
        self.assertEqual(info["basic_info"]["title"], "Faixa")
        self.assertTrue(info["basic_info"]["is_live"])
        self.assertFalse(info["basic_info"]["is_upcoming"])
        self.assertEqual(info["playability_status"]["status"], "LOGIN_REQUIRED")

    def test_the_best_audio_with_a_ready_url_is_picked(self):
        audio = run_node(
            """
            console.log(JSON.stringify(v.pickVisionosAudio({ streamingData: { adaptiveFormats: [
              { mimeType: 'audio/mp4; codecs="mp4a.40.2"', bitrate: 130000, url: "https://g/140", contentLength: "100" },
              { mimeType: 'audio/webm; codecs="opus"', bitrate: 160000, url: "https://g/251", contentLength: "200" },
              { mimeType: 'audio/webm; codecs="opus"', bitrate: 999999, signatureCipher: "s=cifrado" },
              { mimeType: 'video/mp4; codecs="avc1"', bitrate: 2000000, url: "https://g/video" },
            ] } })));
            """
        )
        self.assertEqual(audio, {"url": "https://g/251", "contentLength": 200, "contentType": "audio/webm"})

    def test_no_audio_with_a_ready_url_gives_nothing(self):
        audio = run_node(
            """
            console.log(JSON.stringify(v.pickVisionosAudio({ streamingData: { adaptiveFormats: [
              { mimeType: "audio/webm", bitrate: 1, signatureCipher: "s=x" },
            ] } })));
            """
        )
        self.assertIsNone(audio)

    def test_the_visitor_session_is_reused_renewed_and_not_kept_after_a_failure(self):
        result = run_node(
            """
            v.forgetVisitorSession();
            let created = 0;
            const create = async () => `sessao-${++created}`;
            const first = await v.visitorData({ create });
            const again = await v.visitorData({ create });
            const renewed = await v.visitorData({ create, renew: true });
            let clock = Date.now();
            const expired = await v.visitorData({ create, now: () => clock + 7 * 60 * 60 * 1000 });
            v.forgetVisitorSession();
            const failing = async () => { throw new Error("sem rede"); };
            let failed = "";
            try { await v.visitorData({ create: failing }); } catch (error) { failed = error.message; }
            await new Promise((resolve) => setTimeout(resolve, 0));
            const afterFailure = await v.visitorData({ create });
            console.log(JSON.stringify({ first, again, renewed, expired, failed, afterFailure }));
            """
        )
        self.assertEqual(result["first"], "sessao-1")
        self.assertEqual(result["again"], "sessao-1")
        self.assertEqual(result["renewed"], "sessao-2")
        self.assertEqual(result["expired"], "sessao-3")
        self.assertEqual(result["failed"], "sem rede")
        self.assertEqual(result["afterFailure"], "sessao-4")


if __name__ == "__main__":
    unittest.main()
