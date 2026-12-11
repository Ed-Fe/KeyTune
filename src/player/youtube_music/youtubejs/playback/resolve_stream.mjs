// Resolve um vídeo do YouTube em uma URL direta, que o proxy local entrega ao MPV.

import { clientFor } from "../lib/clients.mjs";
import { requireVideoId } from "../lib/text.mjs";
import { asVideoInfo, pickVisionosAudio, requestVisionosPlayer } from "../lib/visionos.mjs";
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

// Vídeos que o YouTube.js não abre, mas o yt-dlp abre: o KeyTune os manda
// direto para o yt-dlp quando o erro traz um destes motivos.
const AGE_STATUSES = new Set(["AGE_CHECK_REQUIRED", "AGE_VERIFICATION_REQUIRED", "CONTENT_CHECK_REQUIRED"]);
const AGE_REASON = /\b(age|idade|edad)\b/i;
// "Sign in to confirm you're not a bot": o YouTube barrou o acesso anônimo.
const BOT_REASON = /\bbot\b|robô|robot/i;

function fallbackReason(info) {
  const basic = info.basic_info || {};
  const playability = info.playability_status || {};
  const status = String(playability.status || "").toUpperCase();
  if (basic.is_live || basic.is_upcoming || basic.is_post_live_dvr || status === "LIVE_STREAM_OFFLINE") {
    return "live";
  }
  if (AGE_STATUSES.has(status)) {
    return "age";
  }
  if (status === "LOGIN_REQUIRED" && AGE_REASON.test(String(playability.reason || ""))) {
    return "age";
  }
  if (status === "LOGIN_REQUIRED" && BOT_REASON.test(String(playability.reason || ""))) {
    return "blocked";
  }
  return "";
}

function fallbackError(reason, message) {
  const error = new Error(message);
  error.reason = reason;
  return error;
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
async function visionosAttempt(videoId) {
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
    return { blocked: true, failure: "visionOS: o YouTube pediu para provar que não é um robô" };
  }
  if (info.playability_status.status !== "OK") {
    return { failure: `visionOS: ${info.playability_status.status || "sem resposta"}` };
  }
  const audio = pickVisionosAudio(player);
  if (!audio) {
    return { failure: "visionOS: sem áudio com URL pronta" };
  }
  const contentLength = await measuredLength({ content_length: audio.contentLength }, audio.url);
  if (!contentLength) {
    return { failure: "visionOS: sem tamanho" };
  }
  if (!(await playsThrough(audio.url, contentLength))) {
    return { blocked: true, failure: "visionOS: o YouTube cortou o arquivo" };
  }
  return { info, stream: { ...audio, contentLength } };
}

async function directFormat(innertube, videoId) {
  const failures = [];
  // O YouTube barrou o modo anônimo (pede prova de que não é robô ou corta o
  // arquivo). Não é culpa do vídeo: o yt-dlp ainda consegue abri-lo.
  let blocked = false;
  try {
    const attempt = await visionosAttempt(videoId);
    if (attempt.stream) {
      return attempt;
    }
    blocked = Boolean(attempt.blocked);
    failures.push(attempt.failure);
  } catch (error) {
    if (error?.reason) {
      throw error;
    }
    failures.push(`visionOS: ${error instanceof Error ? error.message : error}`);
  }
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
        blocked = true;
        failures.push(`${client}: o YouTube pediu para provar que não é um robô`);
        continue;
      }
      if (client === "MWEB" && info.streaming_data?.server_abr_streaming_url) {
        try {
          return { info, stream: await prepareSabrAudio(innertube, info, videoId) };
        } catch (error) {
          failures.push(`SABR: ${error instanceof Error ? error.message : error}`);
        }
      }
      const format = pick(info);
      const streamUrl = await format.decipher(innertube.session.player);
      if (!streamUrl) {
        failures.push(`${client}: sem URL`);
        continue;
      }
      const contentLength = await measuredLength(format, streamUrl);
      if (!contentLength) {
        failures.push(`${client}: sem tamanho`);
        continue;
      }
      if (!(await playsThrough(streamUrl, contentLength))) {
        blocked = true;
        failures.push(`${client}: o YouTube cortou o arquivo`);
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
      failures.push(`${client}: ${error instanceof Error ? error.message : error}`);
    }
  }
  const message = `O YouTube.js não retornou uma URL direta de mídia: ${failures.join("; ")}.`;
  throw blocked ? fallbackError("blocked", message) : new Error(message);
}

export async function resolve(request) {
  const videoId = requireVideoId(request);
  const innertube = await clientFor();
  const { info, stream } = await directFormat(innertube, videoId);

  return {
    stream_url: await registerStream(stream),
    title: info.basic_info?.title || "",
    artist: info.basic_info?.author || info.basic_info?.channel?.name || "",
  };
}
