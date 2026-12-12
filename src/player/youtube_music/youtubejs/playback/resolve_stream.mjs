// Resolve um vídeo do YouTube em uma URL direta, que o proxy local entrega ao MPV.

import { clientFor } from "../lib/clients.mjs";
import { requireVideoId } from "../lib/text.mjs";
import { asVideoInfo, pickVisionosAudio, requestVisionosPlayer } from "../lib/visionos.mjs";
import { fallbackError, fallbackReason, firstStream, statusVerdict } from "./attempts.mjs";
import { prepareSabrAudio } from "./sabr_audio.mjs";
import { registerStream } from "./stream_proxy.mjs";

const PROBE_TIMEOUT_MS = 4_000;

async function measuredLength(format, streamUrl) {
  let contentLength = Number(format.content_length) || Number(new URL(streamUrl).searchParams.get("clen")) || 0;
  if (contentLength) {
    return contentLength;
  }
  const probe = await fetch(streamUrl, {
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

// A primeira consulta, pelo MWEB, pode oferecer SABR ou áudio direto. Se não
// entregar uma faixa utilizável, tente o áudio cifrado do ANDROID_VR.
const ATTEMPTS = [
  { client: "MWEB", pick: audioFormat },
  { client: "ANDROID_VR", pick: audioFormat },
];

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

// Pede um trecho do meio e um do fim do arquivo, onde o corte por falta de PO token aparece.
async function playsThrough(streamUrl, contentLength) {
  const spots = [Math.min(3 * 1024 * 1024, contentLength - 1), contentLength - 1];
  for (const spot of new Set(spots)) {
    const probe = await fetch(streamUrl, {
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

// O visionOS vem primeiro: é o cliente que o yt-dlp usa e o único que, hoje, recebe o
// áudio inteiro sem PO token. Se o YouTube recusar, as tentativas seguintes continuam.
// Um erro HTTP do pedido sobe daqui e o firstStream o anota como recusa do cliente.
async function visionosAttempt(videoId, log) {
  let player = await requestVisionosPlayer(videoId);
  if (fallbackReason(asVideoInfo(player)) === "blocked") {
    // A sessão de visitante pode ter sido marcada: uma nova, uma vez só.
    player = await requestVisionosPlayer(videoId, { renew: true });
  }
  const info = asVideoInfo(player);
  const reason = fallbackReason(info);
  if (reason === "live") {
    throw fallbackError(reason, "O YouTube.js não abre transmissões ao vivo.");
  }
  if (reason === "age") {
    throw fallbackError(reason, "O YouTube.js não abre vídeos com restrição de idade.");
  }
  if (reason === "blocked") {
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
  const contentLength = await measuredLength({ content_length: audio.contentLength }, audio.url);
  if (!contentLength) {
    log.fail("visionOS: sem tamanho");
    return null;
  }
  if (!(await playsThrough(audio.url, contentLength))) {
    log.fail("visionOS: o YouTube cortou o arquivo", { blocked: true });
    return null;
  }
  return { info, stream: { ...audio, contentLength } };
}

async function otherClients(innertube, videoId, log) {
  for (const { client, pick } of ATTEMPTS) {
    try {
      const info = await innertube.getBasicInfo(videoId, { client });
      const reason = fallbackReason(info);
      if (reason === "live") {
        throw fallbackError(reason, "O YouTube.js não abre transmissões ao vivo.");
      }
      if (reason === "age") {
        throw fallbackError(reason, "O YouTube.js não abre vídeos com restrição de idade.");
      }
      if (reason === "blocked") {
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
          return { info, stream: await prepareSabrAudio(innertube, info, videoId) };
        } catch (error) {
          log.fail(`SABR: ${error instanceof Error ? error.message : error}`);
        }
      }
      const format = pick(info);
      const streamUrl = await format.decipher(innertube.session.player);
      if (!streamUrl) {
        log.fail(`${client}: sem URL`);
        continue;
      }
      const contentLength = await measuredLength(format, streamUrl);
      if (!contentLength) {
        log.fail(`${client}: sem tamanho`);
        continue;
      }
      if (!(await playsThrough(streamUrl, contentLength))) {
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
      log.fail(`${client}: ${error instanceof Error ? error.message : error}`);
    }
  }
  return null;
}

export async function resolve(request) {
  const videoId = requireVideoId(request);
  const { info, stream } = await firstStream(videoId, { visionos: visionosAttempt, openClient: clientFor, otherClients });

  return {
    stream_url: await registerStream(stream),
    title: info.basic_info?.title || "",
    artist: info.basic_info?.author || info.basic_info?.channel?.name || "",
  };
}
