// Resolve um vídeo do YouTube em uma URL direta, que o proxy local entrega ao MPV.

import { clientFor } from "../lib/clients.mjs";
import { requireVideoId } from "../lib/text.mjs";
import { accountStream } from "./account_stream.mjs";
import { firstStream } from "./attempts.mjs";
import { otherClients, visionosAttempt } from "./client_attempts.mjs";
import { prepareSabrAudio } from "./sabr_audio.mjs";
import { registerStream } from "./stream_proxy.mjs";

// Depois de recusar o acesso anônimo, o YouTube costuma recusar os vídeos seguintes: por
// um tempo a conta vem primeiro, quando o pedido a traz.
const BLOCK_MS = 5 * 60 * 1000;
let blockedUntil = 0;

function anonymousStream(videoId, preferVideo) {
  return firstStream(videoId, {
    visionos: (id, log) => visionosAttempt(id, log, { preferVideo }),
    openClient: clientFor,
    otherClients: (innertube, id, log) => otherClients(innertube, id, log, { prepareSabr: prepareSabrAudio }),
  });
}

async function findStream(request, videoId, preferVideo) {
  const withAccount = () => (request.cookie ? accountStream(request, videoId).catch(() => null) : null);
  const accountFirst = Date.now() < blockedUntil;
  const early = accountFirst ? await withAccount() : null;
  if (early) {
    return early;
  }
  try {
    return await anonymousStream(videoId, preferVideo);
  } catch (error) {
    if (error?.reason === "blocked") {
      blockedUntil = Date.now() + BLOCK_MS;
    }
    const found = accountFirst || error?.reason === "live" ? null : await withAccount();
    if (!found) {
      throw error;
    }
    return found;
  }
}

export async function resolve(request) {
  const videoId = requireVideoId(request);
  const { info, stream, live, url } = await findStream(request, videoId, Boolean(request.prefer_video));

  if (url) {
    return { stream_url: url, title: info.basic_info.title, artist: info.basic_info.author };
  }

  if (live) {
    // O HLS de uma live vai direto ao MPV: a playlist muda a cada segmento e não
    // passa pelo proxy local, que serve um arquivo de tamanho conhecido.
    return {
      stream_url: live.url,
      title: info.basic_info?.title || "",
      artist: info.basic_info?.author || "",
      is_live: true,
    };
  }

  return {
    stream_url: await registerStream(stream),
    title: info.basic_info?.title || "",
    artist: info.basic_info?.author || info.basic_info?.channel?.name || "",
  };
}
