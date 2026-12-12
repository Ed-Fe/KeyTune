"""A cadeia de som do player traduzida para um filtro de áudio do FFmpeg.

O player monta a cadeia ``af`` do MPV com os construtores de ``equalizer/``;
aqui a mesma cadeia é desembrulhada (``lavfi=[...]``, ``@rótulo:lavfi=[...]`` e
``lavfi=graph=%N%...``) e vira texto de filtro do FFmpeg, na ordem em que o som
passa no player:

1. equalizador da aba;
2. efeito especial;
3. normalização de volume (fora quando o ReplayGain do arquivo toma o lugar dela);
4. compressor;
5. tom e velocidade num só ``rubberband``;
6. o ganho do ReplayGain, um ``volume`` no fim: o MPV o aplica como ganho de
   saída, depois de toda a cadeia ``af``.

O FFmpeg não tem o ``scaletempo2`` que o MPV usa para a velocidade, então a
velocidade vai no ``tempo`` do mesmo ``rubberband`` do tom. A mixagem do AutoDJ e
o detector de silêncio são coisas da reprodução e ficam de fora.
"""

from __future__ import annotations

import math
import re
from decimal import ROUND_HALF_EVEN, Decimal

from ..equalizer.dynamics import build_mpv_compressor_filter
from ..equalizer.effects import build_mpv_effect_filter
from ..equalizer.loudness import build_mpv_normalization_filter
from ..replaygain import REPLAYGAIN_ALBUM, REPLAYGAIN_OFF, normalize_replaygain_mode
from .effects import (
    EFFECT_COMPRESSOR,
    EFFECT_EQUALIZER,
    EFFECT_NORMALIZATION,
    EFFECT_PITCH,
    EFFECT_REPLAYGAIN,
    EFFECT_SPECIAL,
    EFFECT_SPEED,
    EffectSnapshot,
    effective_selection,
)


# Rótulo da saída do grafo quando ele vai pelo ``-filter_complex``.
FILTER_OUTPUT_LABEL = "keytune_out"

_LABEL_PREFIX = re.compile(r"@[^:=,\[\]]*:")
_LENGTH_PREFIX = re.compile(r"%(\d+)%")
_GAIN_NUMBER = re.compile(r"\s*([+-]?\d+(?:[.,]\d+)?)")
# O R128 do Opus mede contra −23 LUFS e o ReplayGain contra −18: o MPV soma 5 dB.
_R128_TO_REPLAYGAIN_DB = 5.0


def split_mpv_chain(chain) -> list[str]:
    """Separa a cadeia ``af`` do MPV nos filtros dela.

    Não corta dentro de ``[...]`` nem dentro de um valor com prefixo de
    tamanho (``=%N%texto``), que pode ter vírgulas e ponto e vírgula.
    """
    text = str(chain or "")
    parts = []
    current = []
    depth = 0
    index = 0
    while index < len(text):
        character = text[index]
        if character == "%" and index > 0 and text[index - 1] == "=":
            match = _LENGTH_PREFIX.match(text, index)
            if match:
                size = int(match.group(1))
                payload = text[match.end():].encode("utf-8")[:size].decode("utf-8", errors="ignore")
                current.append(match.group(0) + payload)
                index = match.end() + len(payload)
                continue
        if character == "[":
            depth += 1
        elif character == "]":
            depth = max(0, depth - 1)
        if character == "," and depth == 0:
            parts.append("".join(current))
            current = []
        else:
            current.append(character)
        index += 1
    if current:
        parts.append("".join(current))
    return [part.strip() for part in parts if part.strip()]


def unwrap_mpv_filter(segment: str) -> str:
    """O texto de filtro do FFmpeg dentro de um filtro ``lavfi`` do MPV.

    Aceita ``lavfi=[...]``, ``@rótulo:lavfi=[...]``, ``lavfi=graph=[...]`` e
    ``lavfi=graph=%N%...``; outro filtro do MPV levanta ``ValueError``.
    """
    text = str(segment or "").strip()
    label = _LABEL_PREFIX.match(text)
    if label:
        text = text[label.end():]
    if not text.startswith("lavfi="):
        raise ValueError(f"Unsupported mpv audio filter: {text[:60]}")
    body = text[len("lavfi="):]
    if body.startswith("graph="):
        body = body[len("graph="):]
    sized = _LENGTH_PREFIX.match(body)
    if sized:
        payload = body[sized.end():].encode("utf-8")
        size = int(sized.group(1))
        if len(payload) != size:
            raise ValueError("mpv lavfi graph length prefix does not match its text")
        return payload.decode("utf-8")
    if len(body) >= 2 and body[0] == "[" and body[-1] == "]":
        return body[1:-1]
    if len(body) >= 2 and body[0] == body[-1] and body[0] in "\"'":
        return body[1:-1]
    return body


