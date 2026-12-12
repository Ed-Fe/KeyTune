"""A capa dos arquivos Ogg (Vorbis, Opus, FLAC em Ogg) passada para a cópia.

Nesses arquivos a capa é um comentário ``METADATA_BLOCK_PICTURE`` (o bloco de
imagem do FLAC em base64). O FFmpeg o lê como uma imagem, mas não sabe gravá-lo
de volta num Ogg; por isso, depois que ele termina, o mutagen copia os blocos da
origem para a cópia, como estão. Sem capa nada muda, e uma falha aqui não
desfaz a cópia: ela só fica sem a capa.
"""

from __future__ import annotations

from ..log import get_logger


_logger = get_logger(__name__)

OGG_COVER_EXTENSIONS = frozenset({"ogg", "oga", "opus"})
PICTURE_TAG = "metadata_block_picture"


def _ogg_file(path):
    import mutagen

    audio = mutagen.File(str(path))
    if audio is None or not type(audio).__module__.startswith("mutagen.ogg"):
        return None
    return audio


def copy_ogg_pictures(source_path, output_path) -> bool:
    """Copia as capas Ogg de *source_path* para *output_path*; True se copiou alguma."""
    try:
        source = _ogg_file(source_path)
        pictures = list((source.tags or {}).get(PICTURE_TAG) or []) if source is not None else []
        if not pictures:
            return False
        output = _ogg_file(output_path)
        if output is None:
            return False
        if output.tags is None:
            output.add_tags()
        output.tags[PICTURE_TAG] = pictures
        output.save()
    except Exception as exc:  # mutagen ausente, mutagen.MutagenError, arquivo estranho
        _logger.warning("Could not copy the Ogg cover to the copy: %s", exc)
        return False
    return True
