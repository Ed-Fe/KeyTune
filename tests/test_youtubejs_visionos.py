"""O pedido como visionOS (lib/visionos.mjs) e a ordem das tentativas
(playback/attempts.mjs), rodando no Node de verdade, sem rede."""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
YOUTUBEJS_DIR = PROJECT_ROOT / "src" / "player" / "youtube_music" / "youtubejs"
MODULE = (YOUTUBEJS_DIR / "lib" / "visionos.mjs").as_uri()
ATTEMPTS_MODULE = (YOUTUBEJS_DIR / "playback" / "attempts.mjs").as_uri()


def run_node(body, module=MODULE):
    script = f"const v = await import({json.dumps(module)});\n{body}"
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

    def test_an_http_error_carries_its_status(self):
        result = run_node(
            """
            const fakeFetch = async () => ({ ok: false, status: 400 });
            try { await v.requestVisionosPlayer("abc123DEF45", { fetchFunction: fakeFetch, session: async () => "V" }); }
            catch (error) { console.log(JSON.stringify(error.httpStatus)); }
            """
        )
        self.assertEqual(result, 400)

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


def run_attempts(body):
    """Roda *body* com o attempts.mjs em ``v``; ``outcome(promessa)`` resume o resultado."""
    prelude = """
    const outcome = async (promise) => {
      try { const found = await promise; return { stream: found.stream }; }
      catch (error) { return { reason: error.reason || "", message: error.message }; }
    };
    const status = (value) => ({ basic_info: {}, playability_status: { status: value, reason: "" } });
    const httpError = (code) => Object.assign(new Error(`HTTP ${code}`), { httpStatus: code });
    """
    return run_node(prelude + body, module=ATTEMPTS_MODULE)


@unittest.skipUnless(shutil.which("node"), "precisa do Node.js")
class ResolveAttemptsTests(unittest.TestCase):
    def test_visionos_plays_without_opening_the_youtubejs_client(self):
        result = run_attempts(
            """
            let opened = 0;
            const found = await outcome(v.firstStream("abc123DEF45", {
              visionos: async () => ({ info: {}, stream: "visionos" }),
              openClient: async () => { opened += 1; return {}; },
              otherClients: async () => null,
            }));
            console.log(JSON.stringify({ ...found, opened }));
            """
        )
        self.assertEqual(result, {"stream": "visionos", "opened": 0})

    def test_the_client_is_opened_only_after_visionos_and_its_failure_goes_to_ytdlp(self):
        result = run_attempts(
            """
            const order = [];
            const found = await outcome(v.firstStream("abc123DEF45", {
              visionos: async (_id, log) => { order.push("visionos"); log.fail("visionOS: sem tamanho"); return null; },
              openClient: async () => { order.push("client"); throw new TypeError("fetch failed"); },
              otherClients: async () => { order.push("others"); return null; },
            }));
            console.log(JSON.stringify({ ...found, order }));
            """
        )
        self.assertEqual(result["order"], ["visionos", "client"])
        self.assertEqual(result["reason"], "unavailable")
        self.assertIn("fetch failed", result["message"])

    def test_a_visionos_refusal_goes_to_ytdlp_when_no_client_plays(self):
        result = run_attempts(
            """
            const results = {};
            const others = (log) => { log.sawPlayable(); log.fail("MWEB: sem formato de áudio"); return null; };
            results.http = await outcome(v.firstStream("abc123DEF45", {
              visionos: async () => { throw httpError(400); },
              openClient: async () => ({}),
              otherClients: async (_client, _id, log) => others(log),
            }));
            results.status = await outcome(v.firstStream("abc123DEF45", {
              visionos: async (_id, log) => { log.fail("visionOS: sem resposta", { refused: v.statusVerdict(status("")) === "refused" }); return null; },
              openClient: async () => ({}),
              otherClients: async (_client, _id, log) => others(log),
            }));
            console.log(JSON.stringify(results));
            """
        )
        self.assertEqual(result["http"]["reason"], "blocked")
        self.assertIn("HTTP 400", result["http"]["message"])
        self.assertEqual(result["status"]["reason"], "blocked")

    def test_a_removed_or_private_video_still_fails_fast(self):
        result = run_attempts(
            """
            const results = {};
            for (const value of ["ERROR", "UNPLAYABLE", "LOGIN_REQUIRED"]) {
              results[value] = await outcome(v.firstStream("abc123DEF45", {
                visionos: async () => { throw httpError(400); },
                openClient: async () => ({}),
                otherClients: async (_client, _id, log) => {
                  log.fail(`MWEB: ${value}`, { videoError: v.statusVerdict(status(value)) === "video" });
                  return null;
                },
              }));
            }
            results.fromVisionos = await outcome(v.firstStream("abc123DEF45", {
              visionos: async (_id, log) => { log.fail("visionOS: ERROR", { videoError: true }); return null; },
              openClient: async () => { throw new Error("fetch failed"); },
              otherClients: async () => null,
            }));
            console.log(JSON.stringify(results));
            """
        )
        for value in ("ERROR", "UNPLAYABLE", "LOGIN_REQUIRED", "fromVisionos"):
            with self.subTest(value=value):
                self.assertEqual(result[value]["reason"], "")

    def test_a_status_one_client_cannot_play_is_not_the_videos_fault_when_another_got_it(self):
        result = run_attempts(
            """
            console.log(JSON.stringify(await outcome(v.firstStream("abc123DEF45", {
              visionos: async () => { throw httpError(400); },
              openClient: async () => ({}),
              otherClients: async (_client, _id, log) => {
                log.sawPlayable();
                log.fail("MWEB: sem formato de áudio");
                log.fail("ANDROID_VR: UNPLAYABLE", { videoError: true });
                return null;
              },
            }))));
            """
        )
        self.assertEqual(result["reason"], "blocked")

    def test_a_plain_failure_without_a_refusal_still_fails_fast(self):
        result = run_attempts(
            """
            console.log(JSON.stringify(await outcome(v.firstStream("abc123DEF45", {
              visionos: async () => { throw new Error("The operation was aborted due to timeout"); },
              openClient: async () => ({}),
              otherClients: async (_client, _id, log) => { log.fail("MWEB: sem formato de áudio"); return null; },
            }))));
            """
        )
        self.assertEqual(result["reason"], "")

    def test_live_and_age_end_the_attempts_at_once(self):
        result = run_attempts(
            """
            let opened = false;
            const found = await outcome(v.firstStream("abc123DEF45", {
              visionos: async () => { throw v.fallbackError("live", "ao vivo"); },
              openClient: async () => { opened = true; return {}; },
              otherClients: async () => null,
            }));
            console.log(JSON.stringify({ ...found, opened }));
            """
        )
        self.assertEqual(result["reason"], "live")
        self.assertFalse(result["opened"])

    def test_status_verdicts(self):
        result = run_attempts(
            """
            const values = ["OK", "ERROR", "UNPLAYABLE", "LOGIN_REQUIRED", "", "SOMETHING_NEW"];
            console.log(JSON.stringify(Object.fromEntries(values.map((value) => [value, v.statusVerdict(status(value))]))));
            """
        )
        self.assertEqual(
            result,
            {
                "OK": "ok",
                "ERROR": "video",
                "UNPLAYABLE": "video",
                "LOGIN_REQUIRED": "video",
                "": "refused",
                "SOMETHING_NEW": "refused",
            },
        )


if __name__ == "__main__":
    unittest.main()
