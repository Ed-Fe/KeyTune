#!/usr/bin/env python3
"""Roda um comando e publica o fim da saída como erro do GitHub quando ele falha."""

import re
import subprocess
import sys

INTERESTING = re.compile(r"^(error|warning: unused)|panicked|FAILED|^\s+-->|assertion|left:|right:|CMake Error|LNK\d+|test result")


def main():
    process = subprocess.Popen(
        sys.argv[1:], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace"
    )
    lines = []
    for line in process.stdout:
        sys.stdout.buffer.write(line.encode("utf-8"))
        sys.stdout.flush()
        lines.append(line.rstrip())
    code = process.wait()
    if code:
        chosen = [line for line in lines if INTERESTING.search(line)][-40:] + ["-----"] + lines[-25:]
        text = "\n".join(chosen)[-6000:].replace("%", "%25").replace("\r", "").replace("\n", "%0A")
        sys.stdout.buffer.write(f"::error title=Falhou {' '.join(sys.argv[1:3])}::{text}\n".encode())
    return code


if __name__ == "__main__":
    sys.exit(main())
