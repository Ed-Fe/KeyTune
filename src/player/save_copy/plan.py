"""Montagem, sem efeitos colaterais, do comando do FFmpeg que grava a cópia.

A cópia fica no formato e na qualidade da origem: mesma extensão e contêiner,
áudio recodificado com o mesmo codec (na mesma taxa de bits quando ele tem
perdas, e sem perdas quando a origem não tem) e na mesma taxa de amostragem.
Um áudio sem perdas que o contêiner da origem não sabe guardar (WMA Lossless,
TrueHD...) vai para um FLAC, nunca para um codec com perdas.
A capa e as tags vêm junto; o título ganha o sufixo dos efeitos e as tags que
os efeitos tornam falsas (tonalidade, ReplayGain) saem. No Matroska a capa é um
anexo, que o runner extrai e este comando anexa de novo; no Ogg ela é um
comentário que o FFmpeg não grava, e o runner a copia depois (``ogg_cover``).

Vídeo: a imagem é copiada como está, a menos que a velocidade mude; aí ela é
reajustada no tempo e recodificada, e as legendas e os capítulos ficam de
fora, porque os tempos deles deixariam de bater.

Várias faixas de áudio: só a primeira recebe os efeitos e vai para a cópia.
O MPV toca uma faixa por vez e misturar as outras sem efeito, ou repetir
a cadeia inteira em cada uma, deixaria a cópia diferente do que se ouviu.
"""

from __future__ import annotations

from dataclasses import dataclass
import os

from ..convert.options import DEFAULT_AUDIO_BITRATE
from ..convert.plan import base_command, reencode_video_args
from ..convert.probe import MediaInfo, StreamInfo
from ..i18n import _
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
_LOSSLESS_SOURCE_CODECS = frozenset({"ape", "wmalossless", "truehd", "mlp", "shorten", "tak", "mp4als"})
# Maior taxa de bits que cada codificador aceita; os demais vão até 512 kbps.
_MAX_BITRATE_KBPS = {"libmp3lame": 320, "mp2": 384, "ac3": 640, "wmav1": 320, "wmav2": 320}
_DEFAULT_MAX_BITRATE_KBPS = 512
_MIN_BITRATE_KBPS = 32
# Taxas comuns, para onde vai uma taxa medida ou tirada do arquivo inteiro.
# A lista e a folga são as mesmas do KeyTune para Android: mudar aqui é mudar lá.
_COMMON_BITRATES_KBPS = (32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640)
# Folga para cima ao arredondar: a variação de um VBR e o resto do contêiner.
# Uma taxa comum vale se não passa da medida vezes 1,03.
_BITRATE_SNAP_TOLERANCE = 1.03

# Contêineres que o FFmpeg não sabe gravar: a cópia vai para outro.
_OUTPUT_EXTENSION_REPLACEMENTS = {"ape": "flac"}
# Para onde vai um áudio sem perdas que o contêiner da origem não guarda.
_LOSSLESS_AUDIO_EXTENSION = "flac"
_LOSSLESS_VIDEO_EXTENSION = "mkv"
# Extensões que o FFmpeg associaria a outro formato (``.m4v`` seria vídeo cru).
_FORCED_MUXERS = {"m4v": "mp4"}
_MP4_FAMILY = frozenset({"mp4", "m4a", "m4v", "mov"})
_COVER_CAPABLE_EXTENSIONS = frozenset({"mp3", "m4a", "m4b", "mp4", "flac"})
# Capas que todo contêiner acima aceita copiadas; as outras viram JPEG.
_COPYABLE_COVER_CODECS = frozenset({"mjpeg", "png"})
# No Matroska a capa é um anexo, com o tipo MIME e o nome do arquivo.
_MATROSKA_EXTENSIONS = frozenset({"mkv", "mka"})
_COVER_ATTACHMENT_TYPES = {
    "mjpeg": ("image/jpeg", "cover.jpg"),
    "png": ("image/png", "cover.png"),
    "bmp": ("image/bmp", "cover.bmp"),
    "gif": ("image/gif", "cover.gif"),
    "webp": ("image/webp", "cover.webp"),
}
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
    """Extensão da cópia: a da origem, salvo os contêineres que o FFmpeg não grava.

    Também muda quando o áudio da origem é sem perdas e o contêiner dela só
    guardaria um substituto com perdas: aí a cópia vira FLAC (ou MKV com vídeo).
    """
    extension = _extension(source_path)
    if not extension:
        return "mkv" if info is not None and info.video_streams else "mka"
    extension = _OUTPUT_EXTENSION_REPLACEMENTS.get(extension, extension)
    if info is not None and info.audio_streams:
        stream = info.audio_streams[0]
        codec = str(stream.codec_name or "").lower()
        if _is_lossless_source(codec) and not _is_lossless_encoder(audio_encoder_for(stream, extension)):
            return _LOSSLESS_VIDEO_EXTENSION if info.video_streams else _LOSSLESS_AUDIO_EXTENSION
    return extension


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


