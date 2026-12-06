"""Ler e gravar as tags de arquivos de áudio do computador, sem nada de wx.

O editor mexe em cinco coisas: título, artista, álbum, número da faixa e capa.
Quem lê e grava é o ``mutagen``, cada formato do seu jeito:

- MP3: ID3 (``TIT2``, ``TPE1``, ``TALB``, ``TRCK`` e ``APIC`` para a capa). A
  versão do ID3 que o arquivo já tinha é mantida; num arquivo sem tags, entra a
  2.3, a que o Windows e os aparelhos mais antigos leem.
- FLAC: comentários Vorbis e o bloco de imagem do FLAC.
- Ogg (Vorbis e Opus): comentários Vorbis; a capa vai em
  ``METADATA_BLOCK_PICTURE``, como o padrão pede.
- MP4 (M4A, M4B): os átomos ``©nam``, ``©ART``, ``©alb``, ``trkn`` e ``covr``.

Só se grava o que a pessoa mudou: um campo que ficou como estava não é tocado,
e um campo esvaziado tira a tag do arquivo. Trocar ou tirar a capa vale para
todas as imagens gravadas no arquivo, para não sobrar outra imagem que o player
mostre no lugar dela.
"""

from __future__ import annotations

import base64
import os
import re
from dataclasses import dataclass, field

from ..i18n import _


FIELD_TITLE = "title"
FIELD_ARTIST = "artist"
FIELD_ALBUM = "album"
FIELD_TRACK = "track"
TEXT_FIELDS = (FIELD_TITLE, FIELD_ARTIST, FIELD_ALBUM, FIELD_TRACK)

FORMAT_ID3 = "id3"
FORMAT_FLAC = "flac"
FORMAT_OGG = "ogg"
FORMAT_MP4 = "mp4"

_FORMAT_BY_EXTENSION = {
    ".mp3": FORMAT_ID3,
    ".flac": FORMAT_FLAC,
    ".ogg": FORMAT_OGG,
    ".oga": FORMAT_OGG,
    ".opus": FORMAT_OGG,
    ".m4a": FORMAT_MP4,
    ".m4b": FORMAT_MP4,
    ".mp4": FORMAT_MP4,
}
SUPPORTED_EXTENSIONS = tuple(sorted(_FORMAT_BY_EXTENSION))

MIME_JPEG = "image/jpeg"
MIME_PNG = "image/png"
# Uma capa maior que isto não é capa: é engano de arquivo, e o FLAC nem aceita
# um bloco de imagem acima de 16 MB.
MAX_COVER_BYTES = 10 * 1024 * 1024

# Tipo de imagem "capa da frente" no ID3 e no FLAC.
_FRONT_COVER = 3

_TRACK_PATTERN = re.compile(r"^\s*(\d{1,4})\s*(?:/\s*(\d{1,4})\s*)?$")


class TagError(Exception):
    """Falha que vira mensagem para a pessoa (o texto já vem traduzido)."""


@dataclass(frozen=True)
class Cover:
    data: bytes
    mime: str


@dataclass
class FileTags:
    """As tags que o editor mostra, como texto; ``track`` é ``"3"`` ou ``"3/12"``."""

    path: str
    title: str = ""
    artist: str = ""
    album: str = ""
    track: str = ""
    cover_mime: str = ""
    cover_size: int = 0

    def value(self, field_name):
        return getattr(self, field_name)

    @property
    def has_cover(self):
        return bool(self.cover_mime)


COVER_KEEP = "keep"
COVER_REPLACE = "replace"
COVER_REMOVE = "remove"


@dataclass
class TagChanges:
    """O que gravar num arquivo: ``fields`` só tem os campos mudados (``""`` tira a tag)."""

    fields: dict = field(default_factory=dict)
    cover_action: str = COVER_KEEP
    cover: Cover | None = None

    def is_empty(self):
        return not self.fields and self.cover_action == COVER_KEEP


# ----------------------------------------------------------------------
# Quais arquivos entram
def tag_format(path):
    """O formato de tags do arquivo pela extensão, ou ``""`` se o editor não o aceita."""
    path = str(path or "").strip()
    # Um endereço (http://, file://, youtube...) não é arquivo do computador.
    if not path or "://" in path:
        return ""
    return _FORMAT_BY_EXTENSION.get(os.path.splitext(path)[1].lower(), "")


def is_taggable(path):
    return bool(tag_format(path))


