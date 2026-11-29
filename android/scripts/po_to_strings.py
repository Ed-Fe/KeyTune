#!/usr/bin/env python3
"""Gera as traduções do app Android a partir de arquivos .po.

O português de app/src/main/res/values/strings.xml é a língua de origem, como no
KeyTune para Windows. Cada texto é procurado primeiro em android/i18n/<língua>.po e,
quando não está lá e não tem marcadores como %1$s, no catálogo do app do Windows
(locale/<língua>/LC_MESSAGES/keytune.po), para aproveitar o que já foi traduzido.

Uso:
    python android/scripts/po_to_strings.py pot     # atualiza android/i18n/keytune-android.pot
    python android/scripts/po_to_strings.py build   # gera values-en e values-es
    python android/scripts/po_to_strings.py check   # falha se faltar tradução ou se os marcadores não baterem
"""

from __future__ import annotations

import ast
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ANDROID = Path(__file__).resolve().parent.parent
REPO = ANDROID.parent
RES = ANDROID / "app" / "src" / "main" / "res"
SOURCE = RES / "values" / "strings.xml"
I18N = ANDROID / "i18n"
LANGUAGES = {"en": "en", "es": "es"}
PLACEHOLDER = re.compile(r"%(\d+\$)?[sd]")


def android_unescape(text: str) -> str:
    out = []
    index = 0
    while index < len(text):
        char = text[index]
        if char == "\\" and index + 1 < len(text):
            nxt = text[index + 1]
            out.append({"n": "\n", "t": "\t"}.get(nxt, nxt))
            index += 2
            continue
        out.append(char)
        index += 1
    value = "".join(out)
    if len(value) >= 2 and value[0] == '"' and value[-1] == '"':
        value = value[1:-1]
    return value


def android_escape(text: str) -> str:
    value = text.replace("\\", "\\\\").replace("'", "\\'").replace('"', '\\"').replace("\n", "\\n")
    value = value.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    if value.startswith(("@", "?")):
        value = "\\" + value
    return value


def source_strings() -> list[tuple[str, str]]:
    root = ET.parse(SOURCE).getroot()
    items = []
    for element in root.findall("string"):
        if element.get("translatable") == "false":
            continue
        items.append((element.get("name"), android_unescape("".join(element.itertext()))))
    return items


def po_unquote(chunks: list[str]) -> str:
    return "".join(ast.literal_eval(chunk) for chunk in chunks)


def read_po(path: Path) -> dict[str, str]:
    """Lê um .po simples (sem plurais): msgid -> msgstr, pulando os vazios e os fuzzy."""
    if not path.exists():
        return {}
    entries: dict[str, str] = {}
    msgid: list[str] = []
    msgstr: list[str] = []
    target = None
    fuzzy = False

    def flush() -> None:
        nonlocal msgid, msgstr, fuzzy
        if msgid is not None and msgstr:
            key = po_unquote(msgid)
            value = po_unquote(msgstr)
            if key and value and not fuzzy:
                entries[key] = value
        msgid, msgstr, fuzzy = [], [], False

    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line:
            flush()
            target = None
            continue
        if line.startswith("#,") and "fuzzy" in line:
            fuzzy = True
        elif line.startswith("#"):
            continue
        elif line.startswith("msgid_plural") or line.startswith("msgstr["):
            target = None  # plurais do Windows não servem aqui
            msgstr = []
        elif line.startswith("msgid "):
            if msgid or msgstr:
                flush()
            msgid = [line[6:]]
            target = msgid
        elif line.startswith("msgstr "):
            msgstr = [line[7:]]
            target = msgstr
        elif line.startswith('"') and target is not None:
            target.append(line)
    flush()
    return entries


def po_quote(text: str) -> str:
    escaped = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")
    return f'"{escaped}"'


def placeholders(text: str) -> list[str]:
    return sorted(match.group(0) for match in PLACEHOLDER.finditer(text))


def translate(language: str) -> tuple[list[tuple[str, str]], list[str]]:
    own = read_po(I18N / f"{language}.po")
    desktop = read_po(REPO / "locale" / LANGUAGES[language] / "LC_MESSAGES" / "keytune.po")
    result, problems = [], []
    for name, text in source_strings():
        value = own.get(text)
        if value is None and not PLACEHOLDER.search(text):
            value = desktop.get(text)
        if value is None:
            problems.append(f"{language}: falta traduzir {name}: {text!r}")
            continue
        if placeholders(value) != placeholders(text):
            problems.append(f"{language}: marcadores diferentes em {name}: {text!r} -> {value!r}")
            continue
        result.append((name, value))
    return result, problems


def write_pot() -> None:
    lines = [
        "# Textos do KeyTune para Android. A origem é app/src/main/res/values/strings.xml.",
        'msgid ""',
        'msgstr ""',
        '"Content-Type: text/plain; charset=UTF-8\\n"',
        "",
    ]
    names: dict[str, list[str]] = {}
    for name, text in source_strings():
        names.setdefault(text, []).append(name)
    for text, keys in names.items():
        lines += [f"#. {', '.join(keys)}", f"msgid {po_quote(text)}", 'msgstr ""', ""]
    (I18N / "keytune-android.pot").write_text("\n".join(lines), encoding="utf-8")


def build(check_only: bool) -> int:
    failures = []
    for language in LANGUAGES:
        strings, problems = translate(language)
        failures += problems
        if check_only or problems:
            continue
        folder = RES / f"values-{language}"
        folder.mkdir(exist_ok=True)
        body = "\n".join(f'    <string name="{name}">{android_escape(value)}</string>' for name, value in strings)
        (folder / "strings.xml").write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n'
            "<!-- Gerado por android/scripts/po_to_strings.py a partir de android/i18n. Não edite à mão. -->\n"
            f"<resources>\n{body}\n</resources>\n",
            encoding="utf-8",
        )
    for problem in failures:
        print(problem, file=sys.stderr)
    return 1 if failures else 0


def main(argv: list[str]) -> int:
    command = argv[1] if len(argv) > 1 else "build"
    if command == "pot":
        write_pot()
        return 0
    if command in ("build", "check"):
        return build(check_only=command == "check")
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
