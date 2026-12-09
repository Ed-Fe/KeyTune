"""Amplificação acima de 100%, limitada pelo pico de cada faixa.

O volume de 0 a 100% continua sendo a propriedade ``volume`` do MPV, como
sempre. O que passa de 100% vira um filtro ``volume`` no começo da cadeia
``af``: ele vê o pico do arquivo, antes do equalizador, da normalização e do
compressor. O limitador do compressor, quando está ligado, continua por último.

O ganho linear desse filtro obedece ``ganho * pico <= 1``. Uma faixa com pico
baixo aceita os 150% pedidos; uma que já encosta em 0 dBFS fica em 100%. Sem
pico nenhum (nem tag, nem medição), o filtro não entra: é o caminho seguro.

O pico vem, nesta ordem, da track-list do MPV (``replaygain-track-peak``, que
também cobre ``R128_TRACK_PEAK`` quando o MPV a expõe), do cache em
``volume_peaks.json`` ao lado da sessão, ou de uma passagem do ``ffmpeg`` com
``volumedetect``. A medição só roda em arquivo local, uma vez, fora da
interface. Rádio, YouTube e qualquer mídia sem pico ficam sem amplificação
extra. Se o ReplayGain está ligado, o pico usado é o da faixa depois do ganho
que o MPV vai aplicar, senão os dois ganhos somados estourariam.
"""

from __future__ import annotations

import math
import os
import re
import subprocess

from .i18n import _
from .replaygain import split_filter_chain


VOLUME_UNITY_PERCENT = 100
MIN_VOLUME_BOOST_LIMIT = 100
MAX_VOLUME_BOOST_LIMIT = 200
DEFAULT_VOLUME_BOOST_LIMIT = 200
VOLUME_BOOST_LABEL = "volume_boost"
PEAK_CACHE_LIMIT = 400

_MAX_VOLUME_DB = re.compile(r"max_volume:\s*(-?(?:\d+(?:\.\d*)?|\.\d+))\s*dB", re.IGNORECASE)


def normalize_volume_boost_limit(value, fallback=DEFAULT_VOLUME_BOOST_LIMIT):
    try:
        limit = int(value)
    except (TypeError, ValueError):
        limit = int(fallback)
    return max(MIN_VOLUME_BOOST_LIMIT, min(MAX_VOLUME_BOOST_LIMIT, limit))


def volume_boost_limit(settings):
    return normalize_volume_boost_limit(getattr(settings, "volume_boost_limit", DEFAULT_VOLUME_BOOST_LIMIT))


def clamp_user_volume(volume, limit=DEFAULT_VOLUME_BOOST_LIMIT):
    """Volume do usuário, de 0 até o teto de amplificação (100 a 200)."""
    try:
        number = int(volume)
    except (TypeError, ValueError):
        number = 0
    return max(0, min(normalize_volume_boost_limit(limit), number))


def _positive_float(value):
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(number) or number <= 0:
        return None
    return number


def safe_boost_gain(peak, volume_percent):
    """Ganho linear do filtro para *volume_percent* e o *peak* da faixa (0 a 1).

    Até 100% o ganho é 1: quem manda é o volume do MPV. Sem pico utilizável,
    também fica em 1. Com pico, nunca passa de ``1 / pico``.
    """
    try:
        volume = float(volume_percent)
    except (TypeError, ValueError):
        return 1.0
    if not math.isfinite(volume) or volume <= VOLUME_UNITY_PERCENT:
        return 1.0
    requested = volume / VOLUME_UNITY_PERCENT
    numeric_peak = _positive_float(peak)
    if numeric_peak is None or numeric_peak >= 1.0:
        return 1.0
    headroom = 1.0 / numeric_peak
    return requested if requested < headroom else headroom


def peak_limits_boost(peak, volume_percent):
    """Se o pico da faixa segurou o ganho abaixo do volume pedido."""
    try:
        volume = float(volume_percent)
    except (TypeError, ValueError):
        return False
    if not math.isfinite(volume) or volume <= VOLUME_UNITY_PERCENT:
        return False
    numeric_peak = _positive_float(peak)
    if numeric_peak is None:
        return False
    return safe_boost_gain(numeric_peak, volume) + 1e-6 < volume / VOLUME_UNITY_PERCENT


def describe_volume(volume, peak, *, peak_known):
    """Frase do volume para o leitor de tela. Até 100% é só o número, como antes."""
    try:
        number = int(volume)
    except (TypeError, ValueError):
        number = 0
    if number <= VOLUME_UNITY_PERCENT:
        return f"{number}%."
    text = _("Volume amplificado: {volume}%.").format(volume=number)
    if not peak_known:
        return text
    if peak is None:
        return f"{text} {_('Sem o pico desta faixa, a amplificação fica em 100%.')}"
    if peak_limits_boost(peak, number):
        return f"{text} {_('O pico desta faixa não permite mais amplificação.')}"
    return text


def peak_limit_message():
    return _("O pico desta faixa não permite mais amplificação.")


def unknown_peak_message():
    return _("Sem o pico desta faixa, a amplificação fica em 100%.")