# ----------------------------------------------------------------------
# Número da faixa
def parse_track(text):
    """``(número, total)`` de ``"3"`` ou ``"3/12"`` (total ``None``); ``None`` se o texto não serve.

    Texto vazio dá ``(None, None)``: tirar o número da faixa.
    """
    text = str(text or "").strip()
    if not text:
        return None, None
    match = _TRACK_PATTERN.match(text)
    if match is None:
        return None
    number = int(match.group(1))
    total = int(match.group(2)) if match.group(2) else None
    if number < 1 or (total is not None and total < 1):
        return None
    return number, total


def format_track(number, total=None):
    if not number:
        return ""
    return f"{number}/{total}" if total else str(number)


def _normalize_track_text(text):
    """O número como o editor mostra (``"03/12"`` vira ``"3/12"``); texto estranho fica como veio."""
    text = str(text or "").strip()
    parsed = parse_track(text)
    if not parsed or parsed[0] is None:
        return text
    return format_track(*parsed)


def track_is_valid(text):
    return parse_track(text) is not None


# ----------------------------------------------------------------------
# Capa
def cover_mime_for(data):
    """O tipo da imagem pelos primeiros bytes; ``""`` se não for JPEG nem PNG."""
    data = bytes(data or b"")
    if data.startswith(b"\xff\xd8\xff"):
        return MIME_JPEG
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return MIME_PNG
    return ""


def load_cover_image(path):
    """Lê a imagem escolhida para a capa; ``TagError`` com o motivo se ela não serve."""
    try:
        size = os.path.getsize(path)
    except OSError as exc:
        raise TagError(_("Não foi possível abrir a imagem: {error}").format(error=exc.strerror or exc)) from exc
    if size > MAX_COVER_BYTES:
        raise TagError(_("A imagem é grande demais para ser capa (o limite é 10 MB)."))
    try:
        with open(path, "rb") as image_file:
            data = image_file.read()
    except OSError as exc:
        raise TagError(_("Não foi possível abrir a imagem: {error}").format(error=exc.strerror or exc)) from exc
    mime = cover_mime_for(data)
    if not mime:
        raise TagError(_("A capa precisa ser uma imagem JPEG ou PNG."))
    return Cover(data, mime)


def cover_kind_label(mime):
    return {MIME_JPEG: "JPEG", MIME_PNG: "PNG"}.get(mime, _("imagem"))


def format_cover_size(size):
    size = max(0, int(size or 0))
    if size < 1024 * 1024:
        return _("{size} KB").format(size=max(1, round(size / 1024)))
    return _("{size} MB").format(size=f"{size / (1024 * 1024):.1f}".replace(".0", ""))


# ----------------------------------------------------------------------
# Leitura
def read_tags(path):
    """As tags de *path*; ``TagError`` se o arquivo não pôde ser lido."""
    kind = tag_format(path)
    if not kind:
        raise TagError(_("Este tipo de arquivo não aceita tags."))
    try:
        tags = _READERS[kind](path)
    except TagError:
        raise
    except OSError as exc:
        raise TagError(_("Não foi possível ler o arquivo: {error}").format(error=exc.strerror or exc)) from exc
    except Exception as exc:  # mutagen.MutagenError e arquivos estragados
        raise TagError(_("Não foi possível ler as tags: {error}").format(error=exc)) from exc
    tags.track = _normalize_track_text(tags.track)
    return tags


def _first_text(values):
    for value in values or ():
        text = str(value or "").strip()
        if text:
            return text
    return ""


def _read_id3(path):
    from mutagen.id3 import ID3, ID3NoHeaderError

    try:
        id3 = ID3(path)
    except ID3NoHeaderError:
        return FileTags(path)
    result = FileTags(
        path,
        title=_first_text(_id3_texts(id3, "TIT2")),
        artist=_first_text(_id3_texts(id3, "TPE1")),
        album=_first_text(_id3_texts(id3, "TALB")),
        track=_first_text(_id3_texts(id3, "TRCK")),
    )
    pictures = id3.getall("APIC")
    picture = next((item for item in pictures if item.type == _FRONT_COVER), pictures[0] if pictures else None)
    if picture is not None and picture.data:
        result.cover_mime = _picture_mime(picture.mime, picture.data)
        result.cover_size = len(picture.data)
    return result


def _id3_texts(id3, frame_id):
    texts = []
    for frame in id3.getall(frame_id):
        texts.extend(str(text) for text in getattr(frame, "text", ()) or ())
    return texts


