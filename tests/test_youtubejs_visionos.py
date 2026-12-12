"""O pedido como visionOS (lib/visionos.mjs), a ordem das tentativas
(playback/attempts.mjs) e cada cliente tentado (playback/client_attempts.mjs),
rodando no Node de verdade, sem rede."""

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
CLIENT_ATTEMPTS_MODULE = (YOUTUBEJS_DIR / "playback" / "client_attempts.mjs").as_uri()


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
      try { const found = await promise; return { stream: found.stream, live: found.live }; }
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

    def test_network_failures(self):
        result = run_attempts(
            """
            const cases = {
              fetchFailed: new TypeError("fetch failed", { cause: Object.assign(new Error("read ECONNRESET"), { code: "ECONNRESET" }) }),
              bareFetchFailed: new TypeError("fetch failed"),
              dns: Object.assign(new Error("getaddrinfo ENOTFOUND www.youtube.com"), { code: "ENOTFOUND" }),
              abortTimeout: new DOMException("The operation was aborted due to timeout", "TimeoutError"),
              connectTimeout: new TypeError("fetch failed", { cause: Object.assign(new Error("Connect Timeout Error"), { code: "UND_ERR_CONNECT_TIMEOUT" }) }),
              http: httpError(400),
              noFormat: new Error("sem formato de áudio"),
              timeoutWords: new Error("The operation was aborted due to timeout"),
              otherTypeError: new TypeError("Cannot read properties of undefined"),
            };
            console.log(JSON.stringify(Object.fromEntries(Object.entries(cases).map(([name, error]) => [name, v.networkFailure(error)]))));
            """
        )
        self.assertEqual(
            result,
            {
                "fetchFailed": "connection",
                "bareFetchFailed": "connection",
                "dns": "connection",
                "abortTimeout": "timeout",
                "connectTimeout": "timeout",
                "http": "",
                "noFormat": "",
                # Só as palavras não bastam: o erro tem de ser de rede de verdade.
                "timeoutWords": "",
                "otherTypeError": "",
            },
        )