def volume_boost_filter(gain):
    """Filtro do MPV; vazio em ganho 1, para a cadeia de 0 a 100% não mudar."""
    try:
        numeric = float(gain)
    except (TypeError, ValueError):
        return ""
    if not math.isfinite(numeric) or numeric <= 1.000001:
        return ""
    return f"@{VOLUME_BOOST_LABEL}:lavfi=[volume={numeric:.6f}]"


def strip_volume_boost(chain):
    return ",".join(
        part for part in split_filter_chain(chain) if not str(part).startswith(f"@{VOLUME_BOOST_LABEL}:")
    )


def chain_with_volume_boost(chain, gain):
    """O boost entra na frente: o pico medido é o do arquivo, não o do equalizador."""
    segment = volume_boost_filter(gain)
    base = strip_volume_boost(chain)
    if not segment:
        return base
    if not base:
        return segment
    return f"{segment},{base}"


def _selected_audio_track(track_list):
    if not isinstance(track_list, (list, tuple)):
        return None
    audio_tracks = [track for track in track_list if isinstance(track, dict) and track.get("type") == "audio"]
    selected = [track for track in audio_tracks if track.get("selected")]
    if selected:
        return selected[0]
    if audio_tracks:
        return audio_tracks[0]
    return None


def peak_from_track_list(track_list, replaygain_mode="no"):
    """Pico linear da faixa de áudio, ou ``None`` se a tag não está na track-list.

    Com ReplayGain em ``track`` ou ``album``, multiplica pelo ganho que o MPV
    aplica. O modo ``album`` usa o pico e o ganho do álbum quando existem.
    """
    track = _selected_audio_track(track_list)
    if track is None:
        return None
    track_peak = _positive_float(track.get("replaygain-track-peak"))
    album_peak = _positive_float(track.get("replaygain-album-peak"))
    track_gain = _finite_float(track.get("replaygain-track-gain"))
    album_gain = _finite_float(track.get("replaygain-album-gain"))
    mode = str(replaygain_mode or "no")
    peak = track_peak
    gain_db = track_gain
    if mode == "album" and album_gain is not None:
        gain_db = album_gain
        if album_peak is not None:
            peak = album_peak
    if peak is None:
        return None
    if mode in {"track", "album"} and gain_db is not None:
        peak *= 10 ** (gain_db / 20.0)
    if not math.isfinite(peak) or peak <= 0:
        return None
    return peak


def _finite_float(value):
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(number):
        return None
    return number


def peak_from_volumedetect(text):
    """Pico linear a partir do ``max_volume`` do filtro ``volumedetect``."""
    match = _MAX_VOLUME_DB.search(str(text or ""))
    if match is None:
        return None
    try:
        decibels = float(match.group(1))
    except ValueError:
        return None
    if not math.isfinite(decibels):
        return None
    if decibels >= 0:
        return 1.0
    return 10 ** (decibels / 20.0)


def is_local_media_file(path):
    text = str(path or "").strip()
    if not text or "://" in text:
        return False
    return os.path.isfile(text)


def file_peak_identity(path):
    """Chave do cache: caminho, tamanho e data. Um arquivo regravado mede de novo."""
    if not is_local_media_file(path):
        return None
    try:
        stat = os.stat(path)
    except OSError:
        return None
    return f"{os.path.normcase(os.path.abspath(path))}|{stat.st_size}|{getattr(stat, 'st_mtime_ns', int(stat.st_mtime * 1e9))}"


def cached_file_peak(path):
    identity = file_peak_identity(path)
    if identity is None:
        return None
    from .session import load_volume_peak_cache

    return _positive_float(load_volume_peak_cache().get(identity))


def remember_file_peak(path, peak):
    identity = file_peak_identity(path)
    numeric = _positive_float(peak)
    if identity is None or numeric is None:
        return
    from .session import load_volume_peak_cache, save_volume_peak_cache

    entries = load_volume_peak_cache()
    entries.pop(identity, None)
    entries[identity] = numeric
    while len(entries) > PEAK_CACHE_LIMIT:
        entries.pop(next(iter(entries)))
    save_volume_peak_cache(entries)


def measure_file_peak(path):
    """Pico do arquivo local com ``ffmpeg -af volumedetect``. ``None`` sem ffmpeg ou sem leitura."""
    if not is_local_media_file(path):
        return None
    from .download.ffmpeg import FFMPEG_EXECUTABLE_NAME, find_ffmpeg_directory

    directory = find_ffmpeg_directory()
    if directory is None:
        return None
    command = [
        str(directory / FFMPEG_EXECUTABLE_NAME),
        "-hide_banner",
        "-nostats",
        "-i",
        str(path),
        "-map",
        "0:a:0",
        "-af",
        "volumedetect",
        "-f",
        "null",
        "-",
    ]
    try:
        completed = subprocess.run(
            command,
            capture_output=True,
            timeout=180,
            check=False,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    error_text = completed.stderr.decode("utf-8", errors="replace") if isinstance(completed.stderr, bytes) else str(completed.stderr or "")
    return peak_from_volumedetect(error_text)