def _picture_mime(declared, data):
    detected = cover_mime_for(data)
    if detected:
        return detected
    declared = str(declared or "").strip().lower()
    if declared in ("jpg", "jpeg", "image/jpg"):
        return MIME_JPEG
    if declared == "png":
        return MIME_PNG
    return declared or "image"


def _vorbis_track(comments):
    raw = _first_text(comments.get("tracknumber"))
    total = _first_text(comments.get("tracktotal")) or _first_text(comments.get("totaltracks"))
    if raw and total and "/" not in raw:
        return f"{raw}/{total}"
    return raw


def _read_vorbis_fields(path, comments):
    comments = comments or {}
    return FileTags(
        path,
        title=_first_text(comments.get("title")),
        artist=_first_text(comments.get("artist")),
        album=_first_text(comments.get("album")),
        track=_vorbis_track(comments),
    )


def _read_flac(path):
    from mutagen.flac import FLAC

    audio = FLAC(path)
    result = _read_vorbis_fields(path, audio.tags)
    pictures = list(audio.pictures)
    picture = next((item for item in pictures if item.type == _FRONT_COVER), pictures[0] if pictures else None)
    if picture is not None and picture.data:
        result.cover_mime = _picture_mime(picture.mime, picture.data)
        result.cover_size = len(picture.data)
    return result


def _open_ogg(path):
    import mutagen

    audio = mutagen.File(path)
    if audio is None or not type(audio).__module__.startswith("mutagen.ogg"):
        raise TagError(_("Este arquivo Ogg não tem áudio que aceite tags."))
    return audio


def _read_ogg(path):
    from mutagen.flac import Picture

    audio = _open_ogg(path)
    result = _read_vorbis_fields(path, audio.tags)
    pictures = []
    for encoded in (audio.tags or {}).get("metadata_block_picture", []) or []:
        try:
            pictures.append(Picture(base64.b64decode(encoded)))
        except Exception:
            continue
    picture = next((item for item in pictures if item.type == _FRONT_COVER), pictures[0] if pictures else None)
    if picture is not None and picture.data:
        result.cover_mime = _picture_mime(picture.mime, picture.data)
        result.cover_size = len(picture.data)
    elif (audio.tags or {}).get("coverart"):
        # Jeito antigo, sem padrão: a imagem crua em base64.
        try:
            data = base64.b64decode(audio.tags["coverart"][0])
        except Exception:
            data = b""
        if data:
            result.cover_mime = _picture_mime(_first_text(audio.tags.get("coverartmime")), data)
            result.cover_size = len(data)
    return result


def _read_mp4(path):
    from mutagen.mp4 import MP4, MP4Cover

    audio = MP4(path)
    tags = audio.tags or {}
    track = ""
    track_values = tags.get("trkn") or []
    if track_values:
        number, total = (tuple(track_values[0]) + (0, 0))[:2]
        track = format_track(number, total)
    result = FileTags(
        path,
        title=_first_text(tags.get("\xa9nam")),
        artist=_first_text(tags.get("\xa9ART")),
        album=_first_text(tags.get("\xa9alb")),
        track=track,
    )
    covers = tags.get("covr") or []
    if covers:
        cover = covers[0]
        declared = {MP4Cover.FORMAT_JPEG: MIME_JPEG, MP4Cover.FORMAT_PNG: MIME_PNG}.get(
            getattr(cover, "imageformat", None), ""
        )
        result.cover_mime = _picture_mime(declared, bytes(cover))
        result.cover_size = len(bytes(cover))
    return result


_READERS = {
    FORMAT_ID3: _read_id3,
    FORMAT_FLAC: _read_flac,
    FORMAT_OGG: _read_ogg,
    FORMAT_MP4: _read_mp4,
}


# ----------------------------------------------------------------------
# Gravação
def write_tags(path, changes):
    """Grava *changes* em *path*; ``TagError`` com o motivo se não deu."""
    if changes is None or changes.is_empty():
        return
    track_text = changes.fields.get(FIELD_TRACK)
    if track_text is not None and not track_is_valid(track_text):
        raise TagError(_("O número da faixa precisa ser um número, como 3 ou 3/12."))
    kind = tag_format(path)
    if not kind:
        raise TagError(_("Este tipo de arquivo não aceita tags."))
    try:
        _WRITERS[kind](path, changes)
    except TagError:
        raise
    except PermissionError as exc:
        raise TagError(
            _("O arquivo está protegido contra gravação ou aberto em outro programa.")
        ) from exc
    except OSError as exc:
        raise TagError(_("Não foi possível gravar o arquivo: {error}").format(error=exc.strerror or exc)) from exc
    except Exception as exc:  # mutagen.MutagenError e arquivos estragados
        raise TagError(_("Não foi possível gravar as tags: {error}").format(error=exc)) from exc


