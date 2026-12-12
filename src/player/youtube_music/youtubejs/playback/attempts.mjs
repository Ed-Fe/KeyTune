// A ordem em que os clientes do YouTube são tentados e o que dizer ao KeyTune quando
// nenhum entrega o áudio. Nada aqui fala com a rede nem importa o youtubei.js: quem
// tenta cada cliente é o client_attempts.mjs, e os testes passam tentativas de mentira.
//
// O erro final leva um motivo ("reason") quando o yt-dlp ainda pode abrir o vídeo, e o
// KeyTune então tenta por ele. Sem motivo, o problema é do vídeo, e a faixa falha na hora.

// Vídeos que o YouTube.js não abre, mas o yt-dlp abre.
const AGE_STATUSES = new Set(["AGE_CHECK_REQUIRED", "AGE_VERIFICATION_REQUIRED", "CONTENT_CHECK_REQUIRED"]);
const AGE_REASON = /\b(age|idade|edad)\b/i;
// "Sign in to confirm you're not a bot": o YouTube barrou o acesso anônimo.
const BOT_REASON = /\bbot\b|robô|robot/i;
// Estados que falam do próprio vídeo: removido ou inexistente (ERROR), privado,
// bloqueado na região ou indisponível (UNPLAYABLE, LOGIN_REQUIRED sem ser idade ou
// robô). O yt-dlp recebe a mesma resposta, então não adianta passar a ele.
const VIDEO_STATUSES = new Set(["ERROR", "UNPLAYABLE", "LOGIN_REQUIRED"]);

