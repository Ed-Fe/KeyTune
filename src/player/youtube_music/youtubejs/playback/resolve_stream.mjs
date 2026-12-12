// Resolve um vídeo do YouTube em uma URL direta, que o proxy local entrega ao MPV.

import { clientFor } from "../lib/clients.mjs";
import { requireVideoId } from "../lib/text.mjs";
import { firstStream } from "./attempts.mjs";
import { otherClients, visionosAttempt } from "./client_attempts.mjs";
import { prepareSabrAudio } from "./sabr_audio.mjs";
import { registerStream } from "./stream_proxy.mjs";

export async function resolve(request) {
  const videoId = requireVideoId(request);
  const { info, stream } = await firstStream(videoId, {
    visionos: (id, log) => visionosAttempt(id, log),
    openClient: clientFor,
    otherClients: (innertube, id, log) => otherClients(innertube, id, log, { prepareSabr: prepareSabrAudio }),
  });

  return {
    stream_url: await registerStream(stream),
    title: info.basic_info?.title || "",
    artist: info.basic_info?.author || info.basic_info?.channel?.name || "",
  };
}