_ID3_FRAMES = {FIELD_TITLE: "TIT2", FIELD_ARTIST: "TPE1", FIELD_ALBUM: "TALB", FIELD_TRACK: "TRCK"}


def _write_id3(path, changes):
    from mutagen import id3

    try:
        tags = id3.ID3(path)
        version = tags.version[1]
    except id3.ID3NoHeaderError:
        tags = id3.ID3()
        version = 3
    for field_name, value in changes.fields.items():
        frame_id = _ID3_FRAMES[field_name]
        tags.delall(frame_id)
        if field_name == FIELD_TRACK:
            value = format_track(*parse_track(value))
        if value:
            # UTF-8; o mutagen passa para UTF-16 ao gravar ID3 2.3, que não tem UTF-8.
            tags.add(getattr(id3, frame_id)(encoding=3, text=[value]))
    if changes.cover_action in (COVER_REPLACE, COVER_REMOVE):
        tags.delall("APIC")
    if changes.cover_action == COVER_REPLACE and changes.cover is not None:
        tags.add(id3.APIC(encoding=3, mime=changes.cover.mime, type=_FRONT_COVER, desc="", data=changes.cover.data))
    tags.save(path, v2_version=4 if version == 4 else 3)


_VORBIS_KEYS = {FIELD_TITLE: "title", FIELD_ARTIST: "artist", FIELD_ALBUM: "album"}


def _apply_vorbis_fields(comments, changes):
    for field_name, value in changes.fields.items():
        if field_name == FIELD_TRACK:
            for key in ("tracknumber", "tracktotal", "totaltracks"):
                if key in comments:
                    del comments[key]
            number, total = parse_track(value)
            if number:
                comments["tracknumber"] = [str(number)]
            if total:
                comments["tracktotal"] = [str(total)]
            continue
        key = _VORBIS_KEYS[field_name]
        if key in comments:
            del comments[key]
        if value:
            comments[key] = [value]


def _new_picture(cover):
    from mutagen.flac import Picture

    picture = Picture()
    picture.type = _FRONT_COVER
    picture.mime = cover.mime
    picture.desc = ""
    picture.data = cover.data
    return picture


def _write_flac(path, changes):
    from mutagen.flac import FLAC

    audio = FLAC(path)
    if audio.tags is None:
        audio.add_tags()
    _apply_vorbis_fields(audio.tags, changes)
    if changes.cover_action in (COVER_REPLACE, COVER_REMOVE):
        audio.clear_pictures()
    if changes.cover_action == COVER_REPLACE and changes.cover is not None:
        audio.add_picture(_new_picture(changes.cover))
    audio.save()


def _write_ogg(path, changes):
    audio = _open_ogg(path)
    if audio.tags is None:
        audio.add_tags()
    _apply_vorbis_fields(audio.tags, changes)
    if changes.cover_action in (COVER_REPLACE, COVER_REMOVE):
        for key in ("metadata_block_picture", "coverart", "coverartmime"):
            if key in audio.tags:
                del audio.tags[key]
    if changes.cover_action == COVER_REPLACE and changes.cover is not None:
        encoded = base64.b64encode(_new_picture(changes.cover).write()).decode("ascii")
        audio.tags["metadata_block_picture"] = [encoded]
    audio.save()


_MP4_KEYS = {FIELD_TITLE: "\xa9nam", FIELD_ARTIST: "\xa9ART", FIELD_ALBUM: "\xa9alb"}


def _write_mp4(path, changes):
    from mutagen.mp4 import MP4, MP4Cover

    audio = MP4(path)
    if audio.tags is None:
        audio.add_tags()
    tags = audio.tags
    for field_name, value in changes.fields.items():
        if field_name == FIELD_TRACK:
            if "trkn" in tags:
                del tags["trkn"]
            number, total = parse_track(value)
            if number:
                tags["trkn"] = [(number, total or 0)]
            continue
        key = _MP4_KEYS[field_name]
        if key in tags:
            del tags[key]
        if value:
            tags[key] = [value]
    if changes.cover_action in (COVER_REPLACE, COVER_REMOVE) and "covr" in tags:
        del tags["covr"]
    if changes.cover_action == COVER_REPLACE and changes.cover is not None:
        image_format = MP4Cover.FORMAT_PNG if changes.cover.mime == MIME_PNG else MP4Cover.FORMAT_JPEG
        tags["covr"] = [MP4Cover(changes.cover.data, imageformat=image_format)]
    audio.save()


