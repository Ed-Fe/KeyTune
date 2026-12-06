"""Montagem, sem efeitos colaterais, do que o yt-dlp deve baixar.

Traduz a escolha do usuário (áudio ou vídeo, qualidade, taxa de amostragem) em
seletor de formato e argumentos de pós-processamento. Sempre que a qualidade
pedida não existir, o seletor cai para a melhor disponível ("qualidade
original"), e quando falta FFmpeg o plano recua para o que o yt-dlp consegue
entregar sozinho.
"""

from __future__ import annotations

import os
from dataclasses import dataclass, replace
from urllib.parse import parse_qs, urlparse

from ..i18n import _
from ..library.playlist_io import is_playlist_source
from ..podcasts.media import is_podcast_media, podcast_enclosure_url
from ..radio.media import is_radio_media
from .options import (
    AUDIO_QUALITY_SPECS,
    DOWNLOAD_KIND_VIDEO,
    SAMPLE_RATE_ORIGINAL,
    VIDEO_QUALITY_BEST,
)


YOUTUBE_HOSTS = frozenset(
    {"youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be"}
)


@dataclass(frozen=True, slots=True)
class DownloadChoice:
    kind: str
    audio_quality: str
    video_quality: str
    sample_rate: int
    directory: str
    number_playlist: bool = False
    name_pattern: str = ""


@dataclass(frozen=True, slots=True)
class DownloadPlan:
    format_selector: str
    arguments: tuple[str, ...]
    needs_ffmpeg: bool
    # O que o usuário pediu exigia FFmpeg, mas ele não está disponível.
    reduced_without_ffmpeg: bool


def is_youtube_url(url) -> bool:
    return (urlparse(str(url or "").strip()).netloc or "").lower() in YOUTUBE_HOSTS


def download_source_url(media_path) -> str:
    """Devolve a URL baixável de uma mídia remota ou vazio se não houver.

    Do YouTube só aceita um vídeo individual: listas, buscas e referências
    internas (``ytmusic://``) não são baixadas, para nunca puxar uma playlist
    inteira sem o usuário pedir. De outros sites vale o endereço como está,
    menos as rádios (um stream que não termina) e os arquivos de playlist.
    """
    normalized = str(media_path or "").strip()
    if is_radio_media(normalized):
        return ""
    if is_podcast_media(normalized):
        # O arquivo do episódio, sem a marca de podcast que só o KeyTune entende.
        normalized = podcast_enclosure_url(normalized)
    parsed = urlparse(normalized)
    if parsed.scheme.lower() not in {"http", "https"}:
        return ""

    host = (parsed.netloc or "").lower()
    if not host:
        return ""
    if host not in YOUTUBE_HOSTS:
        return "" if is_playlist_source(normalized) else normalized

    if host == "youtu.be":
        return normalized if parsed.path.strip("/") else ""

    path = parsed.path.rstrip("/")
    if path == "/watch":
        return normalized if parse_qs(parsed.query).get("v") else ""
    if path.startswith(("/shorts/", "/live/", "/embed/")):
        return normalized
    return ""


def requires_ffmpeg(choice: DownloadChoice) -> bool:
    """Se o pedido depende do FFmpeg para ser atendido por completo."""
    if choice.kind == DOWNLOAD_KIND_VIDEO:
        # Vídeo em alta resolução chega separado do áudio e precisa ser unido.
        return True
    return AUDIO_QUALITY_SPECS[choice.audio_quality].needs_ffmpeg


def build_download_plan(choice: DownloadChoice, *, ffmpeg_available: bool) -> DownloadPlan:
    needs_ffmpeg = requires_ffmpeg(choice)
    if choice.kind == DOWNLOAD_KIND_VIDEO:
        return _build_video_plan(choice, ffmpeg_available=ffmpeg_available)
    return _build_audio_plan(choice, ffmpeg_available=ffmpeg_available, needs_ffmpeg=needs_ffmpeg)


