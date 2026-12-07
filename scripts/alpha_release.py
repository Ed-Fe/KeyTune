"""Prepara uma versão alfa para o workflow de release (canal alfa).

Comandos chamados pelo ``.github/workflows/release-windows.yml`` quando
há um push no branch ``alpha``:

``version``
    Calcula o número da alfa (``2.7.0-alpha.12``) a partir do ``APP_VERSION``
    do código, das tags de versão estável que já existem e do número da
    execução do workflow, e grava esse número em ``src/player/constants.py``
    para que o executável, os recursos adicionais e o instalador saiam com ele.
    Com ``--github-output``, escreve ``channel``, ``version``, ``tag`` e
    ``numeric`` (quatro números, para o instalador) no arquivo de saídas do
    GitHub Actions.

``notes``
    Escreve o corpo da release (português) e ``release-notes.en.md`` /
    ``release-notes.es.md`` a partir de ``docs/changelog/unreleased*.md``, com
    uma linha no topo avisando que é uma versão de testes. Escreve também as
    notas do app Android (``release-notes.android.md``, ``.android.en.md`` e
    ``.android.es.md``) a partir de ``android/docs/changelog/unreleased*.md``,
    que o app do celular mostra no lugar das notas do Windows.

``stamp``
    Grava no executável Windows a versão já calculada pelo job de planejamento.

O cálculo fica em ``src/player/update/channels.py``, o mesmo módulo que o app
usa para comparar versões, carregado direto pelo caminho do arquivo.
"""

from __future__ import annotations

import argparse
import importlib.util
import re
import subprocess
import sys
from pathlib import Path


PROJECT_ROOT = Path(__file__).resolve().parents[1]
CONSTANTS_PATH = PROJECT_ROOT / "src" / "player" / "constants.py"
INSTALLER_PATH = PROJECT_ROOT / "installer" / "keytune.iss"
CHANNELS_PATH = PROJECT_ROOT / "src" / "player" / "update" / "channels.py"
CHANGELOG_DIR = PROJECT_ROOT / "docs" / "changelog"
ANDROID_CHANGELOG_DIR = PROJECT_ROOT / "android" / "docs" / "changelog"
_APP_VERSION_PATTERN = re.compile(r'^APP_VERSION = "([^"]*)"$', re.MULTILINE)

NOTES_HEADERS = {
    "": "Versão alfa {version}, de testes, gerada do commit {commit}. Pode ter erros.",
    "en": "Alpha build {version}, for testing, made from commit {commit}. It may have bugs.",
    "es": "Versión alfa {version}, de pruebas, generada del commit {commit}. Puede tener errores.",
}