def run_client_attempts(body):
    """Roda *body* com o attempts.mjs em ``v`` e o client_attempts.mjs em ``c``.

    ``resolveWith({ player, clients, openFails, probes })`` roda o ``firstStream`` com as
    tentativas de verdade: *player* é a lista de respostas (ou erros) do pedido do
    visionOS, *clients* dá a resposta (ou o erro) de cada cliente do YouTube.js.
    """
    prelude = f"""
    const c = await import({json.dumps(CLIENT_ATTEMPTS_MODULE)});
    """ + """
    const outcome = async (promise) => {
      try { const found = await promise; return { stream: found.stream, live: found.live }; }
      catch (error) { return { reason: error.reason || "", message: error.message }; }
    };
    const httpError = (code) => Object.assign(new Error(`HTTP ${code}`), { httpStatus: code });
    const fetchFailed = () => new TypeError("fetch failed", { cause: Object.assign(new Error("read ECONNRESET"), { code: "ECONNRESET" }) });
    const timedOut = () => new DOMException("The operation was aborted due to timeout", "TimeoutError");
    const goodProbes = { measuredLength: async () => 1000, playsThrough: async () => true };
    // Respostas cruas do visionOS.
    const visionosAudio = { playabilityStatus: { status: "OK" }, streamingData: { adaptiveFormats: [
      { mimeType: 'audio/webm; codecs="opus"', bitrate: 160000, url: "https://g/visionos", contentLength: "1000" },
    ] } };
    const visionosCipherOnly = { playabilityStatus: { status: "OK" }, streamingData: { adaptiveFormats: [
      { mimeType: 'audio/webm; codecs="opus"', bitrate: 160000, signatureCipher: "s=cifrado" },
    ] } };
    const visionosStatus = (value, reason = "") => ({ playabilityStatus: { status: value, reason } });
    // Respostas no formato do YouTube.js, para os outros clientes.
    const clientStatus = (value) => ({ basic_info: {}, playability_status: { status: value, reason: "" } });
    const clientNoAudio = () => ({ ...clientStatus("OK"), streaming_data: { adaptive_formats: [] } });
    const clientAudio = (url) => ({ ...clientStatus("OK"), streaming_data: { adaptive_formats: [
      { has_audio: true, has_video: false, mime_type: "audio/mp4", bitrate: 1, content_length: "1000", decipher: async () => url },
    ] } });
    // O manifesto mestre de uma live, como o YouTube manda: vídeo sem som e áudio em grupos.
    const MASTER = [
      "#EXTM3U",
      '#EXT-X-MEDIA:URI="https://m/itag/233/index.m3u8",TYPE=AUDIO,GROUP-ID="233",NAME="Default"',
      '#EXT-X-MEDIA:URI="https://m/itag/234/index.m3u8",TYPE=AUDIO,GROUP-ID="234",NAME="Default"',
      '#EXT-X-STREAM-INF:BANDWIDTH=290288,CODECS="avc1.42C00B,mp4a.40.5",RESOLUTION=256x144,AUDIO="233"',
      "https://m/itag/269/index.m3u8",
      '#EXT-X-STREAM-INF:BANDWIDTH=1209862,CODECS="avc1.4D401E,mp4a.40.2",RESOLUTION=640x360,AUDIO="234"',
      "https://m/itag/230/index.m3u8",
    ].join("\\n");
    const visionosLive = {
      playabilityStatus: { status: "OK" },
      videoDetails: { isLive: true, title: "Jornal", author: "Canal" },
      streamingData: { hlsManifestUrl: "https://m/master.m3u8", adaptiveFormats: [] },
    };
    const calls = { player: [], clients: [], opened: 0, sabr: 0, manifests: 0 };
    const answer = async (value) => { if (value instanceof Error || value instanceof DOMException) throw value; return value; };
    async function resolveWith({
      player = [], clients = {}, openFails = null, probes = goodProbes, sabr = null, manifest = MASTER, preferVideo = false,
    }) {
      const fetchManifest = async () => { calls.manifests += 1; return answer(manifest); };
      let asked = 0;
      const requestPlayer = async (id, options = {}) => { calls.player.push(options.renew ? "renew" : "first"); return answer(player[asked++]); };
      const innertube = {
        session: { player: {} },
        getBasicInfo: async (id, { client }) => { calls.clients.push(client); return answer(clients[client]); },
      };
      const prepareSabr = async () => { calls.sabr += 1; return answer(sabr); };
      return outcome(v.firstStream("abc123DEF45", {
        visionos: (id, log) => c.visionosAttempt(id, log, { requestPlayer, probes, fetchManifest, preferVideo }),
        openClient: async () => { calls.opened += 1; if (openFails) throw openFails; return innertube; },
        otherClients: (client, id, log) => c.otherClients(client, id, log, { prepareSabr, probes }),
      }));
    }
    """
    return run_node(prelude + body, module=ATTEMPTS_MODULE)


