"""O arquivo da cópia no disco: gravado num temporário e só no fim ganha o nome.

O FFmpeg grava num arquivo ``.part`` criado pelo KeyTune na pasta de destino
(a mesma pasta, para a troca de nome ser instantânea). Ao terminar, ele recebe
o primeiro nome livre; um arquivo que apareceu com o nome escolhido nesse meio
tempo nunca é sobrescrito nem apagado. Em erro ou cancelamento, só o temporário
some.
"""

from __future__ import annotations

import os
from pathlib import Path
import tempfile

from ..i18n import _


PART_PREFIX = ".keytune-copy-"
# Quantos nomes com contador tentar antes de desistir.
_MAX_NAME_ATTEMPTS = 10_000


def create_part_file(directory, extension: str) -> Path:
    """Cria, vazio e só nosso, o temporário onde o FFmpeg grava a cópia.

    A extensão real fica no fim (``.part.mp3``) para o FFmpeg saber o formato.
    """
    suffix = f".part.{extension}" if extension else ".part"
    descriptor, path = tempfile.mkstemp(prefix=PART_PREFIX, suffix=suffix, dir=str(directory))
    os.close(descriptor)
    return Path(path)


def _move_without_replacing(source: Path, target: Path) -> None:
    """Renomeia *source* para *target*; ``FileExistsError`` se *target* já existe."""
    if os.name == "nt":
        # No Windows, rename nunca substitui um arquivo que existe.
        os.rename(source, target)
        return
    try:
        # O link falha se o destino existe, sem janela entre olhar e trocar.
        os.link(source, target)
    except FileExistsError:
        raise
    except OSError:
        # Sistemas de arquivos sem links (FAT, alguns de rede).
        if os.path.lexists(target):
            raise FileExistsError(str(target)) from None
        os.rename(source, target)
        return
    os.remove(source)


def claim_final_name(part_path, directory, name_for) -> Path:
    """Dá ao temporário o primeiro nome livre e devolve o caminho final.

    *name_for(contador)* monta o nome: 0 para o nome sem contador, depois 1, 2...
    """
    part_path = Path(part_path)
    directory = Path(directory)
    for counter in range(_MAX_NAME_ATTEMPTS):
        target = directory / name_for(counter)
        if os.path.lexists(target):
            continue
        try:
            _move_without_replacing(part_path, target)
        except FileExistsError:
            continue
        return target
    raise RuntimeError(_("Não foi possível escolher um nome livre para a cópia."))


def remove_part_file(part_path) -> None:
    """Apaga o temporário da cópia, se ainda existe; nunca falha."""
    try:
        os.remove(part_path)
    except OSError:
        pass