def snap_bitrate_kbps(kbps: float) -> int:
    """A maior taxa comum que não passa de *kbps* (com uma folga de 3%).

    Uma taxa medida ou tirada do arquivo nunca é redonda; arredondar para cima
    inflaria a cópia sem ganho de qualidade.
    """
    candidates = [rate for rate in _COMMON_BITRATES_KBPS if rate <= kbps * _BITRATE_SNAP_TOLERANCE]
    return candidates[-1] if candidates else int(round(kbps))


def audio_bitrate_kbps(stream: StreamInfo, info: MediaInfo, encoder: str, measured_bit_rate: int = 0) -> int:
    """Taxa de bits da cópia: a da faixa; sem ela, a medida ou a do arquivo.

    O Opus não diz a taxa no cabeçalho. Para um arquivo só de som vale então
    *measured_bit_rate*, a soma dos pacotes da faixa (o runner mede), e por
    último a do arquivo inteiro, que conta a capa e o contêiner; as duas
    descem para a taxa comum logo abaixo.
    """
    bit_rate = stream.bit_rate
    if bit_rate:
        kbps = int(round(bit_rate / 1000))
    else:
        fallback = 0 if info.video_streams else (measured_bit_rate or info.bit_rate)
        kbps = snap_bitrate_kbps(fallback / 1000) if fallback else DEFAULT_AUDIO_BITRATE
    maximum = _MAX_BITRATE_KBPS.get(encoder, _DEFAULT_MAX_BITRATE_KBPS)
    return max(_MIN_BITRATE_KBPS, min(maximum, kbps))


def needs_measured_bit_rate(info: MediaInfo, extension: str) -> bool:
    """Se vale medir a taxa da faixa: arquivo só de som, sem taxa no cabeçalho, cópia com perdas."""
    if info.video_streams or not info.audio_streams:
        return False
    stream = info.audio_streams[0]
    return not stream.bit_rate and not _is_lossless_encoder(audio_encoder_for(stream, extension))


def _audio_codec_args(stream: StreamInfo, info: MediaInfo, extension: str, measured_bit_rate: int = 0) -> list[str]:
    encoder = audio_encoder_for(stream, extension)
    arguments = ["-c:a", encoder]
    if _is_lossless_encoder(encoder):
        # Mesmo codec da origem: as mesmas amostras (16 ou 24 bits), sem inflar o arquivo.
        if not encoder.startswith("pcm_") and encoder == stream.codec_name and stream.sample_fmt:
            arguments.extend(("-sample_fmt", stream.sample_fmt))
            if stream.bits_per_raw_sample:
                arguments.extend(("-bits_per_raw_sample", str(stream.bits_per_raw_sample)))
    else:
        arguments.extend(("-b:a", f"{audio_bitrate_kbps(stream, info, encoder, measured_bit_rate)}k"))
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


@dataclass(frozen=True, slots=True)
class CoverAttachment:
    """Capa do Matroska já extraída para *path*, para anexar à cópia."""

    path: str
    mimetype: str
    filename: str


def matroska_cover_stream(info: MediaInfo, extension: str) -> StreamInfo | None:
    """A capa que vai como anexo para uma cópia Matroska; None se não há ou não cabe."""
    if extension not in _MATROSKA_EXTENSIONS:
        return None
    for stream in info.cover_streams:
        if stream.codec_name in _COVER_ATTACHMENT_TYPES:
            return stream
    return None


def cover_attachment_for(stream: StreamInfo, path) -> CoverAttachment:
    mimetype, filename = _COVER_ATTACHMENT_TYPES[stream.codec_name]
    return CoverAttachment(path=str(path), mimetype=mimetype, filename=filename)