@unittest.skipUnless(shutil.which("node"), "precisa do Node.js")
class ClientAttemptsTests(unittest.TestCase):
    """As tentativas de verdade, com o pedido do player e os clientes de mentira."""

    def test_visionos_with_a_ready_audio_url_plays_without_opening_the_client(self):
        result = run_client_attempts(
            """
            const found = await resolveWith({ player: [visionosAudio] });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["stream"]["url"], "https://g/visionos")
        self.assertEqual(result["calls"]["opened"], 0)

    def test_a_bot_check_renews_the_visitor_session_once(self):
        result = run_client_attempts(
            """
            const bot = visionosStatus("LOGIN_REQUIRED", "Sign in to confirm you’re not a bot");
            const found = await resolveWith({ player: [bot, visionosAudio] });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["calls"]["player"], ["first", "renew"])
        self.assertEqual(result["stream"]["url"], "https://g/visionos")

    def test_visionos_ok_without_a_ready_audio_url_is_a_refusal(self):
        # O vídeo abriu, mas o visionOS não trouxe áudio com URL pronta, e nenhum outro
        # cliente tocou: o YouTube recusou o cliente, e o yt-dlp tenta.
        result = run_client_attempts(
            """
            console.log(JSON.stringify(await resolveWith({
              player: [visionosCipherOnly],
              clients: { MWEB: clientNoAudio(), ANDROID_VR: clientNoAudio() },
            })));
            """
        )
        self.assertEqual(result["reason"], "blocked")
        self.assertIn("sem áudio com URL pronta", result["message"])

    def test_visionos_with_an_empty_status_is_a_refusal(self):
        result = run_client_attempts(
            """
            console.log(JSON.stringify(await resolveWith({
              player: [visionosStatus("")],
              clients: { MWEB: clientNoAudio(), ANDROID_VR: clientNoAudio() },
            })));
            """
        )
        self.assertEqual(result["reason"], "blocked")

    def test_a_video_status_from_visionos_fails_fast_when_the_client_does_not_open(self):
        result = run_client_attempts(
            """
            console.log(JSON.stringify(await resolveWith({ player: [visionosStatus("ERROR")], openFails: fetchFailed() })));
            """
        )
        self.assertEqual(result["reason"], "")

    def test_a_video_status_from_the_other_clients_fails_fast_after_a_visionos_refusal(self):
        result = run_client_attempts(
            """
            const results = {};
            for (const value of ["ERROR", "UNPLAYABLE", "LOGIN_REQUIRED"]) {
              results[value] = await resolveWith({
                player: [httpError(400)],
                clients: { MWEB: clientStatus(value), ANDROID_VR: clientStatus(value) },
              });
            }
            console.log(JSON.stringify(results));
            """
        )
        for value in ("ERROR", "UNPLAYABLE", "LOGIN_REQUIRED"):
            with self.subTest(value=value):
                self.assertEqual(result[value]["reason"], "")
                self.assertIn(f"MWEB: {value}", result[value]["message"])

    def test_a_client_that_got_the_video_as_playable_clears_another_clients_video_status(self):
        result = run_client_attempts(
            """
            console.log(JSON.stringify(await resolveWith({
              player: [visionosStatus("")],
              clients: { MWEB: clientNoAudio(), ANDROID_VR: clientStatus("UNPLAYABLE") },
            })));
            """
        )
        self.assertEqual(result["reason"], "blocked")

    def test_the_other_clients_play_when_visionos_does_not(self):
        result = run_client_attempts(
            """
            const found = await resolveWith({
              player: [visionosStatus("")],
              clients: { MWEB: clientNoAudio(), ANDROID_VR: clientAudio("https://g/android") },
            });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["stream"]["url"], "https://g/android")
        self.assertEqual(result["calls"]["clients"], ["MWEB", "ANDROID_VR"])

    def test_mweb_sabr_is_prepared_by_the_given_function(self):
        result = run_client_attempts(
            """
            const sabrInfo = { ...clientStatus("OK"), streaming_data: { server_abr_streaming_url: "https://g/sabr", adaptive_formats: [] } };
            const found = await resolveWith({ player: [visionosStatus("")], clients: { MWEB: sabrInfo }, sabr: { url: "sabr" } });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["stream"], {"url": "sabr"})
        self.assertEqual(result["calls"]["sabr"], 1)

    def test_a_live_plays_its_best_audio_playlist_without_opening_the_client(self):
        result = run_client_attempts(
            """
            const found = await resolveWith({ player: [visionosLive] });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["live"]["url"], "https://m/itag/234/index.m3u8")
        self.assertEqual(result["calls"]["opened"], 0)

    def test_a_live_with_video_plays_the_master_manifest(self):
        result = run_client_attempts(
            """
            const found = await resolveWith({ player: [visionosLive], preferVideo: true });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["live"]["url"], "https://m/master.m3u8")
        self.assertEqual(result["calls"]["manifests"], 0)

    def test_a_live_whose_manifest_fails_still_plays_the_master(self):
        result = run_client_attempts(
            """
            console.log(JSON.stringify(await resolveWith({ player: [visionosLive], manifest: fetchFailed() })));
            """
        )
        self.assertEqual(result["live"]["url"], "https://m/master.m3u8")

    def test_a_live_without_a_manifest_or_not_yet_started_goes_to_ytdlp(self):
        result = run_client_attempts(
            """
            const noManifest = { ...visionosLive, streamingData: { adaptiveFormats: [] } };
            const upcoming = { ...visionosLive, videoDetails: { isLive: true, isUpcoming: true } };
            const dvr = { ...visionosLive, videoDetails: { isLive: true, isPostLiveDvr: true } };
            const results = {};
            for (const [name, player] of Object.entries({ noManifest, upcoming, dvr })) {
              results[name] = await resolveWith({ player: [player] });
            }
            console.log(JSON.stringify(results));
            """
        )
        for name in ("noManifest", "upcoming", "dvr"):
            with self.subTest(name):
                self.assertEqual(result[name]["reason"], "live")

    def test_a_live_seen_by_another_client_ends_the_attempts(self):
        result = run_client_attempts(
            """
            const live = { basic_info: { is_live: true }, playability_status: { status: "OK" } };
            const found = await resolveWith({ player: [visionosStatus("")], clients: { MWEB: live } });
            console.log(JSON.stringify({ ...found, calls }));
            """
        )
        self.assertEqual(result["reason"], "live")
        self.assertEqual(result["calls"]["clients"], ["MWEB"])

    def test_only_network_failures_go_to_ytdlp_with_a_network_reason(self):
        result = run_client_attempts(
            """
            const results = {};
            results.connection = await resolveWith({
              player: [fetchFailed()],
              clients: { MWEB: fetchFailed(), ANDROID_VR: timedOut() },
            });
            results.timeout = await resolveWith({
              player: [timedOut()],
              clients: { MWEB: timedOut(), ANDROID_VR: timedOut() },
            });
            // O visionOS respondeu, mas a sondagem do arquivo caiu na rede.
            const failingFetch = async () => { throw timedOut(); };
            results.probe = await resolveWith({
              player: [{ ...visionosAudio, streamingData: { adaptiveFormats: [{ ...visionosAudio.streamingData.adaptiveFormats[0], contentLength: "0" }] } }],
              clients: { MWEB: timedOut(), ANDROID_VR: timedOut() },
              probes: c.probesWith(failingFetch),
            });
            console.log(JSON.stringify(results));
            """
        )
        self.assertEqual(result["connection"]["reason"], "connection")
        self.assertEqual(result["timeout"]["reason"], "timeout")
        self.assertEqual(result["probe"]["reason"], "timeout")

    def test_a_network_failure_next_to_a_client_answer_still_fails_fast(self):
        # O texto junta as falhas de todos os clientes; uma falha de rede no meio delas
        # não faz o KeyTune ir ao yt-dlp se outro cliente respondeu sobre o vídeo.
        result = run_client_attempts(
            """
            const results = {};
            results.noAudio = await resolveWith({
              player: [timedOut()],
              clients: { MWEB: clientNoAudio(), ANDROID_VR: clientNoAudio() },
            });
            results.video = await resolveWith({
              player: [fetchFailed()],
              clients: { MWEB: fetchFailed(), ANDROID_VR: clientStatus("ERROR") },
            });
            console.log(JSON.stringify(results));
            """
        )
        self.assertEqual(result["noAudio"]["reason"], "")
        self.assertIn("timeout", result["noAudio"]["message"])
        self.assertEqual(result["video"]["reason"], "")


