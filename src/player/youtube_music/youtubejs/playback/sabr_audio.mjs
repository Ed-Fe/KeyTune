import { SabrStream } from "googlevideo/sabr-stream";
import { buildSabrFormat, EnabledTrackTypes } from "googlevideo/utils";

const SEGMENT_TIMEOUT_MS = 7_000;
const MAX_UNVERIFIED_AUDIO_BYTES = 512 * 1024;
const ATTESTATION_ACCEPTED = 1;

// O índice do MP4 permite converter os intervalos de bytes do MPV em posições SABR.
function readSegmentIndex(init) {
  for (let box = 0; box + 8 <= init.length;) {
    const size = init.readUInt32BE(box);
    const end = box + size;
    if (size < 8 || end > init.length) break;
    if (init.toString("ascii", box + 4, box + 8) !== "sidx") {
      box = end;
      continue;
    }
    const version = init[box + 8];
    if (version > 1 || size < (version === 0 ? 32 : 40)) break;
    const scale = init.readUInt32BE(box + 16);
    const time = version === 0 ? init.readUInt32BE(box + 20) : Number(init.readBigUInt64BE(box + 20));
    const offset = version === 0 ? init.readUInt32BE(box + 24) : Number(init.readBigUInt64BE(box + 28));
    const first = box + (version === 0 ? 32 : 40);
    const count = init.readUInt16BE(first - 2);
    if (!scale || !count || !Number.isSafeInteger(time) || first + count * 12 !== end || end + offset !== init.length) {
      break;
    }
    const segments = [];
    let position = init.length;
    let timestamp = time;
    for (let entry = first; entry < end; entry += 12) {
      const length = init.readUInt32BE(entry);
      const duration = init.readUInt32BE(entry + 4);
      if (!length || length >= 0x80000000 || !duration) {
        throw new Error("Referência de segmento SABR inválida.");
      }
      segments.push({ offset: position, length, timestamp });
      position += length;
      timestamp += duration;
    }
    return { segments, contentLength: position };
  }
  throw new Error("Índice de segmentos SABR indisponível.");
}

function readChunk(reader, signal) {
  const timeout = AbortSignal.any([signal, AbortSignal.timeout(SEGMENT_TIMEOUT_MS)]);
  timeout.throwIfAborted();
  return new Promise((resolve, reject) => {
    const onAbort = () => reject(timeout.reason);
    timeout.addEventListener("abort", onAbort, { once: true });
    reader.read().then(({ value, done }) => {
      if (done) reject(new Error("O áudio SABR terminou antes do segmento esperado."));
      else resolve(Buffer.from(value.buffer, value.byteOffset, value.byteLength));
    }, reject).finally(() => timeout.removeEventListener("abort", onAbort));
  });
}

function checkFragment(fragment, segment) {
  if (fragment.toString("ascii", 4, 8) !== "moof") throw new Error("O SABR não devolveu um fragmento MP4.");
  const marker = fragment.indexOf("tfdt");
  const moofSize = fragment.readUInt32BE(0);
  if (marker < 0 || moofSize > fragment.length || marker + 12 > moofSize ||
      (fragment[marker + 4] === 1 && marker + 16 > moofSize)) {
    throw new Error("O segmento SABR não tem posição de reprodução.");
  }
  const time = fragment[marker + 4] === 1
    ? Number(fragment.readBigUInt64BE(marker + 8))
    : fragment.readUInt32BE(marker + 8);
  if (time !== segment.timestamp || fragment.length !== segment.length) {
    throw new Error(`Segmento SABR fora do índice (${time}/${segment.timestamp}, ${fragment.length}/${segment.length}).`);
  }
}

export async function prepareSabrAudio(innertube, info, videoId) {
  const data = info.streaming_data;
  const config = info.player_config?.media_common_config?.media_ustreamer_request_config?.video_playback_ustreamer_config;
  if (!data?.server_abr_streaming_url || !config || info.basic_info?.is_live || info.basic_info?.is_post_live_dvr) {
    throw new Error("Áudio SABR indisponível.");
  }
  const formats = (data.adaptive_formats || []).map(buildSabrFormat);
  const format = formats.find((candidate) => candidate.itag === 140 && candidate.isOriginal)
    || formats.find((candidate) => candidate.itag === 140);
  if (!format) throw new Error("Formato AAC do SABR indisponível.");
  const url = await innertube.session.player.decipher(data.server_abr_streaming_url);
  const clientVersion = new URL(url).searchParams.get("cver");
  if (!clientVersion) throw new Error("Versão do cliente SABR indisponível.");

  function open(signal) {
    const stream = new SabrStream({
      videoId,
      formats,
      serverAbrStreamingUrl: url,
      videoPlaybackUstreamerConfig: config,
      clientInfo: { clientName: 2, clientVersion },
      fetchFunction: (input, options) => fetch(input, {
        ...options,
        signal: options?.signal ? AbortSignal.any([signal, options.signal]) : signal,
      }),
    });
    let protectionStatus;
    stream.on("streamProtectionStatusUpdate", ({ status }) => { protectionStatus = status; });
    const { audioStream } = stream.start({
      audioFormat: format,
      enabledTrackTypes: EnabledTrackTypes.AUDIO_ONLY,
      isPostLiveDvr: false,
      maxRetries: 0,
      stallDetectionMs: SEGMENT_TIMEOUT_MS,
    });
    const reader = audioStream.getReader();
    return {
      read: () => readChunk(reader, signal),
      protectionAccepted: () => protectionStatus === ATTESTATION_ACCEPTED,
      close: () => stream.abort(),
    };
  }

  const first = open(AbortSignal.timeout(SEGMENT_TIMEOUT_MS));
  let init, index, cached;
  try {
    init = await first.read();
    index = readSegmentIndex(init);
    const firstFragment = await first.read();
    checkFragment(firstFragment, index.segments[0]);
    const verified = [init, firstFragment];
    // Com a atestação pendente, o YouTube pode entregar só uma prévia. Nesse caso,
    // só ofereça o SABR ao MPV se a faixa for pequena e puder ser verificada inteira.
    if (!first.protectionAccepted()) {
      if (index.contentLength > MAX_UNVERIFIED_AUDIO_BYTES) {
        throw new Error("O YouTube ainda não liberou a faixa SABR completa.");
      }
      for (const segment of index.segments.slice(1)) {
        const fragment = await first.read();
        checkFragment(fragment, segment);
        verified.push(fragment);
      }
    }
    cached = Buffer.concat(verified);
  } finally {
    await first.close();
  }

  async function* readRange(start, end, signal) {
    if (start < cached.length) yield cached.subarray(start, end + 1);
    if (end < cached.length) return;
    // O MWEB pode retornar ao início mesmo quando o cliente SABR solicita outra posição.
    // Leia em ordem para garantir que o MPV receba exatamente os bytes que pediu.
    const session = open(signal);
    try {
      const nextInit = await session.read();
      if (!nextInit.equals(init)) throw new Error("O cabeçalho do áudio SABR mudou durante a reprodução.");
      checkFragment(await session.read(), index.segments[0]);
      for (const segment of index.segments.slice(1)) {
        if (segment.offset > end) break;
        const fragment = await session.read();
        checkFragment(fragment, segment);
        if (segment.offset + segment.length > start) {
          yield fragment.subarray(Math.max(0, start - segment.offset), end - segment.offset + 1);
        }
      }
    } finally {
      await session.close();
    }
  }

  return { contentLength: index.contentLength, contentType: "audio/mp4", readRange };
}
