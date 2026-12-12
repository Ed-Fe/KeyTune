"""O que o FFmpeg encontrado sabe fazer, perguntado uma vez por executável."""

from __future__ import annotations

import subprocess
import threading


_FILTERS_TIMEOUT_SECONDS = 30
_cache: dict[str, bool] = {}
_cache_lock = threading.Lock()


def _filters_listing_has(output: str, name: str) -> bool:
    # Linhas de ``ffmpeg -filters``: " ... rubberband        A->A       Apply ..."
    return any(line.split()[1:2] == [name] for line in str(output or "").splitlines())


def has_rubberband(ffmpeg_path) -> bool:
    """Se este FFmpeg tem o filtro ``rubberband`` (tom e velocidade); guardado por caminho."""
    key = str(ffmpeg_path)
    with _cache_lock:
        if key in _cache:
            return _cache[key]
    try:
        completed = subprocess.run(
            [key, "-hide_banner", "-filters"],
            check=False,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=_FILTERS_TIMEOUT_SECONDS,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.TimeoutExpired):
        # Sem resposta não se guarda nada: a próxima pergunta tenta de novo.
        return False
    available = completed.returncode == 0 and _filters_listing_has(completed.stdout, "rubberband")
    with _cache_lock:
        _cache[key] = available
    return available


def clear_capability_cache():
    """Esquece as respostas guardadas (depois de instalar outro FFmpeg, por exemplo)."""
    with _cache_lock:
        _cache.clear()