if __name__ == "__main__":
    unittest.main()


HLS_MODULE = (YOUTUBEJS_DIR / "lib" / "hls.mjs").as_uri()


@unittest.skipUnless(shutil.which("node"), "precisa do Node.js")
class LiveAudioPlaylistTests(unittest.TestCase):
    def pick(self, lines, master="https://m/live/master.m3u8"):
        return run_node(
            f"console.log(JSON.stringify(v.liveAudioPlaylist({json.dumps(chr(10).join(lines))}, {json.dumps(master)})));",
            module=HLS_MODULE,
        )

    def test_aac_wins_over_he_aac(self):
        self.assertEqual(
            self.pick([
                "#EXTM3U",
                '#EXT-X-MEDIA:URI="https://m/233.m3u8",TYPE=AUDIO,GROUP-ID="233"',
                '#EXT-X-MEDIA:URI="https://m/234.m3u8",TYPE=AUDIO,GROUP-ID="234"',
                '#EXT-X-STREAM-INF:BANDWIDTH=5000000,CODECS="avc1.640028,mp4a.40.5",AUDIO="233"',
                "https://m/v1.m3u8",
                '#EXT-X-STREAM-INF:BANDWIDTH=600000,CODECS="avc1.4D4015,mp4a.40.2",AUDIO="234"',
                "https://m/v2.m3u8",
            ]),
            "https://m/234.m3u8",
        )

    def test_a_relative_uri_is_resolved_against_the_master(self):
        self.assertEqual(
            self.pick([
                '#EXT-X-MEDIA:URI="audio/index.m3u8",TYPE=AUDIO,GROUP-ID="a"',
                '#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS="mp4a.40.2",AUDIO="a"',
                "v.m3u8",
            ]),
            "https://m/live/audio/index.m3u8",
        )

    def test_a_master_without_audio_groups_gives_nothing(self):
        self.assertEqual(
            self.pick(['#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS="avc1,mp4a.40.2"', "https://m/muxed.m3u8"]),
            "",
        )