def load_channels():
    spec = importlib.util.spec_from_file_location("keytune_update_channels", CHANNELS_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def read_app_version(constants_text: str) -> str:
    match = _APP_VERSION_PATTERN.search(constants_text)
    if not match:
        raise SystemExit("APP_VERSION não encontrado em src/player/constants.py.")
    return match.group(1)


def replace_app_version(constants_text: str, version: str) -> str:
    if not _APP_VERSION_PATTERN.search(constants_text):
        raise SystemExit("APP_VERSION não encontrado em src/player/constants.py.")
    return _APP_VERSION_PATTERN.sub(f'APP_VERSION = "{version}"', constants_text, count=1)


def parse_ls_remote_tags(output: str) -> list[str]:
    tags = []
    for line in output.splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[1].startswith("refs/tags/"):
            tags.append(parts[1][len("refs/tags/"):])
    return tags


def remote_version_tags(remote: str = "origin") -> list[str]:
    """As tags v* do repositório remoto; a cópia do Actions não traz as tags."""
    try:
        result = subprocess.run(
            ["git", "ls-remote", "--tags", "--refs", remote, "refs/tags/v*"],
            cwd=PROJECT_ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
    except (OSError, subprocess.CalledProcessError) as exc:
        # Sem as tags a alfa poderia sair abaixo da última estável; melhor parar.
        raise SystemExit(f"Não foi possível listar as tags de {remote}: {exc}") from exc
    return parse_ls_remote_tags(result.stdout)


def build_notes(
    version: str,
    commit: str,
    changelog_dir: Path = CHANGELOG_DIR,
    *,
    skip_missing: bool = False,
) -> dict[str, str]:
    """{"": corpo em português, "en": ..., "es": ...}.

    Com *skip_missing*, um idioma sem ``unreleased.<idioma>.md`` fica de fora, em
    vez de virar só o aviso do topo.
    """
    short_commit = (commit or "").strip()[:7] or "?"
    notes = {}
    for language, header in NOTES_HEADERS.items():
        suffix = f".{language}" if language else ""
        source = changelog_dir / f"unreleased{suffix}.md"
        if skip_missing and not source.exists():
            continue
        text = source.read_text(encoding="utf-8").strip() if source.exists() else ""
        heading = header.format(version=version, commit=short_commit)
        notes[language] = f"{heading}\n\n{text}".strip() + "\n"
    return notes


def command_version(args) -> int:
    channels = load_channels()
    constants_text = CONSTANTS_PATH.read_text(encoding="utf-8")
    app_version = read_app_version(constants_text)
    tags = args.tag if args.tag else remote_version_tags(args.remote)
    version = channels.alpha_version(app_version, tags, args.build_number)
    numeric = channels.numeric_version(version)

    if args.write:
        CONSTANTS_PATH.write_text(replace_app_version(constants_text, version), encoding="utf-8")

    # Tudo pelo Python, em UTF-8: misturar com o Out-File do PowerShell 5 mistura codificações.
    outputs = {"channel": "alpha", "version": version, "tag": f"v{version}", "numeric": numeric}
    if args.github_output:
        with open(args.github_output, "a", encoding="utf-8") as output_file:
            for key, value in outputs.items():
                output_file.write(f"{key}={value}\n")
    print(version)
    return 0


def command_notes(args) -> int:
    output_dir = Path(args.output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    body_dir = ANDROID_CHANGELOG_DIR if args.platform == "android" else CHANGELOG_DIR
    notes = build_notes(args.version, args.commit, body_dir)
    (output_dir / "release-body.md").write_text(notes[""], encoding="utf-8")
    if args.platform != "android":
        for language in ("en", "es"):
            (output_dir / f"release-notes.{language}.md").write_text(notes[language], encoding="utf-8")
    # As do Android têm nome próprio, que o app do Windows ignora (ele procura release-notes.<idioma>.md).
    if args.platform != "windows":
        for language, text in build_notes(args.version, args.commit, ANDROID_CHANGELOG_DIR, skip_missing=True).items():
            (output_dir / android_notes_name(language)).write_text(text, encoding="utf-8")
    return 0


def command_stamp(args) -> int:
    constants_text = CONSTANTS_PATH.read_text(encoding="utf-8")
    CONSTANTS_PATH.write_text(replace_app_version(constants_text, args.version), encoding="utf-8")
    return 0


def command_check_stable(args) -> int:
    version = args.version
    app = read_app_version(CONSTANTS_PATH.read_text(encoding="utf-8"))
    installer = re.search(r'^\s*#define\s+AppVersion\s+"([^"]+)"', INSTALLER_PATH.read_text(encoding="utf-8"), re.MULTILINE)
    if installer is None or app != version or installer.group(1) != version:
        raise SystemExit(f"A tag estável {version} deve bater com APP_VERSION e AppVersion do instalador.")
    return 0


def android_notes_name(language: str) -> str:
    """``release-notes.android.md`` (português) ou ``release-notes.android.<idioma>.md``."""
    suffix = f".{language}" if language else ""
    return f"release-notes.android{suffix}.md"


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description="Prepara uma versão alfa do KeyTune.")
    subparsers = parser.add_subparsers(dest="command", required=True)

    version_parser = subparsers.add_parser("version", help="Calcula (e grava) o número da alfa.")
    version_parser.add_argument("--build-number", type=int, required=True, help="Número da execução do workflow.")
    version_parser.add_argument(
        "--tag",
        action="append",
        default=[],
        help="Tag já publicada (repita a opção). Sem ela, lê as tags v* do remoto.",
    )
    version_parser.add_argument("--remote", default="origin", help="Remoto de onde ler as tags.")
    version_parser.add_argument("--write", action="store_true", help="Grava a versão em src/player/constants.py.")
    version_parser.add_argument("--github-output", default="", help="Arquivo GITHUB_OUTPUT do Actions.")
    version_parser.set_defaults(handler=command_version)

    notes_parser = subparsers.add_parser("notes", help="Escreve as notas da release alfa.")
    notes_parser.add_argument("--version", required=True)
    notes_parser.add_argument("--commit", default="")
    notes_parser.add_argument("--output-dir", required=True)
    notes_parser.add_argument("--platform", choices=("both", "windows", "android"), default="both")
    notes_parser.set_defaults(handler=command_notes)

    stamp_parser = subparsers.add_parser("stamp", help="Grava a versão alfa calculada pelo planejamento.")
    stamp_parser.add_argument("--version", required=True)
    stamp_parser.set_defaults(handler=command_stamp)

    stable_parser = subparsers.add_parser("check-stable", help="Confere a versão da tag, do app e do instalador.")
    stable_parser.add_argument("--version", required=True)
    stable_parser.set_defaults(handler=command_check_stable)
    return parser.parse_args(argv)


def main(argv=None) -> int:
    args = parse_args(argv)
    return args.handler(args)


if __name__ == "__main__":
    raise SystemExit(main())