def mpv_chain_to_ffmpeg(chain) -> list[str]:
    """Cada filtro ``lavfi`` da cadeia do MPV como texto do FFmpeg."""
    return [unwrap_mpv_filter(part) for part in split_mpv_chain(chain)]


def is_complex_graph(filter_text: str) -> bool:
    """Se o texto tem rótulos ou várias cadeias e precisa do ``-filter_complex``."""
    return ";" in filter_text or "[" in filter_text


def wire_complex_graph(filter_text: str, input_stream_index: int) -> str:
    """Liga o grafo à faixa de áudio *input_stream_index* e dá nome à saída.

    Os grafos do player começam e terminam num filtro sem rótulo (a entrada e a
    saída abertas que o MPV liga sozinho); aqui elas ganham ``[0:N]`` e
    ``[keytune_out]``.
    """
    text = str(filter_text or "").strip()
    if not text or text.startswith("[") or text.endswith("]"):
        raise ValueError("The filter graph must start and end with an unlabelled filter")
    return f"[0:{int(input_stream_index)}]{text}[{FILTER_OUTPUT_LABEL}]"


def filter_number(value: float) -> str:
    """O número como o Android escreve nos filtros: até 6 casas, sem zeros sobrando.

    ``1``, ``0.5``, ``1.25``, ``1.122462``: o valor exato do ``float`` arredondado
    a 6 casas (meio para o par), sem zeros à direita nem ponto sozinho, como o
    ``BigDecimal.setScale(6, HALF_EVEN).stripTrailingZeros()`` do Android.
    """
    rounded = Decimal(float(value)).quantize(Decimal("0.000001"), rounding=ROUND_HALF_EVEN)
    text = format(rounded.normalize(), "f")
    return "0" if text in ("-0", "") else text


def rubberband_filter(pitch_semitones: int = 0, speed: float = 1.0) -> str:
    """Um ``rubberband`` com o tom e a velocidade; vazio se nenhum muda.

    Sempre com ``tempo`` e ``pitch``, como no Android, para as duas cópias terem
    o mesmo filtro. ``pitchq=quality`` e ``channels=together`` são as escolhas
    para gravar um arquivo: o padrão do filtro favorece a velocidade de
    processamento e trata os canais separados, o que borra a imagem estéreo.
    """
    try:
        tempo = float(speed) if speed else 1.0
    except (TypeError, ValueError):
        tempo = 1.0
    if abs(tempo - 1.0) <= 1e-6:
        tempo = 1.0
    pitch = 2.0 ** (int(pitch_semitones or 0) / 12.0)
    if tempo == 1.0 and pitch == 1.0:
        return ""
    return f"rubberband=tempo={filter_number(tempo)}:pitch={filter_number(pitch)}:pitchq=quality:channels=together"


def _parse_gain_db(value):
    match = _GAIN_NUMBER.match(str(value or ""))
    if not match:
        return None
    try:
        gain = float(match.group(1).replace(",", "."))
    except ValueError:
        return None
    return gain if math.isfinite(gain) else None


def _parse_r128_db(value):
    try:
        return int(str(value).strip()) / 256.0 + _R128_TO_REPLAYGAIN_DB
    except (TypeError, ValueError):
        return None


def _parse_peak(value):
    try:
        peak = float(str(value).strip().replace(",", "."))
    except (TypeError, ValueError):
        return None
    return peak if math.isfinite(peak) and peak > 0 else None


# Abaixo disto o ganho arredondado a duas casas daria 0,00 dB.
_NO_GAIN_DB = 0.005