def _build_audio_plan(choice, *, ffmpeg_available, needs_ffmpeg):
    spec = AUDIO_QUALITY_SPECS[choice.audio_quality]
    # Com um formato nativo (o M4A do YouTube), pede ele primeiro; se o site não
    # tiver, vale o melhor áudio, convertido abaixo quando há FFmpeg.
    selector = f"bestaudio[ext={spec.native_ext}]/bestaudio/best" if spec.native_ext else "bestaudio/best"
    if not ffmpeg_available:
        return DownloadPlan(selector, (), needs_ffmpeg, reduced_without_ffmpeg=needs_ffmpeg)

    arguments = ["--embed-metadata"]
    if spec.converts:
        # Se o áudio baixado já é AAC, o yt-dlp só troca o recipiente para M4A.
        arguments.extend(("-x", "--audio-format", spec.codec))
        if spec.bitrate_kbps:
            arguments.extend(("--audio-quality", f"{spec.bitrate_kbps}K"))
        # A taxa de amostragem só se aplica ao recodificar: o áudio original, ou
        # o nativo, é copiado como veio.
        if spec.resamples and choice.sample_rate != SAMPLE_RATE_ORIGINAL:
            arguments.extend(("--postprocessor-args", f"ExtractAudio:-ar {int(choice.sample_rate)}"))
    return DownloadPlan(selector, tuple(arguments), needs_ffmpeg, reduced_without_ffmpeg=False)


def _build_video_plan(choice, *, ffmpeg_available):
    limit = "" if choice.video_quality == VIDEO_QUALITY_BEST else f"[height<={int(choice.video_quality)}]"
    if not ffmpeg_available:
        # Sem FFmpeg só dá para baixar formatos que já trazem imagem e som.
        return DownloadPlan(f"b{limit}/b" if limit else "b", (), True, reduced_without_ffmpeg=True)

    # A última alternativa de cada grupo é a "qualidade original": se nada
    # couber no limite pedido, baixa a melhor que existir.
    selector = f"bv*{limit}+ba/b{limit}/bv*+ba/b" if limit else "bv*+ba/b"
    return DownloadPlan(
        selector,
        ("--embed-metadata", "--merge-output-format", "mp4"),
        True,
        reduced_without_ffmpeg=False,
    )


def describe_quality_difference(choice: DownloadChoice, downloaded_height) -> str:
    """Aviso para quando o vídeo baixado não tem a altura pedida; vazio se igual."""
    if choice.kind != DOWNLOAD_KIND_VIDEO or choice.video_quality == VIDEO_QUALITY_BEST:
        return ""
    if not downloaded_height or int(downloaded_height) == int(choice.video_quality):
        return ""
    return _("A qualidade {requested}p não estava disponível; o vídeo foi baixado em {actual}p.").format(
        requested=choice.video_quality,
        actual=int(downloaded_height),
    )


def describe_format_difference(choice: DownloadChoice, file_paths) -> str:
    """Aviso para quando o site não tinha o formato nativo pedido e, sem FFmpeg
    para converter, o áudio veio em outro; vazio se todos vieram no formato."""
    if choice.kind == DOWNLOAD_KIND_VIDEO:
        return ""
    spec = AUDIO_QUALITY_SPECS[choice.audio_quality]
    if not spec.native_ext:
        return ""
    wanted = "." + spec.native_ext
    others = sorted(
        {os.path.splitext(str(path))[1].lstrip(".").upper() for path in file_paths if path}
        - {spec.native_ext.upper(), ""}
    )
    if not others:
        return ""
    return _(
        "O site não tinha o áudio em {wanted} e, sem o FFmpeg para converter, ele veio em {formats}."
    ).format(wanted=wanted.lstrip(".").upper(), formats=", ".join(others))


_INVALID_FOLDER_CHARACTERS = '<>:"/\\|?*'