_WRITERS = {
    FORMAT_ID3: _write_id3,
    FORMAT_FLAC: _write_flac,
    FORMAT_OGG: _write_ogg,
    FORMAT_MP4: _write_mp4,
}


# ----------------------------------------------------------------------
# Vários arquivos de uma vez
def common_value(values):
    """O valor que todos têm, ou ``None`` quando eles diferem."""
    values = [str(value or "") for value in values]
    if not values:
        return ""
    first = values[0]
    return first if all(value == first for value in values) else None


def initial_field_values(file_tags):
    """Para cada campo, ``(texto que o campo mostra, se os arquivos diferem)``."""
    result = {}
    for field_name in TEXT_FIELDS:
        common = common_value(tags.value(field_name) for tags in file_tags)
        result[field_name] = ("", True) if common is None else (common, False)
    return result


def cover_summary(file_tags):
    """Uma frase sobre a capa atual dos arquivos, para o editor."""
    file_tags = list(file_tags)
    with_cover = [tags for tags in file_tags if tags.has_cover]
    if not with_cover:
        return _("Sem capa.") if len(file_tags) <= 1 else _("Nenhum dos arquivos tem capa.")
    if len(file_tags) == 1:
        tags = with_cover[0]
        return _("Tem capa {kind} de {size}.").format(
            kind=cover_kind_label(tags.cover_mime), size=format_cover_size(tags.cover_size)
        )
    if len(with_cover) == len(file_tags):
        return _("Todos os arquivos têm capa.")
    return _("{count} de {total} arquivos têm capa.").format(count=len(with_cover), total=len(file_tags))


def _numbered_track(position, current_track):
    """O número *position*, mantendo o total que o arquivo já tinha (``3/12``), se couber."""
    parsed = parse_track(current_track)
    total = parsed[1] if parsed else None
    if total and total >= position:
        return format_track(position, total)
    return str(position)


def plan_changes(
    file_tags, edited_values, *, clear_fields=(), number_in_order=False, cover_action=COVER_KEEP, cover=None
):
    """Planeja só valores preenchidos e remoções explícitas.

    Vazio não é uma remoção, mesmo se todos os arquivos tinham o mesmo valor.
    A numeração automática tem precedência sobre a edição do número da faixa.
    """
    file_tags = list(file_tags)
    initial = initial_field_values(file_tags)
    changed_fields = {}
    for field_name in TEXT_FIELDS:
        if field_name in clear_fields:
            changed_fields[field_name] = ""
            continue
        value = str(edited_values.get(field_name, "") or "").strip()
        if not value or value == initial[field_name][0]:
            continue
        if field_name == FIELD_TRACK:
            value = _normalize_track_text(value)
        if value:
            changed_fields[field_name] = value

    plan = []
    for position, tags in enumerate(file_tags, start=1):
        fields = {}
        for field_name, value in changed_fields.items():
            if field_name == FIELD_TRACK and number_in_order:
                continue
            if tags.value(field_name) != value:
                fields[field_name] = value
        if number_in_order:
            number = _numbered_track(position, tags.track)
            if tags.track != number:
                fields[FIELD_TRACK] = number
        file_cover_action = cover_action
        if cover_action == COVER_REMOVE and not tags.has_cover:
            file_cover_action = COVER_KEEP
        changes = TagChanges(fields=fields, cover_action=file_cover_action, cover=cover)
        if not changes.is_empty():
            plan.append((tags.path, changes))
    return plan


def apply_plan(plan, write=write_tags, should_stop=None):
    """Grava cada arquivo do plano; devolve ``(gravados, [(caminho, motivo)])``.

    *should_stop* é consultado antes de cada arquivo, nunca no meio de um: um
    arquivo começado é sempre gravado até o fim.
    """
    written = []
    failures = []
    for path, changes in plan:
        if callable(should_stop) and should_stop():
            break
        try:
            write(path, changes)
        except TagError as exc:
            failures.append((path, str(exc)))
        else:
            written.append(path)
    return written, failures