def replaygain_gain_db(info, mode):
    """O ganho em dB que o player daria a este arquivo no modo *mode*; None sem ganho.

    Como o MPV: sem o ganho da faixa o arquivo não tem ReplayGain; no modo por
    álbum vale o do álbum quando existe. O pico gravado limita o ganho para não
    estourar (a proteção contra clipping que o MPV liga por padrão). Um
    ganho que arredonda para 0,00 dB também conta como sem ganho.
    """
    mode = normalize_replaygain_mode(mode)
    if mode == REPLAYGAIN_OFF or info is None:
        return None
    gain = _parse_gain_db(info.tag("REPLAYGAIN_TRACK_GAIN"))
    peak = _parse_peak(info.tag("REPLAYGAIN_TRACK_PEAK"))
    if gain is None:
        gain = _parse_r128_db(info.tag("R128_TRACK_GAIN"))
        peak = None
    if gain is None:
        return None
    if mode == REPLAYGAIN_ALBUM:
        album_gain = _parse_gain_db(info.tag("REPLAYGAIN_ALBUM_GAIN"))
        if album_gain is not None:
            gain, peak = album_gain, _parse_peak(info.tag("REPLAYGAIN_ALBUM_PEAK"))
        else:
            album_r128 = _parse_r128_db(info.tag("R128_ALBUM_GAIN"))
            if album_r128 is not None:
                gain, peak = album_r128, None
    if peak is not None:
        gain = min(gain, -20.0 * math.log10(peak))
    # Um ganho que arredonda para 0,00 dB (comum quando o pico 1,0 corta um
    # ganho positivo) não muda o som: não conta como efeito.
    if abs(gain) < _NO_GAIN_DB:
        return None
    return round(gain, 2)


def _replaygain_in_graph(snapshot: EffectSnapshot, chosen, replaygain_db) -> bool:
    return (
        EFFECT_REPLAYGAIN in chosen
        and replaygain_db is not None
        and normalize_replaygain_mode(snapshot.replaygain_mode) != REPLAYGAIN_OFF
    )


def applied_effects(snapshot: EffectSnapshot, selected, *, replaygain_db=None) -> tuple[str, ...]:
    """Os efeitos escolhidos que de fato entram no filtro deste arquivo.

    É a seleção efetiva menos o ReplayGain quando o arquivo não tem um ganho
    que dê para usar (*replaygain_db* ``None``). O nome e o título da cópia
    vêm daqui, para não citarem um efeito que não foi aplicado.
    """
    chosen = effective_selection(snapshot, selected)
    return tuple(
        effect
        for effect in chosen
        if effect != EFFECT_REPLAYGAIN or _replaygain_in_graph(snapshot, chosen, replaygain_db)
    )


def build_filter_graph(snapshot: EffectSnapshot, selected, *, replaygain_db=None) -> str:
    """O filtro de áudio do FFmpeg com os efeitos escolhidos; vazio se nada muda o som.

    *replaygain_db* é o ganho do arquivo (``replaygain_gain_db``). Como no player,
    o ReplayGain só está ativo no retrato quando a mídia tem o ganho gravado, e
    aí a normalização não está (``active_effects``); o ganho vai no fim, depois
    do ``rubberband``, onde o MPV o aplica.
    Grafos com rótulos (8D, cinema) vêm sem a entrada e a saída ligadas: use
    ``is_complex_graph`` e ``wire_complex_graph``.
    """
    chosen = set(effective_selection(snapshot, selected))
    parts: list[str] = []
    if EFFECT_EQUALIZER in chosen:
        parts.extend(mpv_chain_to_ffmpeg(snapshot.equalizer_chain))
    if EFFECT_SPECIAL in chosen:
        parts.extend(mpv_chain_to_ffmpeg(build_mpv_effect_filter(snapshot.special_effect)))
    if EFFECT_NORMALIZATION in chosen:
        parts.extend(mpv_chain_to_ffmpeg(build_mpv_normalization_filter(True)))
    if EFFECT_COMPRESSOR in chosen:
        parts.extend(mpv_chain_to_ffmpeg(build_mpv_compressor_filter(snapshot.compressor_mode)))
    rubberband = rubberband_filter(
        snapshot.pitch_semitones if EFFECT_PITCH in chosen else 0,
        snapshot.speed if EFFECT_SPEED in chosen else 1.0,
    )
    if rubberband:
        parts.append(rubberband)
    if _replaygain_in_graph(snapshot, chosen, replaygain_db):
        parts.append(f"volume={float(replaygain_db):.2f}dB")
    return ",".join(part for part in parts if part)
