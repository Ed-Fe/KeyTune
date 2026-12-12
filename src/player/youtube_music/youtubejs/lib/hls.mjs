// A escolha, no manifesto HLS mestre de uma transmissão ao vivo, do que o MPV vai tocar.
// Nada aqui fala com a rede: quem baixa o manifesto é o client_attempts.mjs.
//
// O YouTube manda as variantes de vídeo sem som e o áudio em grupos separados
// (#EXT-X-MEDIA TYPE=AUDIO): um em HE-AAC (mp4a.40.5, mais leve) e outro em AAC
// (mp4a.40.2). Para ouvir, basta a playlist de um desses grupos.

function attributes(line) {
  const values = {};
  const pattern = /([A-Z0-9-]+)=("[^"]*"|[^,]*)/g;
  for (const match of line.slice(line.indexOf(":") + 1).matchAll(pattern)) {
    values[match[1]] = match[2].replace(/^"|"$/g, "");
  }
  return values;
}

// AAC-LC soa melhor que HE-AAC; entre dois iguais, vale a banda maior.
function audioQuality(variants) {
  const lowComplexity = variants.some((variant) => /mp4a\.40\.2\b/.test(variant.codecs));
  const bandwidth = Math.max(0, ...variants.map((variant) => variant.bandwidth));
  return [lowComplexity ? 1 : 0, bandwidth];
}

function better(left, right) {
  return left[0] !== right[0] ? left[0] > right[0] : left[1] > right[1];
}

// A URL da playlist de áudio de maior qualidade, ou "" se o manifesto não tiver uma.
export function liveAudioPlaylist(masterText, masterUrl) {
  const groups = new Map();
  const variants = [];
  const lines = String(masterText || "").split(/\r?\n/);
  lines.forEach((line, index) => {
    if (line.startsWith("#EXT-X-MEDIA:")) {
      const media = attributes(line);
      if (media.TYPE === "AUDIO" && media.URI && media["GROUP-ID"] && !groups.has(media["GROUP-ID"])) {
        groups.set(media["GROUP-ID"], media.URI);
      }
    } else if (line.startsWith("#EXT-X-STREAM-INF:")) {
      const info = attributes(line);
      variants.push({
        audio: info.AUDIO || "",
        codecs: info.CODECS || "",
        bandwidth: Number(info.BANDWIDTH) || 0,
        uri: (lines[index + 1] || "").trim(),
      });
    }
  });

  let chosen = null;
  for (const [group, uri] of groups) {
    const quality = audioQuality(variants.filter((variant) => variant.audio === group));
    if (!chosen || better(quality, chosen.quality)) {
      chosen = { uri, quality };
    }
  }
  if (!chosen) {
    return "";
  }
  return new URL(chosen.uri, masterUrl).href;
}
