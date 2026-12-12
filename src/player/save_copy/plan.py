"""Montagem, sem efeitos colaterais, do comando do FFmpeg que grava a cópia.

A cópia fica no formato e na qualidade da origem: mesma extensão e contêiner,
áudio recodificado com o mesmo codec (na mesma taxa de bits quando ele tem
perdas, e sem perdas quando a origem não tem) e na mesma taxa de amostragem.
A capa e as tags vêm junto; o título ganha o sufixo dos efeitos e as tags que
os efeitos tornam falsas (tonalidade, ReplayGain) saem.

Vídeo: a imagem é copiada como está, a menos que a velocidade mude; aí ela é
reajustada no tempo e recodificada, e as legendas e os capítulos ficam de
fora, porque os tempos deles deixariam de bater.

Várias faixas de áudio: só a primeira recebe os efeitos e vai para a cópia.
O MPV toca uma faixa por vez e misturar as outras sem efeito, ou repetir
a cadeia inteira em cada uma, deixaria a cópia diferente do que se ouviu.
"""

from __future__ import annotations

import os

from ..convert.options import DEFAULT_AUDIO_BITRATE
from ..convert.plan import base_command, reencode_video_args
from ..convert.probe import MediaInfo, StreamInfo
from ..i18n import _
from .capabilities import has_rubberband  # noqa: F401 - parte da API deste módulo
from .effects import (
    EFFECT_PITCH,
    EFFECT_SPEED,
    TIME_PITCH_EFFECTS,
    EffectSnapshot,
    effective_selection,
)
from .filters import (
    FILTER_OUTPUT_LABEL,
    applied_effects,
    build_filter_graph,
    is_complex_graph,
    replaygain_gain_db,
    wire_complex_graph,
)
from .naming import output_stem, title_with_suffix  # noqa: F401 - parte da API deste módulo


# Codificador do FFmpeg para cada codec de áudio de origem.
_AUDIO_ENCODERS = {
    "mp3": "libmp3lame",
    "aac": "aac",
    "opus": "libopus",
    "vorbis": "libvorbis",
    "flac": "flac",
    "alac": "alac",
    "ac3": "ac3",
    "eac3": "eac3",
    "mp2": "mp2",
    "wmav1": "wmav1",
    "wmav2": "wmav2",
    "wavpack": "wavpack",
    "tta": "tta",
}
_LOSSLESS_ENCODERS = frozenset({"flac", "alac", "wavpack", "tta"})
# Codecs sem perdas que o FFmpeg lê mas não grava: a cópia usa outro sem perdas.
_LOSSLESS_SOURCE_CODECS = frozenset({"ape", "wmalossless", "truehd", "mlp", "shorten", "tak"})
# Maior taxa de bits que cada codificador aceita; os demais vão até 512 kbps.
_MAX_BITRATE_KBPS = {"libmp3lame": 320, "mp2": 384, "ac3": 640, "wmav1": 320, "wmav2": 320}
_DEFAULT_MAX_BITRATE_KBPS = 512
_MIN_BITRATE_KBPS = 32

# Contêineres que o FFmpeg não sabe gravar: a cópia vai para outro.
_OUTPUT_EXTENSION_REPLACEMENTS = {"ape": "flac"}
# Extensões que o FFmpeg associaria a outro formato (``.m4v`` seria vídeo cru).
_FORCED_MUXERS = {"m4v": "mp4"}
_MP4_FAMILY = frozenset({"mp4", "m4a", "m4v", "mov"})
_COVER_CAPABLE_EXTENSIONS = frozenset({"mp3", "m4a", "flac"})
# Onde a etiqueta da tag fica na faixa e não no arquivo (comentários Vorbis).
_STREAM_TAGGED_EXTENSIONS = frozenset({"ogg", "oga", "opus"})

# Substitutos quando o codec da origem não tem codificador.
_LOSSLESS_FALLBACKS = {
    "m4a": "alac",
    "mp4": "alac",
    "m4v": "alac",
    "mov": "alac",
    "mkv": "flac",
    "mka": "flac",
    "flac": "flac",
    "ogg": "flac",
    "oga": "flac",
}
_LOSSY_FALLBACKS = {
    "mp3": "libmp3lame",
    "avi": "libmp3lame",
    "ogg": "libvorbis",
    "oga": "libvorbis",
    "ogv": "libvorbis",
    "opus": "libopus",
    "webm": "libopus",
    "wma": "wmav2",
    "wmv": "wmav2",
    "ac3": "ac3",
    "mpg": "mp2",
    "mpeg": "mp2",
}
_DEFAULT_LOSSY_FALLBACK = "aac"

