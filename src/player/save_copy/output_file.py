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
from ..log import get_logger


_logger = get_logger(__name__)


PART_PREFIX = ".keytune-copy-"
# Quantos nomes com contador tentar antes de desistir.
_MAX_NAME_ATTEMPTS = 10_000


def create_part_file(directory, extension: str) -> Path:
    """Cria, vazio e só nosso, o temporário onde o FFmpeg grava a cópia.

    A extensão real fica no fim (``.part.mp3``) para o FFmpeg saber o formato.
    """
    suffix = f".part.{extension}" if extension else ".part"
    descriptor, path = tempfile.mkstemp(prefix=PART_PREFIX, suffix=suffix, dir=str(directory))
    try:
        if os.name != "nt":
            # O mkstemp cria só para o dono (0600) e o nome final herda isso:
            # a cópia ganha as permissões de um arquivo novo qualquer.
            try:
                os.fchmod(descriptor, 0o666 & ~_current_umask())
            except OSError:
                pass
    finally:
        os.close(descriptor)
    return Path(path)


def _current_umask() -> int:
    """A umask do processo, sem afrouxá-la nem por um instante."""
    try:
        with open("/proc/self/status", encoding="ascii", errors="replace") as status:
            for line in status:
                if line.startswith("Umask:"):
                    return int(line.split()[1], 8)
    except (OSError, ValueError, IndexError):
        pass
    # Sem /proc (macOS): ler a umask exige trocá-la; a troca temporária é pela
    # mais restrita, para um arquivo criado por outra thread nesse meio tempo
    # nunca sair mais aberto do que devia.
    previous = os.umask(0o077)
    os.umask(previous)
    return previous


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
    try:
        os.remove(source)
    except OSError:
        # A cópia já está no nome final: sobra só o temporário, não um erro.
        _logger.warning("Could not remove the temporary copy %s after linking it", source, exc_info=True)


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
