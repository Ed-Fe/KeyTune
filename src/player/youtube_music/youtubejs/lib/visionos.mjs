// O pedido de reprodução como visionOS: o mesmo que o yt-dlp faz para receber o áudio
// inteiro, com a URL pronta, sem PO token e sem decifrar o script do player.
//
// Os dados do cliente vêm do yt-dlp:
// https://github.com/yt-dlp/yt-dlp/blob/master/yt_dlp/extractor/youtube/_base.py
// (INNERTUBE_CLIENTS["visionos"]). Eles só mudam quando o YouTube passa a recusar
// estes; nenhuma atualização de biblioteca os afeta. O workflow
// .github/workflows/visionos-client-check.yml compara estes valores com os do yt-dlp
// toda semana e abre uma issue quando o yt-dlp muda.

export const VISIONOS_CLIENT = Object.freeze({
  clientName: "VISIONOS",
  clientVersion: "1.02",
  deviceMake: "Apple",
  deviceModel: "RealityDevice17,1",
  userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
  osName: "visionOS",
  osVersion: "26.5.23O471",
});
export const VISIONOS_CLIENT_ID = 101;

const PLAYER_URL = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const REQUEST_TIMEOUT_MS = 10_000;
// A sessão de visitante vale por horas; a renovação também acontece quando o YouTube
// responde "não é robô".
const VISITOR_TTL_MS = 6 * 60 * 60 * 1000;

// Sem uma sessão de visitante dada pelo próprio YouTube, ele responde "não é robô".
// Ela é só do visionOS: a reprodução pelos outros clientes e as ações seguem com a delas.
let visitor = null;

async function createVisitorSession() {
  // Importado só aqui: o resto do módulo (e os testes dele) não precisa do pacote.
  const { Innertube } = await import("youtubei.js");
  const innertube = await Innertube.create({ retrieve_player: false, generate_session_locally: false });
  const data = innertube.session?.context?.client?.visitorData;
  if (!data) {
    throw new Error("O YouTube não deu uma sessão de visitante.");
  }
  return data;
}

export function visitorData({ renew = false, create = createVisitorSession, now = Date.now } = {}) {
  if (renew || !visitor || now() - visitor.createdAt > VISITOR_TTL_MS) {
    const session = { createdAt: now(), data: create() };
    visitor = session;
    // Uma sessão que falhou não fica guardada: o próximo pedido tenta de novo.
    session.data.catch(() => {
      if (visitor === session) {
        visitor = null;
      }
    });
  }
  return visitor.data;
}

export function forgetVisitorSession() {
  visitor = null;
}

export async function requestVisionosPlayer(videoId, { renew = false, fetchFunction = fetch, session = visitorData } = {}) {
  const data = await session({ renew });
  const response = await fetchFunction(PLAYER_URL, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "user-agent": VISIONOS_CLIENT.userAgent,
      "x-youtube-client-name": String(VISIONOS_CLIENT_ID),
      "x-youtube-client-version": VISIONOS_CLIENT.clientVersion,
      "x-goog-visitor-id": data,
      origin: "https://www.youtube.com",
    },
    body: JSON.stringify({
      context: { client: { ...VISIONOS_CLIENT, hl: "en", visitorData: data } },
      videoId,
      contentCheckOk: true,
      racyCheckOk: true,
    }),
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
  if (!response.ok) {
    // O status vai junto: um erro HTTP aqui é o YouTube recusando o cliente (ver
    // playback/attempts.mjs), e não uma resposta sobre o vídeo.
    const error = new Error(`HTTP ${response.status}`);
    error.httpStatus = response.status;
    throw error;
  }
  return response.json();
}

// A resposta crua no formato que o resto do resolvedor já lê (o do YouTube.js).
export function asVideoInfo(player) {
  const details = player?.videoDetails || {};
  const playability = player?.playabilityStatus || {};
  return {
    basic_info: {
      title: details.title || "",
      author: details.author || "",
      is_live: Boolean(details.isLive),
      is_upcoming: Boolean(details.isUpcoming),
      is_post_live_dvr: Boolean(details.isPostLiveDvr),
    },
    playability_status: { status: playability.status || "", reason: playability.reason || "" },
  };
}

// O melhor áudio com a URL pronta. Sem URL (assinatura cifrada), não serve aqui.
export function pickVisionosAudio(player) {
  const formats = (player?.streamingData?.adaptiveFormats || []).filter(
    (format) => String(format.mimeType || "").startsWith("audio/") && format.url,
  );
  formats.sort((left, right) => (right.bitrate || 0) - (left.bitrate || 0));
  const format = formats[0];
  if (!format) {
    return null;
  }
  return {
    url: format.url,
    contentLength: Number(format.contentLength) || 0,
    contentType: String(format.mimeType).split(";", 1)[0],
  };
}
