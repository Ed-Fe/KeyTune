#!/usr/bin/env python3
"""Confere se cada texto da janela existe no catálogo de tradução do programa em Python.

Um texto fora do catálogo não tem tradução e, em geral, quer dizer que a frase
ficou diferente da original.

Olha todos os crates de `rust/crates` (a pasta `src` de cada um). As frases que só
existem na versão em Rust ficam em `rust/tools/only_here.json`, que os testes dos
crates `keytune-help` e `keytune-plugins` também leem: quem cria uma frase nova
acrescenta ali, uma vez só.
"""

import ast
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STRING = r'"((?:[^"\\]|\\.)*)"'
CALL = re.compile(r"\b(?:tr|trn|tr!)\(\s*" + STRING + r"(?:\s*,\s*" + STRING + ")?")
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", '"': '"', "'": "'", "\\": "\\"}
UNICODE = re.compile(r"\\u\{([0-9a-fA-F]+)\}")
CONTINUATION = re.compile(r"\\\r?\n[ \t\r\n]*")


def only_here():
    """As frases que só existem na versão em Rust."""
    path = ROOT / "rust" / "tools" / "only_here.json"
    return set(json.loads(path.read_text(encoding="utf-8")))


def unescape(text):
    """O texto de um literal do Rust, sem as barras."""
    text = CONTINUATION.sub("", text)
    text = UNICODE.sub(lambda found: chr(int(found[1], 16)), text)
    return re.sub(r"\\(.)", lambda found: ESCAPES.get(found[1], found[0]), text, flags=re.DOTALL)


def catalog():
    text = (ROOT / "locale" / "keytune.pot").read_text(encoding="utf-8")
    entries = re.finditer(r'(?:msgid|msgid_plural) ((?:"(?:[^"\\]|\\.)*"\s*)+)', text)
    return {"".join(ast.literal_eval(part) for part in re.findall(r'"(?:[^"\\]|\\.)*"', entry[1])) for entry in entries}


def without_comments(source):
    """O código sem as linhas de comentário, que citam `tr!("...")` de exemplo."""
    return "\n".join("" if line.lstrip().startswith("//") else line for line in source.split("\n"))


def sources():
    """Os arquivos `.rs` de `src` de cada crate, menos o teste que lê estes mesmos textos."""
    found = (path for crate in (ROOT / "rust" / "crates").iterdir() for path in (crate / "src").rglob("*.rs"))
    return sorted(path for path in found if path.name != "texts_check.rs")


def main():
    known = catalog() | only_here()
    failures = 0
    for path in sources():
        source = without_comments(path.read_text(encoding="utf-8"))
        for match in CALL.finditer(source):
            for text in (match[1], match[2] if "trn" in match[0][:4] else None):
                if text is None:
                    continue
                text = unescape(text)
                if text and text not in known:
                    failures += 1
                    line = source[: match.start()].count("\n") + 1
                    print(f"::error file=rust/{path.relative_to(ROOT / 'rust').as_posix()},line={line}::fora do catálogo: {text!r}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
