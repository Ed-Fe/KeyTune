// Cada cliente do YouTube tentado para achar o áudio: o visionOS e, se ele não entregar,
// os do YouTube.js. Quem fala com a rede chega por parâmetro (o pedido do player, as
// sondagens do arquivo, o SABR), então este módulo não importa o youtubei.js nem o
// googlevideo, e os testes rodam as tentativas de verdade com respostas de mentira.

import { liveAudioPlaylist } from "../lib/hls.mjs";
import { asVideoInfo, pickVisionosAudio, requestVisionosPlayer } from "../lib/visionos.mjs";
import { fallbackError, fallbackReason, networkFailure, statusVerdict } from "./attempts.mjs";

const PROBE_TIMEOUT_MS = 4_000;

// As sondagens do arquivo de áudio: o tamanho e se ele toca até o fim.
export function probesWith(fetchFunction = fetch) {
  async function measuredLength(format, streamUrl) {
    let contentLength = Number(format.content_length) || Number(new URL(streamUrl).searchParams.get("clen")) || 0;
    if (contentLength) {
      return contentLength;
    }
    const probe = await fetchFunction(streamUrl, {
      headers: { Range: "bytes=0-0" },
      signal: AbortSignal.timeout(PROBE_TIMEOUT_MS),
    });
    if (probe.status !== 206) {
      await probe.body?.cancel();
      throw new Error(`O YouTube.js não conseguiu medir a mídia: HTTP ${probe.status}.`);
    }
    const contentRange = String(probe.headers.get("content-range") || "");
    contentLength = Number(contentRange.split("/").pop()) || 0;
    await probe.body?.cancel();
    return contentLength;
  }

  // Pede um trecho do meio e um do fim do arquivo, onde o corte por falta de PO token aparece.
  async function playsThrough(streamUrl, contentLength) {
    const spots = [Math.min(3 * 1024 * 1024, contentLength - 1), contentLength - 1];
    for (const spot of new Set(spots)) {
      const probe = await fetchFunction(streamUrl, {
        headers: { Range: `bytes=${spot}-${spot}` },
        signal: AbortSignal.timeout(PROBE_TIMEOUT_MS),
      });
      await probe.body?.cancel();
      if (probe.status !== 206) {
        return false;
      }
    }
    return true;
  }

  return { measuredLength, playsThrough };
}

const defaultProbes = probesWith();

function messageOf(error) {
  return error instanceof Error ? error.message : String(error);
}

function throwIfOnlyYtDlpOpens(info) {
  const reason = fallbackReason(info);
  if (reason === "live") {
    throw fallbackError(reason, "O YouTube.js não abre transmissões ao vivo.");
  }
  if (reason === "age") {
    throw fallbackError(reason, "O YouTube.js não abre vídeos com restrição de idade.");
  }
  return reason;
}

async function fetchLiveManifest(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(PROBE_TIMEOUT_MS) });
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`HTTP ${response.status}`);
  }
  return response.text();
}

// Uma transmissão que está no ar: o visionOS já manda o manifesto HLS dela, então o
// yt-dlp não precisa ser chamado. Para ouvir, vai só a playlist de áudio; com vídeo, o
// manifesto mestre, e o MPV junta imagem e som. Agendadas, encerradas (DVR) ou sem
// manifesto voltam nulas, e o throwIfOnlyYtDlpOpens as passa ao yt-dlp, como antes.
async function liveStream(player, info, { fetchManifest, preferVideo }) {
  const basic = info.basic_info;
  const manifestUrl = String(player?.streamingData?.hlsManifestUrl || "");
  if (!basic.is_live || basic.is_upcoming || basic.is_post_live_dvr || statusVerdict(info) !== "ok" || !manifestUrl) {
    return null;
  }
  if (preferVideo) {
    return { url: manifestUrl };
  }
  try {
    const audioUrl = liveAudioPlaylist(await fetchManifest(manifestUrl), manifestUrl);
    return { url: audioUrl || manifestUrl };
  } catch {
    // Sem o manifesto lido, o MPV ainda abre o mestre e escolhe sozinho.
    return { url: manifestUrl };
  }
}