# Recodificação da imagem quando a velocidade muda, onde a do conversor não serve.
_VIDEO_ENCODERS = {
    "ogv": ("libvpx", "-crf", "10", "-b:v", "4M"),
    "mpg": ("mpeg2video", "-q:v", "2"),
    "mpeg": ("mpeg2video", "-q:v", "2"),
    "wmv": ("wmv2", "-q:v", "2"),
}
# Legendas que cada contêiner guarda copiadas; None guarda qualquer uma.
_SUBTITLE_CODECS = {
    "mkv": None,
    "mka": None,
    "mp4": {"mov_text"},
    "m4v": {"mov_text"},
    "mov": {"mov_text"},
    "webm": {"webvtt"},
}

# Tags que deixam de valer: a tonalidade quando o tom muda, o ReplayGain
# quando o volume ou o timbre mudam.
_KEY_TAGS = ("TKEY", "initialkey", "key")
_REPLAYGAIN_TAGS = (
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
    "REPLAYGAIN_ALBUM_GAIN",
    "REPLAYGAIN_ALBUM_PEAK",
    "R128_TRACK_GAIN",
    "R128_ALBUM_GAIN",
)


def _extension(path) -> str:
    return os.path.splitext(str(path or ""))[1].lstrip(".").lower()


def output_extension(source_path, info: MediaInfo | None = None) -> str:
    """Extensão da cópia: a da origem, salvo os contêineres que o FFmpeg não grava."""
    extension = _extension(source_path)
    if not extension:
        return "mkv" if info is not None and info.video_streams else "mka"
    return _OUTPUT_EXTENSION_REPLACEMENTS.get(extension, extension)


def first_audio_stream(info: MediaInfo) -> StreamInfo:
    audio_streams = info.audio_streams
    if not audio_streams:
        raise RuntimeError(_("Este arquivo não tem faixa de áudio para aplicar os efeitos."))
    return audio_streams[0]


def _is_lossless_source(codec_name: str) -> bool:
    return (
        codec_name in _LOSSLESS_ENCODERS
        or codec_name in _LOSSLESS_SOURCE_CODECS
        or codec_name.startswith("pcm_")
    )


def audio_encoder_for(stream: StreamInfo, extension: str) -> str:
    """Codificador do FFmpeg para regravar *stream* no contêiner *extension*."""
    codec = str(stream.codec_name or "").lower()
    if codec.startswith("pcm_"):
        return codec
    encoder = _AUDIO_ENCODERS.get(codec)
    if encoder:
        return encoder
    if _is_lossless_source(codec) and extension in _LOSSLESS_FALLBACKS:
        return _LOSSLESS_FALLBACKS[extension]
    return _LOSSY_FALLBACKS.get(extension, _DEFAULT_LOSSY_FALLBACK)


def _is_lossless_encoder(encoder: str) -> bool:
    return encoder in _LOSSLESS_ENCODERS or encoder.startswith("pcm_")


def audio_bitrate_kbps(stream: StreamInfo, info: MediaInfo, encoder: str) -> int:
    """Taxa de bits da cópia: a da faixa; sem ela, a do arquivo (se ele só tem som)."""
    bit_rate = stream.bit_rate
    if not bit_rate and not info.video_streams:
        bit_rate = info.bit_rate
    if not bit_rate:
        kbps = DEFAULT_AUDIO_BITRATE
    else:
        kbps = int(round(bit_rate / 1000))
    maximum = _MAX_BITRATE_KBPS.get(encoder, _DEFAULT_MAX_BITRATE_KBPS)
    return max(_MIN_BITRATE_KBPS, min(maximum, kbps))


def _audio_codec_args(stream: StreamInfo, info: MediaInfo, extension: str) -> list[str]:
    encoder = audio_encoder_for(stream, extension)
    arguments = ["-c:a", encoder]
    if _is_lossless_encoder(encoder):
        # Mesmo codec da origem: as mesmas amostras (16 ou 24 bits), sem inflar o arquivo.
        if not encoder.startswith("pcm_") and encoder == stream.codec_name and stream.sample_fmt:
            arguments.extend(("-sample_fmt", stream.sample_fmt))
            if stream.bits_per_raw_sample:
                arguments.extend(("-bits_per_raw_sample", str(stream.bits_per_raw_sample)))
    else:
        arguments.extend(("-b:a", f"{audio_bitrate_kbps(stream, info, encoder)}k"))
    # Os efeitos 8D e cinema trabalham em 48 kHz e o rubberband não muda a
    # taxa: a saída volta à da origem. O Opus fica nos 48 kHz dele.
    if stream.sample_rate and encoder != "libopus":
        arguments.extend(("-ar", str(stream.sample_rate)))
    return arguments


def _video_codec_args(info: MediaInfo, extension: str, speed: float | None) -> list[str]:
    if speed is None:
        arguments = ["-c:v", "copy"]
        # O Apple/QuickTime só reconhece HEVC marcado como hvc1.
        if extension in _MP4_FAMILY and any(stream.codec_name == "hevc" for stream in info.video_streams):
            arguments.extend(("-tag:v", "hvc1"))
        return arguments
    encoder, *encoder_args = _VIDEO_ENCODERS.get(extension) or reencode_video_args(extension)
    return ["-filter:v", f"setpts=PTS/{float(speed):.6g}", "-c:v", encoder, *encoder_args]