@dataclass(frozen=True, slots=True)
class DownloadItem:
    url: str
    title: str = ""
    # Subpasta, dentro da pasta de destino, para onde o item vai (a playlist ou o álbum dele).
    folder: str = ""
    position: int = 0
    playlist_size: int = 0
    playlist: str = ""
    artist: str = ""
    name_title: str = ""


@dataclass(frozen=True, slots=True)
class DownloadSelection:
    items: tuple[DownloadItem, ...]
    # Itens que não são baixáveis (arquivos locais, rádios, playlists) e ficaram de fora.
    skipped: int = 0


def select_download_items(entries) -> DownloadSelection:
    """Filtra ``(caminho, título)`` deixando só o que o yt-dlp baixa.

    Uma entrada pode trazer um terceiro valor: a subpasta para onde o item vai.
    Repetições contam uma vez só por pasta: a mesma faixa duas vezes na lista
    não deve ser baixada duas vezes, mas cada playlist fica completa na pasta dela.
    """
    items: list[DownloadItem] = []
    seen: set[tuple[str, str]] = set()
    skipped = 0
    for entry in entries:
        if isinstance(entry, DownloadItem):
            item = entry
        else:
            media_path, title, *rest = entry
            item = DownloadItem(media_path, str(title or "").strip(), str(rest[0] or "") if rest else "")
        url = download_source_url(item.url)
        folder = item.folder
        if not url:
            skipped += 1
            continue
        if (url, folder) in seen:
            continue
        seen.add((url, folder))
        items.append(replace(item, url=url))
    return DownloadSelection(items=tuple(items), skipped=skipped)


_RESERVED_WINDOWS_NAMES = frozenset(
    {"CON", "PRN", "AUX", "NUL"} | {f"COM{n}" for n in range(1, 10)} | {f"LPT{n}" for n in range(1, 10)}
)


def safe_folder_name(name, fallback="Playlist") -> str:
    """Nome de pasta válido no Windows a partir do título de uma playlist."""
    cleaned = "".join("_" if char in _INVALID_FOLDER_CHARACTERS or ord(char) < 32 else char for char in str(name or ""))
    # O Windows recusa nomes terminados em ponto ou espaço.
    cleaned = cleaned.strip().rstrip(". ")[:100].rstrip(". ")
    # Nomes reservados do Windows (CON, NUL, COM1...) não viram pasta, nem com extensão.
    if cleaned.split(".", 1)[0].strip().upper() in _RESERVED_WINDOWS_NAMES:
        cleaned = "_" + cleaned
    return cleaned or fallback


def unique_folder_name(name, used) -> str:
    """*name* ou, se já foi usado nesta fila, "nome (2)", "nome (3)"...; registra a escolha em *used*."""
    candidate = name
    number = 2
    while candidate.casefold() in used:
        candidate = f"{name} ({number})"
        number += 1
    used.add(candidate.casefold())
    return candidate


_MAX_FILE_STEM_LENGTH = 180


def download_file_stem(title) -> str:
    """Nome de arquivo (sem extensão) igual ao título mostrado no KeyTune.

    Devolve vazio quando não há um título aproveitável (ausente ou, como
    acontece sem rótulo, o próprio endereço da mídia); aí vale o nome que o
    yt-dlp escolhe.
    """
    text = " ".join(str(title or "").split())
    if not text or "://" in text or "watch?v=" in text:
        return ""
    cleaned = "".join("_" if char in _INVALID_FOLDER_CHARACTERS or ord(char) < 32 else char for char in text)
    # O Windows recusa nomes terminados em ponto ou espaço.
    return cleaned[:_MAX_FILE_STEM_LENGTH].rstrip(". ")


def unique_file_stem(stem: str, used_stems: set) -> str:
    """*stem* sem repetir um nome já usado na mesma fila (sem diferenciar maiúsculas)."""
    if not stem:
        return ""
    candidate = stem
    counter = 2
    while candidate.casefold() in used_stems:
        candidate = f"{stem} ({counter})"
        counter += 1
    used_stems.add(candidate.casefold())
    return candidate
