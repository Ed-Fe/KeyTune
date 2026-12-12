"""O que o FFmpeg encontrado sabe fazer, perguntado uma vez por executável."""

from __future__ import annotations

import subprocess
import threading


_QUERY_TIMEOUT_SECONDS = 30
_CAPABILITY_RUBBERBAND = "rubberband"
_CAPABILITY_AFIR_IRNORM = "afir_irnorm"
_cache: dict[tuple[str, str], bool] = {}
_cache_lock = threading.Lock()


def _filters_listing_has(output: str, name: str) -> bool:
    # Linhas de ``ffmpeg -filters``: " ... rubberband        A->A       Apply ..."
    return any(line.split()[1:2] == [name] for line in str(output or "").splitlines())


def _filter_help_has_option(output: str, option: str) -> bool:
    # Linhas de ``ffmpeg -h filter=afir``: "   irnorm   <float>   ..F.A...... set IR norm ..."
    return any(line.split()[:1] == [option] for line in str(output or "").splitlines())


def _cached_check(ffmpeg_path, capability: str, arguments, parse) -> bool:
    key = (str(ffmpeg_path), capability)
    with _cache_lock:
        if key in _cache:
            return _cache[key]
    try:
        completed = subprocess.run(
            [key[0], "-hide_banner", *arguments],
            check=False,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=_QUERY_TIMEOUT_SECONDS,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.TimeoutExpired):
        # Sem resposta não se guarda nada: a próxima pergunta tenta de novo.
        return False
    available = completed.returncode == 0 and parse(completed.stdout)
    with _cache_lock:
        _cache[key] = available
    return available


def has_rubberband(ffmpeg_path) -> bool:
    """Se este FFmpeg tem o filtro ``rubberband`` (tom e velocidade); guardado por caminho."""
    return _cached_check(
        ffmpeg_path,
        _CAPABILITY_RUBBERBAND,
        ("-filters",),
        lambda output: _filters_listing_has(output, "rubberband"),
    )


def has_afir_irnorm(ffmpeg_path) -> bool:
    """Se o ``afir`` deste FFmpeg aceita ``irnorm``, que o Áudio 8D e o cinema usam.

    A opção entrou no FFmpeg 7.0; num mais antigo (o 6.1 do Ubuntu 24.04, por
    exemplo) o filtro recusa o grafo com "Option not found". Guardado por caminho.
    """
    return _cached_check(
        ffmpeg_path,
        _CAPABILITY_AFIR_IRNORM,
        ("-h", "filter=afir"),
        lambda output: _filter_help_has_option(output, "irnorm"),
    )


def clear_capability_cache():
    """Esquece as respostas guardadas (depois de instalar outro FFmpeg, por exemplo)."""
    with _cache_lock:
        _cache.clear()