def extract_cover_bytes_command(ffmpeg_path, source_path, cover_stream: StreamInfo, target_path) -> list[str]:
    """Copia os bytes da capa *cover_stream*, como estão, para *target_path*."""
    return [
        *base_command(ffmpeg_path),
        "-i", str(source_path),
        "-map", f"0:{cover_stream.index}",
        "-c", "copy",
        "-f", "data",
        str(target_path),
    ]


def _cover_codec_args(cover: StreamInfo) -> list[str]:
    # O MP4 não aceita GIF nem WebP como capa: o que não é JPEG nem PNG vira JPEG.
    if cover.codec_name in _COPYABLE_COVER_CODECS:
        arguments = ["-c:v", "copy"]
    else:
        arguments = ["-c:v", "mjpeg", "-q:v", "2"]
    arguments.extend(("-disposition:v:0", "attached_pic"))
    return arguments


def _metadata_args(
    extension: str, audio_stream: StreamInfo, title, chosen, loudness_changed: bool, other_streams=()
) -> list[str]:
    """Tags do arquivo e das faixas. *other_streams* são pares (faixa da cópia, índice na origem).

    Mapear as tags de uma faixa desliga a cópia automática das outras; por isso
    cada faixa copiada recebe as suas (o idioma da legenda, o tipo MIME de um
    anexo, sem o qual o Matroska nem grava o arquivo).
    """
    arguments = ["-map_metadata", "0", "-map_metadata:s:a:0", f"0:s:{audio_stream.index}"]
    for output_spec, source_index in other_streams:
        arguments.extend((f"-map_metadata:s:{output_spec}", f"0:s:{source_index}"))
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
    measured_bit_rate: int = 0,
    cover_attachment: CoverAttachment | None = None,
) -> list[str]:
    """O comando do FFmpeg que grava em *output_path* a cópia com os efeitos escolhidos.

    *output_path* é o temporário que o runner acabou de criar: o comando o
    sobrescreve. *measured_bit_rate* é a taxa medida da faixa, para quem não a
    diz no cabeçalho; *cover_attachment*, a capa a anexar num Matroska.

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

    command = [*base_command(ffmpeg_path), "-y", "-i", str(source_path)]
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
    cover = None
    if not is_video and extension in _COVER_CAPABLE_EXTENSIONS and info.cover_streams:
        cover = info.cover_streams[0]
    if cover is not None:
        command.extend(("-map", f"0:{cover.index}"))
    subtitles = [] if speed is not None else _kept_subtitles(info, extension)
    for stream in subtitles:
        command.extend(("-map", f"0:{stream.index}"))
    attachments = []
    if extension in _MATROSKA_EXTENSIONS:
        # Fontes das legendas e capas do Matroska são anexos.
        attachments = [stream for stream in info.streams if stream.codec_type == "attachment"]
        command.extend(("-map", "0:t?", "-c:t", "copy"))
        if cover_attachment is not None:
            # O anexo novo vem depois dos que a origem já tinha.
            attachment = f"s:t:{len(attachments)}"
            command.extend((
                "-attach", cover_attachment.path,
                f"-metadata:{attachment}", f"mimetype={cover_attachment.mimetype}",
                f"-metadata:{attachment}", f"filename={cover_attachment.filename}",
            ))

    if is_video:
        command.extend(_video_codec_args(info, extension, speed))
    elif cover is not None:
        command.extend(_cover_codec_args(cover))
    command.extend(_audio_codec_args(audio_stream, info, extension, measured_bit_rate))
    if subtitles:
        command.extend(("-c:s", "copy"))

    loudness_changed = bool(
        build_filter_graph(
            snapshot,
            [effect for effect in chosen if effect not in TIME_PITCH_EFFECTS],
            replaygain_db=replaygain_db,
        )
    )
    other_streams = [(f"v:{position}", stream.index) for position, stream in enumerate(info.video_streams)]
    if cover is not None:
        other_streams.append(("v:0", cover.index))
    other_streams.extend((f"s:{position}", stream.index) for position, stream in enumerate(subtitles))
    other_streams.extend((f"t:{position}", stream.index) for position, stream in enumerate(attachments))
    command.extend(_metadata_args(extension, audio_stream, title, chosen, loudness_changed, other_streams))
    if extension == "mp3":
        command.extend(("-id3v2_version", "3"))
    if extension in _MP4_FAMILY:
        command.extend(("-movflags", "+faststart"))
    if extension in _FORCED_MUXERS:
        command.extend(("-f", _FORCED_MUXERS[extension]))
    command.append(str(output_path))
    return command
