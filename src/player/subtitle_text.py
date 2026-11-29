"""Texto falado de uma legenda.

Sem wxPython e sem o MPV: só limpa a fala e decide se ela já foi dita.
Quem observa ``sub-text`` e quem fala fica em outros módulos.
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass


# Marcações de posicionamento e estilo do ASS/SSA: ``{\an8}``, ``{\b1}``.
_ASS_OVERRIDE = re.compile(r"\{[^}]*\}")
# ``<b>``, ``<font color="white">``, ``<br/>`` e o resto das tags HTML do SRT.
_HTML_TAG = re.compile(r"<[^>]*>")
_WHITESPACE = re.compile(r"\s+")

# Codecs de legenda desenhada. Não há texto em ``sub-text``.
_IMAGE_SUBTITLE_CODECS = frozenset(
    {
        "hdmv_pgs_subtitle",
        "pgssub",
        "dvd_subtitle",
        "dvdsub",
        "vobsub",
        "dvb_subtitle",
        "dvbsub",
        "xsub",
        "dvb_teletext",
    }
)


def subtitle_speech_text(raw) -> str:
    """A fala sem tags, quebras de linha nem espaços sobrando."""
    if raw is None:
        return ""
    if isinstance(raw, bytes):
        text = raw.decode("utf-8", errors="replace")
    else:
        text = str(raw)
    text = text.replace("\\N", " ").replace("\\n", " ").replace("\\h", " ")
    text = _ASS_OVERRIDE.sub("", text)
    text = _HTML_TAG.sub(" ", text)
    return _WHITESPACE.sub(" ", text).strip()


def is_image_subtitle(track) -> bool:
    """True para PGS, VobSub e as outras legendas que são imagem."""
    if not isinstance(track, dict):
        return False
    if track.get("image") is True:
        return True
    codec = str(track.get("codec") or "").strip().casefold()
    return codec in _IMAGE_SUBTITLE_CODECS


@dataclass
class SubtitleSpeech:
    """O que já foi dito para o player e a mídia que estão valendo."""

    player_key: str = ""
    epoch: int = -1
    last_text: str = ""
    # False depois que a fala saiu da tela. A próxima, mesmo igual, é outra fala.
    showing: bool = False
    seek_token: int = 0
    spoken_token: int = 0


def note_seek(state: SubtitleSpeech) -> None:
    """Um salto pede a fala do ponto novo, mesmo que o texto não mude."""
    state.seek_token += 1


def take_line(state: SubtitleSpeech, raw, *, player_key: str, epoch: int) -> str:
    """A fala a anunciar agora, ou ``""`` quando não há nada novo.

    Trocar de player ou de carga da mídia (``epoch``) esquece a fala anterior.
    A mesma fala, enquanto continua na tela, não volta a ser anunciada: é o
    que acontece ao pausar e retomar. Um intervalo (texto vazio) encerra a
    fala, então a próxima é anunciada mesmo que o texto seja igual. O vazio
    não consome um salto: a fala do ponto novo ainda é dita quando chega.
    """
    if player_key != state.player_key or epoch != state.epoch:
        state.player_key = player_key
        state.epoch = epoch
        state.last_text = ""
        state.showing = False
        state.seek_token = 0
        state.spoken_token = 0
    cleaned = subtitle_speech_text(raw)
    if not cleaned:
        state.showing = False
        return ""
    forced = state.seek_token != state.spoken_token
    if not forced and state.showing and cleaned == state.last_text:
        return ""
    state.last_text = cleaned
    state.showing = True
    state.spoken_token = state.seek_token
    return cleaned


_SUBTITLE_EXTENSIONS = (".srt", ".ass", ".ssa", ".vtt")
# ``nome.pt-BR.srt``: o miolo é um idioma, não outro título.
_LANGUAGE_TAG = re.compile(r"^[A-Za-z]{2,3}(?:[-_][A-Za-z0-9]{2,8})?$")


def sibling_subtitle_files(media_path) -> list[str]:
    """Legendas ao lado do arquivo: ``nome.srt`` e ``nome.pt-BR.srt``.

    Não inclui ``.lrc`` (letra) nem um arquivo cujo nome só contém o da mídia,
    como ``Filme 2.srt`` ao lado de ``Filme.mkv``. A correspondência exata vem
    primeiro, e entre extensões o SRT vem na frente.
    """
    path = os.fspath(media_path or "").strip()
    if not path or "://" in path.split("?", 1)[0]:
        return []
    directory, filename = os.path.split(path)
    stem, _extension = os.path.splitext(filename)
    if not directory or not stem or not os.path.isdir(directory):
        return []
    stem_key = stem.casefold()
    exact = []
    tagged = []
    try:
        names = os.listdir(directory)
    except OSError:
        return []
    for name in names:
        candidate = os.path.join(directory, name)
        if not os.path.isfile(candidate):
            continue
        candidate_stem, extension = os.path.splitext(name)
        if extension.casefold() not in _SUBTITLE_EXTENSIONS:
            continue
        if candidate_stem.casefold() == stem_key:
            exact.append(name)
            continue
        prefix = stem_key + "."
        folded = candidate_stem.casefold()
        if not folded.startswith(prefix):
            continue
        if _LANGUAGE_TAG.match(folded[len(prefix) :]):
            tagged.append(name)

    def sort_key(name):
        extension = os.path.splitext(name)[1].casefold()
        return (_SUBTITLE_EXTENSIONS.index(extension), name.casefold())

    exact.sort(key=sort_key)
    tagged.sort(key=sort_key)
    return [os.path.join(directory, name) for name in exact + tagged]


def same_local_path(left, right) -> bool:
    """Os dois caminhos apontam para o mesmo arquivo local."""
    first = str(left or "").strip()
    second = str(right or "").strip()
    if not first or not second:
        return False
    return os.path.normcase(os.path.abspath(first)) == os.path.normcase(os.path.abspath(second))