// O visionOS vem primeiro: é o cliente que o yt-dlp usa e o único que, hoje, recebe o
// áudio inteiro sem PO token. Se o YouTube recusar, as tentativas seguintes continuam.
// Um erro HTTP ou de rede do pedido sobe daqui e o firstStream o anota.
export async function visionosAttempt(
  videoId,
  log,
  { requestPlayer = requestVisionosPlayer, probes = defaultProbes, fetchManifest = fetchLiveManifest, preferVideo = false } = {},
) {
  let player = await requestPlayer(videoId);
  if (fallbackReason(asVideoInfo(player)) === "blocked") {
    // A sessão de visitante pode ter sido marcada: uma nova, uma vez só.
    player = await requestPlayer(videoId, { renew: true });
  }
  const info = asVideoInfo(player);
  const live = await liveStream(player, info, { fetchManifest, preferVideo });
  if (live) {
    return { info, live };
  }
  if (throwIfOnlyYtDlpOpens(info) === "blocked") {
    log.fail("visionOS: o YouTube pediu para provar que não é um robô", { blocked: true });
    return null;
  }
  const verdict = statusVerdict(info);
  if (verdict !== "ok") {
    log.fail(`visionOS: ${info.playability_status.status || "sem resposta"}`, {
      refused: verdict === "refused",
      videoError: verdict === "video",
    });
    return null;
  }
  log.sawPlayable();
  const audio = pickVisionosAudio(player);
  if (!audio) {
    // O vídeo abriu (OK), mas sem áudio com URL pronta: o YouTube mudou o que entrega a
    // este cliente, o que não diz nada do vídeo.
    log.fail("visionOS: sem áudio com URL pronta", { refused: true });
    return null;
  }
  const contentLength = await probes.measuredLength({ content_length: audio.contentLength }, audio.url);
  if (!contentLength) {
    log.fail("visionOS: sem tamanho");
    return null;
  }
  if (!(await probes.playsThrough(audio.url, contentLength))) {
    log.fail("visionOS: o YouTube cortou o arquivo", { blocked: true });
    return null;
  }
  return { info, stream: { ...audio, contentLength } };
}

// A primeira consulta, pelo MWEB, pode oferecer SABR ou áudio direto. Se não
// entregar uma faixa utilizável, tente o áudio cifrado do ANDROID_VR.
const CLIENTS = ["MWEB", "ANDROID_VR"];

function audioFormat(info) {
  const formats = (info.streaming_data?.adaptive_formats || []).filter((format) => format.has_audio && !format.has_video);
  const aac = formats.filter((format) => String(format.mime_type || "").startsWith("audio/mp4"));
  const best = (list) => list.sort((left, right) => (right.bitrate || 0) - (left.bitrate || 0))[0];
  const format = best(aac) || best(formats);
  if (!format) {
    throw new Error("sem formato de áudio");
  }
  return format;
}

// Os clientes do YouTube.js, um depois do outro. *prepareSabr(innertube, info, videoId)*
// monta o áudio SABR (o playback/sabr_audio.mjs, que importa o googlevideo).
export async function otherClients(innertube, videoId, log, { prepareSabr, probes = defaultProbes } = {}) {
  for (const client of CLIENTS) {
    try {
      const info = await innertube.getBasicInfo(videoId, { client });
      if (throwIfOnlyYtDlpOpens(info) === "blocked") {
        log.fail(`${client}: o YouTube pediu para provar que não é um robô`, { blocked: true });
        continue;
      }
      const verdict = statusVerdict(info);
      if (verdict === "video") {
        log.fail(`${client}: ${info.playability_status?.status}`, { videoError: true });
        continue;
      }
      if (verdict === "ok") {
        log.sawPlayable();
      }
      if (client === "MWEB" && info.streaming_data?.server_abr_streaming_url) {
        try {
          return { info, stream: await prepareSabr(innertube, info, videoId) };
        } catch (error) {
          log.fail(`SABR: ${messageOf(error)}`, { network: networkFailure(error) });
        }
      }
      const format = audioFormat(info);
      const streamUrl = await format.decipher(innertube.session.player);
      if (!streamUrl) {
        log.fail(`${client}: sem URL`);
        continue;
      }
      const contentLength = await probes.measuredLength(format, streamUrl);
      if (!contentLength) {
        log.fail(`${client}: sem tamanho`);
        continue;
      }
      if (!(await probes.playsThrough(streamUrl, contentLength))) {
        log.fail(`${client}: o YouTube cortou o arquivo`, { blocked: true });
        continue;
      }
      return {
        info,
        stream: { url: streamUrl, contentLength, contentType: String(format.mime_type || "audio/mp4").split(";", 1)[0] },
      };
    } catch (error) {
      if (error?.reason) {
        throw error;
      }
      log.fail(`${client}: ${messageOf(error)}`, { network: networkFailure(error) });
    }
  }
  return null;
}