export function fallbackReason(info) {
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

export function fallbackError(reason, message) {
  const error = new Error(message);
  error.reason = reason;
  return error;
}

// O que o estado de reprodução diz, depois de descartados ao vivo, idade e robô:
// "ok", "video" (o problema é do vídeo) ou "refused" (o YouTube não disse nada do vídeo,
// só não atendeu este cliente: estado vazio ou desconhecido).
export function statusVerdict(info) {
  const status = String(info?.playability_status?.status || "").toUpperCase();
  if (status === "OK") {
    return "ok";
  }
  return VIDEO_STATUSES.has(status) ? "video" : "refused";
}

// Um erro HTTP do endpoint do player (400 com dados de cliente desatualizados, 403,
// 429, 5xx) é o YouTube recusando o cliente, nunca uma resposta sobre o vídeo: quando
// o vídeo tem problema, o YouTube responde 200 com o estado de reprodução.
export function isClientRefusal(error) {
  return Number.isInteger(error?.httpStatus);
}

// Códigos de erro de rede do Node e do undici (o fetch do Node), na causa do erro.
const NETWORK_CODE = /^(ECONN|ENOTFOUND|ENETUNREACH|EHOSTUNREACH|EAI_AGAIN|EPIPE|ETIMEDOUT|UND_ERR_)/;
const TIMEOUT_CODE = /^(ETIMEDOUT|UND_ERR_(CONNECT|HEADERS|BODY)_TIMEOUT)$/;

// A rede caiu antes de o YouTube responder: "timeout" (o tempo do pedido acabou),
// "connection" (o fetch não completou) ou "" (não foi a rede). O fetch do Node rejeita
// com TypeError "fetch failed" e o código de rede na causa; o AbortSignal.timeout rejeita
// com um erro chamado "TimeoutError".
export function networkFailure(error) {
  let connection = false;
  for (let current = error, depth = 0; current && depth < 5; current = current.cause, depth += 1) {
    if (current.name === "TimeoutError" || current.name === "AbortError") {
      return "timeout";
    }
    const code = String(current.code || "");
    if (TIMEOUT_CODE.test(code)) {
      return "timeout";
    }
    if (NETWORK_CODE.test(code) || (current instanceof TypeError && current.message === "fetch failed")) {
      connection = true;
    }
  }
  return connection ? "connection" : "";
}

function messageOf(error) {
  return error instanceof Error ? error.message : String(error);
}

// O que deu errado em cada cliente, e se algum deles mostrou que o problema não é do vídeo.
export class AttemptLog {
  constructor() {
    this.failures = [];
    // O YouTube barrou o modo anônimo (pede prova de que não é robô ou corta o arquivo).
    this.blocked = false;
    // O YouTube recusou o cliente visionOS sem dizer nada do vídeo.
    this.refused = false;
    // Algum cliente disse que o vídeo não existe, é privado ou está indisponível.
    this.videoError = false;
    // Algum cliente recebeu o vídeo como reproduzível (OK). Então o vídeo existe, e um
    // estado de vídeo vindo de outro cliente é só uma limitação daquele cliente.
    this.playable = false;
    // As falhas de rede ("timeout" ou "connection"), uma por falha que foi só a rede.
    this.network = [];
  }

  fail(message, { blocked = false, refused = false, videoError = false, network = "" } = {}) {
    this.failures.push(message);
    this.blocked ||= blocked;
    this.refused ||= refused;
    this.videoError ||= videoError;
    if (network) {
      this.network.push(network);
    }
  }

  // Toda tentativa caiu na rede: nenhum cliente teve uma resposta com que trabalhar, e
  // nada falou do vídeo. Vale "timeout" se todas esgotaram o tempo; senão, "connection".
  get networkReason() {
    if (!this.network.length || this.network.length !== this.failures.length || this.videoError) {
      return "";
    }
    return this.network.every((reason) => reason === "timeout") ? "timeout" : "connection";
  }

  sawPlayable() {
    this.playable = true;
  }

  // O problema é do vídeo: algum cliente o acusou, e nenhum o recebeu como reproduzível.
  get videoFault() {
    return this.videoError && !this.playable;
  }

  // Nenhum cliente entregou o áudio. O bloqueio vale como antes: o yt-dlp abre o vídeo.
  // A recusa do visionOS só vale se o problema não for do vídeo (videoFault), porque um
  // vídeo removido ou privado também falharia no yt-dlp, depois de mais alguns segundos.
  // Se só a rede falhou, o motivo diz isso, e o KeyTune tenta pelo yt-dlp: o texto da
  // mensagem junta as falhas de todos os clientes e não serve para decidir.
  error() {
    const message = `O YouTube.js não retornou uma URL direta de mídia: ${this.failures.join("; ")}.`;
    if (this.blocked || (this.refused && !this.videoFault)) {
      return fallbackError("blocked", message);
    }
    const network = this.networkReason;
    return network ? fallbackError(network, message) : new Error(message);
  }

  // O cliente do YouTube.js (o que baixa o script do player) não abriu. Isso não depende
  // do vídeo, então o yt-dlp assume, a não ser que o visionOS já tenha acusado o vídeo.
  clientFailed(error) {
    const failures = [...this.failures, `YouTube.js: ${messageOf(error)}`];
    const message = `O YouTube.js não abriu: ${failures.join("; ")}.`;
    return this.videoFault ? new Error(message) : fallbackError("unavailable", message);
  }
}

// O visionOS vem primeiro: não precisa do cliente do YouTube.js nem do script do player,
// então a primeira faixa depois de abrir o KeyTune não espera por eles. O cliente só é
// aberto (*openClient*) se o visionOS não entregar o áudio, e então *otherClients* tenta
// os demais. *visionos* e *otherClients* devolvem { info, stream } ou nada, e registram
// as falhas no *log* (as tentativas de verdade ficam no client_attempts.mjs); um erro com
// motivo (ao vivo, idade) encerra tudo na hora.
export async function firstStream(videoId, { visionos, openClient, otherClients }) {
  const log = new AttemptLog();
  try {
    const found = await visionos(videoId, log);
    if (found) {
      return found;
    }
  } catch (error) {
    if (error?.reason) {
      throw error;
    }
    log.fail(`visionOS: ${messageOf(error)}`, { refused: isClientRefusal(error), network: networkFailure(error) });
  }
  let innertube;
  try {
    innertube = await openClient();
  } catch (error) {
    throw log.clientFailed(error);
  }
  const found = await otherClients(innertube, videoId, log);
  if (found) {
    return found;
  }
  throw log.error();
}
