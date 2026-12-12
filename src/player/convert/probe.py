"""Leitura das faixas de uma mídia com o ffprobe."""

from __future__ import annotations

from dataclasses import dataclass
import json
import subprocess

from .. import process_control
from ..i18n import _


PROBE_TIMEOUT_SECONDS = 30
# Medir a taxa de bits lê o arquivo inteiro: um audiolivro longo leva mais.
MEASURE_TIMEOUT_SECONDS = 120


@dataclass(frozen=True, slots=True)
class StreamInfo:
    index: int
    codec_type: str
    codec_name: str
    # Capa embutida (imagem presa a um áudio), que não é vídeo de verdade.
    attached_pic: bool = False
    # Áudio: taxa de amostragem em Hz e taxa de bits em bits/s (0 se desconhecidas).
    sample_rate: int = 0
    bit_rate: int = 0
    # Formato das amostras (``s16``, ``s32p``, ``fltp``...) e bits úteis por amostra.
    sample_fmt: str = ""
    bits_per_raw_sample: int = 0


@dataclass(frozen=True, slots=True)
class MediaInfo:
    duration_seconds: float
    streams: tuple[StreamInfo, ...]
    # Taxa de bits do arquivo inteiro em bits/s (0 se desconhecida); inclui a
    # capa e o contêiner.
    bit_rate: int = 0
    # Tags do arquivo e das faixas de áudio, como pares (nome, valor); o nome
    # mantém a grafia original e a busca em ``tag`` ignora maiúsculas.
    tags: tuple[tuple[str, str], ...] = ()

    def tag(self, name: str) -> str:
        """Valor da tag *name* (sem diferenciar maiúsculas); vazio se não existe."""
        wanted = str(name or "").lower()
        for key, value in self.tags:
            if key.lower() == wanted:
                return value
        return ""

    @property
    def audio_streams(self):
        return tuple(stream for stream in self.streams if stream.codec_type == "audio")

    @property
    def video_streams(self):
        return tuple(
            stream for stream in self.streams if stream.codec_type == "video" and not stream.attached_pic
        )

    @property
    def cover_streams(self):
        return tuple(
            stream for stream in self.streams if stream.codec_type == "video" and stream.attached_pic
        )

    @property
    def subtitle_streams(self):
        return tuple(stream for stream in self.streams if stream.codec_type == "subtitle")


def parse_probe_output(text: str) -> MediaInfo:
    """Interpreta a saída JSON do ``ffprobe -show_streams -show_format``."""
    try:
        payload = json.loads(text)
    except (TypeError, ValueError) as exc:
        raise RuntimeError(_("Não foi possível ler as informações do arquivo.")) from exc
    if not isinstance(payload, dict):
        raise RuntimeError(_("Não foi possível ler as informações do arquivo."))

    streams = []
    stream_tags = []
    for raw_stream in payload.get("streams") or []:
        if not isinstance(raw_stream, dict):
            continue
        try:
            index = int(raw_stream.get("index"))
        except (TypeError, ValueError):
            continue
        disposition = raw_stream.get("disposition") or {}
        if not isinstance(disposition, dict):
            disposition = {}
        stream = StreamInfo(
            index=index,
            codec_type=str(raw_stream.get("codec_type") or ""),
            codec_name=str(raw_stream.get("codec_name") or ""),
            attached_pic=bool(disposition.get("attached_pic")),
            sample_rate=_positive_int(raw_stream.get("sample_rate")),
            bit_rate=_positive_int(raw_stream.get("bit_rate")),
            sample_fmt=str(raw_stream.get("sample_fmt") or ""),
            bits_per_raw_sample=_positive_int(raw_stream.get("bits_per_raw_sample")),
        )
        streams.append(stream)
        if stream.codec_type == "audio":
            stream_tags.append(raw_stream.get("tags"))

    raw_format = payload.get("format")
    if not isinstance(raw_format, dict):
        raw_format = {}
    duration = 0.0
    try:
        duration = float(raw_format.get("duration") or 0)
    except (TypeError, ValueError):
        duration = 0.0
    return MediaInfo(
        duration_seconds=max(0.0, duration),
        streams=tuple(streams),
        bit_rate=_positive_int(raw_format.get("bit_rate")),
        tags=_merge_tags(raw_format.get("tags"), *stream_tags),
    )


def _positive_int(value) -> int:
    """Inteiro positivo de um campo do ffprobe ("44100", "N/A", ausente...); 0 se não der."""
    try:
        number = int(float(str(value).strip()))
    except (TypeError, ValueError, OverflowError):
        return 0
    return max(0, number)


def _merge_tags(*sources) -> tuple[tuple[str, str], ...]:
    """Tags do arquivo e depois as das faixas, sem repetir nomes (a primeira vence)."""
    merged = []
    seen = set()
    for source in sources:
        if not isinstance(source, dict):
            continue
        for key, value in source.items():
            name = str(key or "")
            if not name or name.lower() in seen:
                continue
            seen.add(name.lower())
            merged.append((name, str(value if value is not None else "")))
    return tuple(merged)


def probe_media(ffprobe_path, source_path) -> MediaInfo:
    command = [
        str(ffprobe_path),
        "-v", "error",
        "-show_streams",
        "-show_format",
        "-of", "json",
        str(source_path),
    ]
    try:
        completed = subprocess.run(
            command,
            check=False,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=PROBE_TIMEOUT_SECONDS,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise RuntimeError(_("Não foi possível ler as informações do arquivo.")) from exc

    if completed.returncode != 0:
        raise RuntimeError(_("O arquivo não pôde ser lido. Ele pode estar corrompido ou em um formato sem suporte."))
    return parse_probe_output(completed.stdout)


def measure_stream_bit_rate(
    ffprobe_path, source_path, stream_index: int, duration_seconds: float, *, cancel_token=None
) -> int:
    """Taxa de bits real (bits/s) da faixa *stream_index*, somando os pacotes dela.

    Serve para o Opus e outros que não dizem a taxa no cabeçalho: a do arquivo
    inteiro contaria a capa e o contêiner. Devolve 0 se não der para medir,
    também quando o *cancel_token* é cancelado (o ffprobe morre na hora).
    """
    if duration_seconds <= 0:
        return 0
    command = [
        str(ffprobe_path),
        "-v", "error",
        "-select_streams", str(int(stream_index)),
        "-show_entries", "packet=size",
        "-of", "csv=p=0",
        str(source_path),
    ]
    try:
        completed = process_control.run_cancellable(
            command,
            timeout=MEASURE_TIMEOUT_SECONDS,
            cancel_token=cancel_token,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except (OSError, subprocess.TimeoutExpired):
        return 0
    if completed.returncode != 0:
        return 0
    total_bytes = sum(_positive_int(line.strip(" ,")) for line in completed.stdout.splitlines())
    if total_bytes <= 0:
        return 0
    return int(total_bytes * 8 / duration_seconds)
