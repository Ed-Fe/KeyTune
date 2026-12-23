// O áudio pela conta conectada, para quando o YouTube recusa o acesso anônimo ("prove que
// não é um robô", restrição de idade). Só roda quando o pedido traz os cookies da conta;
// o KeyTune em Python não os manda e segue direto ao yt-dlp.
//
// O cliente do YouTube Music entrega o áudio com a assinatura cifrada, que o script do
// player decifra. Se ele falhar, o do navegador ainda traz um manifesto HLS.

import { Innertube, UniversalCache } from "youtubei.js";
import { accountKey } from "../lib/clients.mjs";
import { asVideoInfo, pickVisionosAudio } from "../lib/visionos.mjs";
import { probesWith } from "./client_attempts.mjs";

// O YouTube só manda o manifesto HLS ao Safari.
const USER_AGENT =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.5 Safari/605.1.15,gzip(gfe)";
const REQUEST_TIMEOUT_MS = 10_000;

let session = null;

function sessionFor(request) {
  const key = accountKey(request);
  if (session?.key !== key) {
    const entry = {
      key,
      client: Innertube.create({
        cookie: String(request.cookie).trim(),
        account_index: Number.parseInt(request.account_index, 10) || 0,
        user_agent: USER_AGENT,
        cache: new UniversalCache(true, process.argv[2]),
        retrieve_player: true,
      }),
    };
    entry.client.catch(() => {
      if (session === entry) {
        session = null;
      }
    });
    session = entry;
  }
  return session.client;
}

async function requestPlayer(innertube, videoId, client) {
  const response = await innertube.actions.execute("/player", {
    videoId,
    client,
    contentCheckOk: true,
    racyCheckOk: true,
    playbackContext: {
      contentPlaybackContext: {
        html5Preference: "HTML5_PREF_WANTS",
        signatureTimestamp: innertube.session.player.signature_timestamp,
      },
    },
  });
  return response.data;
}

// A variante mais leve com o melhor som: aqui a imagem não interessa.
export function lightestVariant(manifest) {
  const lines = String(manifest).split(/\r?\n/);
  const variants = [];
  lines.forEach((line, index) => {
    const url = lines[index + 1] || "";
    if (line.startsWith("#EXT-X-STREAM-INF:") && url.startsWith("http")) {
      const bandwidth = Number(/[:,]BANDWIDTH=(\d+)/.exec(line)?.[1]) || Infinity;
      variants.push({ url, bandwidth, fullSound: line.includes("mp4a.40.2") });
    }
  });
  variants.sort((left, right) => right.fullSound - left.fullSound || left.bandwidth - right.bandwidth);
  return variants[0]?.url || "";
}

async function directAudio(innertube, player, probes) {
  const decipher = innertube.session.player;
  const formats = (player.streamingData?.adaptiveFormats || []).filter(
    (format) => String(format.mimeType || "").startsWith("audio/") && (format.url || format.signatureCipher),
  );
  for (const format of formats.filter((format) => !format.url)) {
    format.url = await decipher.decipher(undefined, format.signatureCipher);
    delete format.signatureCipher;
  }
  const audio = pickVisionosAudio({ streamingData: { adaptiveFormats: formats } });
  if (!audio) {
    return null;
  }
  const contentLength = await probes.measuredLength({ content_length: audio.contentLength }, audio.url);
  return contentLength && (await probes.playsThrough(audio.url, contentLength)) ? { ...audio, contentLength } : null;
}

async function manifestAudio(innertube, player) {
  let url = String(player.streamingData?.hlsManifestUrl || "");
  if (!url) {
    return "";
  }
  const challenge = /\/n\/([^/]+)/.exec(url)?.[1];
  if (challenge) {
    const solved = await innertube.session.player.decipher(`https://redirector.googlevideo.com/videoplayback?n=${challenge}`);
    url = url.replace(`/n/${challenge}`, `/n/${new URL(solved).searchParams.get("n")}`);
  }
  const response = await fetch(url, { signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS) });
  return response.ok ? lightestVariant(await response.text()) : "";
}

// { info, stream } para o proxy local, { info, url } para um HLS, ou nada.
export async function accountStream(request, videoId, { open = sessionFor, probes = probesWith() } = {}) {
  const innertube = await open(request);
  const music = await requestPlayer(innertube, videoId, "YTMUSIC").catch(() => ({}));
  const stream = await directAudio(innertube, music, probes).catch(() => null);
  if (stream) {
    return { info: asVideoInfo(music), stream };
  }
  const web = await requestPlayer(innertube, videoId, "WEB");
  const info = asVideoInfo(web);
  const url = info.basic_info.is_live ? "" : await manifestAudio(innertube, web);
  return url ? { info, url } : null;
}
