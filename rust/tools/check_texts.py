#!/usr/bin/env python3
"""Confere se cada texto da janela existe no catálogo de tradução do programa em Python.

Um texto fora do catálogo não tem tradução e, em geral, quer dizer que a frase
ficou diferente da original.
"""

import ast
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
STRING = r'"((?:[^"\\]|\\.)*)"'
CALL = re.compile(r"\b(?:tr|trn|tr!)\(\s*" + STRING + r"(?:\s*,\s*" + STRING + ")?")
# Frases que só existem na versão em Rust.
ONLY_HERE = {
    "Aberto em nova aba.",
    "o YouTube não aceitou tocar sem uma conta. Conecte a sua conta na aba KeyTube (Ctrl+Shift+Y) e tente de novo",
    "o YouTube recusou o acesso, mesmo com a sua conta. Espere alguns minutos e tente de novo",
    "Esta função ainda não está na versão em Rust.",
    "Versão em Rust, em teste.",
    "Não foi possível salvar as preferências.",
    "O KeyTune encontrou um erro inesperado e vai fechar. Se o registro de logs estiver ativado, os detalhes foram gravados nele.\n\n{detail}",
    "Erro inesperado",
    "instalado",
    "encontrado em outro lugar do computador",
    "não instalado (cerca de {size} MB para baixar)",
    "{name}: {status}. {purpose}.",
    "Gerenciar componentes",
    "&Baixar ou atualizar",
    "Cancelar o &download",
    "Há um download de componentes em andamento.",
    "&Componentes:",
    "{name} não está na pasta de recursos do KeyTune; não há o que remover.",
    "Remover o {name} da pasta de recursos do KeyTune? Dá para baixar de novo depois.",
    "{name} removido.",
    "Não foi possível reiniciar o KeyTune. Feche e abra o programa de novo.",
    "A lista foi copiada.",
}


def catalog():
    text = (ROOT / "locale" / "keytune.pot").read_text(encoding="utf-8")
    entries = re.finditer(r'(?:msgid|msgid_plural) ((?:"(?:[^"\\]|\\.)*"\s*)+)', text)
    return {"".join(ast.literal_eval(part) for part in re.findall(r'"(?:[^"\\]|\\.)*"', entry[1])) for entry in entries}


def main():
    known = catalog() | ONLY_HERE
    failures = 0
    crates = ROOT / "rust" / "crates"
    for path in sorted([*(crates / "keytune" / "src").rglob("*.rs"), *(crates / "keytune-net" / "src").rglob("*.rs")]):
        source = path.read_text(encoding="utf-8")
        for match in CALL.finditer(source):
            for text in (match[1], match[2] if "trn" in match[0][:4] else None):
                if text is None:
                    continue
                text = text.replace("\\n", "\n").replace("\\t", "\t").replace('\\"', '"')
                if text and text not in known:
                    failures += 1
                    line = source[: match.start()].count("\n") + 1
                    print(f"::error file=rust/{path.relative_to(ROOT / 'rust')},line={line}::fora do catálogo: {text!r}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