def _kept_subtitles(info: MediaInfo, extension: str) -> list[StreamInfo]:
    if extension not in _SUBTITLE_CODECS:
        return []
    allowed = _SUBTITLE_CODECS[extension]
    return [stream for stream in info.subtitle_streams if allowed is None or stream.codec_name in allowed]


def _metadata_args(extension: str, audio_stream: StreamInfo, title, chosen, loudness_changed: bool) -> list[str]:
    arguments = ["-map_metadata", "0", "-map_metadata:s:a:0", f"0:s:{audio_stream.index}"]
    if EFFECT_SPEED in chosen:
        # Os capítulos marcam tempos da origem, que não valem mais.
        arguments.extend(("-map_chapters", "-1"))

    def set_tag(name, value):
        arguments.extend(("-metadata", f"{name}={value}"))
        # Nos comentários Vorbis a tag fica na faixa; apagar nela nunca cria nada.
        if value == "" or extension in _STREAM_TAGGED_EXTENSIONS:
            arguments.extend(("-metadata:s:a:0", f"{name}={value}"))

    if title:
        set_tag("title", title)
    if EFFECT_PITCH in chosen:
        for name in _KEY_TAGS:
            set_tag(name, "")
    if loudness_changed:
        for name in _REPLAYGAIN_TAGS:
            set_tag(name, "")
    return arguments


def build_save_copy_command(
    ffmpeg_path,
    source_path,
    info: MediaInfo,
    snapshot: EffectSnapshot,
    selected,
    output_path,
    *,
    title=None,
) -> list[str]:
    """O comando do FFmpeg que grava em *output_path* a cópia com os efeitos escolhidos.

    Levanta ``ValueError`` quando nenhum efeito escolhido muda o som deste
    arquivo (seleção vazia, ou só o ReplayGain num arquivo sem ele).
    """
    if not effective_selection(snapshot, selected):
        raise ValueError("No active effect was selected for the copy")
    audio_stream = first_audio_stream(info)
    replaygain_db = replaygain_gain_db(info, snapshot.replaygain_mode)
    chosen = applied_effects(snapshot, selected, replaygain_db=replaygain_db)
    filter_text = build_filter_graph(snapshot, chosen, replaygain_db=replaygain_db)
    if not filter_text:
        raise ValueError("The selected effects do not change this file")

    extension = _extension(output_path) or output_extension(source_path, info)
    speed = float(snapshot.speed) if EFFECT_SPEED in chosen else None

    command = [*base_command(ffmpeg_path), "-i", str(source_path)]
    complex_graph = is_complex_graph(filter_text)
    if complex_graph:
        command.extend(("-filter_complex", wire_complex_graph(filter_text, audio_stream.index)))

    for stream in info.video_streams:
        command.extend(("-map", f"0:{stream.index}"))
    if complex_graph:
        command.extend(("-map", f"[{FILTER_OUTPUT_LABEL}]"))
    else:
        command.extend(("-map", f"0:{audio_stream.index}", "-af", filter_text))

    is_video = bool(info.video_streams)
    has_cover = not is_video and extension in _COVER_CAPABLE_EXTENSIONS and bool(info.cover_streams)
    if has_cover:
        command.extend(("-map", f"0:{info.cover_streams[0].index}"))
    subtitles = [] if speed is not None else _kept_subtitles(info, extension)
    for stream in subtitles:
        command.extend(("-map", f"0:{stream.index}"))
    if extension in ("mkv", "mka"):
        # Fontes das legendas e capas do Matroska são anexos.
        command.extend(("-map", "0:t?", "-c:t", "copy"))

    if is_video:
        command.extend(_video_codec_args(info, extension, speed))
    elif has_cover:
        command.extend(("-c:v", "copy", "-disposition:v:0", "attached_pic"))
    command.extend(_audio_codec_args(audio_stream, info, extension))
    if subtitles:
        command.extend(("-c:s", "copy"))

    loudness_changed = bool(
        build_filter_graph(
            snapshot,
            [effect for effect in chosen if effect not in TIME_PITCH_EFFECTS],
            replaygain_db=replaygain_db,
        )
    )
    command.extend(_metadata_args(extension, audio_stream, title, chosen, loudness_changed))
    if extension == "mp3":
        command.extend(("-id3v2_version", "3"))
    if extension in _MP4_FAMILY:
        command.extend(("-movflags", "+faststart"))
    if extension in _FORCED_MUXERS:
        command.extend(("-f", _FORCED_MUXERS[extension]))
    command.append(str(output_path))
    return command
