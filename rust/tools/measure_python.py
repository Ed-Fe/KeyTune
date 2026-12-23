#!/usr/bin/env python3
"""Mede o KeyTune em Python: a meta de tempo que o Rust precisa bater.

Roda no Windows do GitHub (``.github/workflows/rust.yml``) e escreve o
resultado como aviso da execução. Não toca mídia nem abre a janela.
"""

from __future__ import annotations

import pathlib
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
SRC = ROOT / "src"

IMPORT_CODE = """
import sys, time
sys.path.insert(0, {src!r})
start = time.perf_counter()
import wx
wx_ms = (time.perf_counter() - start) * 1000
start = time.perf_counter()
import player.frames.base
print(wx_ms, (time.perf_counter() - start) * 1000, sum(n.startswith("player") for n in sys.modules))
"""


def median(values):
    return sorted(values)[len(values) // 2]


def measure_import():
    rows = []
    for _ in range(6):
        output = subprocess.run(
            [sys.executable, "-c", IMPORT_CODE.format(src=str(SRC))], capture_output=True, text=True, check=True
        ).stdout.split()
        rows.append([float(value) for value in output])
    # A primeira vez inclui a compilação dos .pyc: fica de fora.
    rows = rows[1:]
    return median([row[0] for row in rows]), median([row[1] for row in rows]), int(rows[0][2])


def measure_typeahead(count):
    sys.path.insert(0, str(SRC))
    from player.library.text import normalize_search_text

    labels = [f"{i:05d} - Canção número {i} (Versão Acústica) - Artista Ótimo.mp3" for i in range(count)]
    times = []
    for _ in range(7):
        start = time.perf_counter()
        for query in ("zq", "q"):
            for label in labels:
                if normalize_search_text(label).startswith(query):
                    break
        times.append((time.perf_counter() - start) * 1000)
    return median(times)


def main():
    wx_ms, player_ms, modules = measure_import()
    small, large = measure_typeahead(5000), measure_typeahead(20000)
    print(
        "::notice title=Medidas do Python::"
        f"importar wx {wx_ms:.0f} ms; importar KeyTune {player_ms:.0f} ms ({modules} modulos); "
        f"letra sem resultado: {small:.0f} ms com 5000 itens, {large:.0f} ms com 20000"
    )


if __name__ == "__main__":
    main()
