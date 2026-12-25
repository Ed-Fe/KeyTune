"""Gera `update_reference.json`: o que o KeyTune em Python responde nas contas da atualização.

Os testes de `tests/python_contract.rs` conferem que a versão em Rust responde igual. Este
arquivo carrega o `player/update/service.py` de verdade (sem a janela e sem o wxPython) e roda
os mesmos casos, sem rede: as respostas da internet são trocadas por textos prontos.

    python -I rust/crates/keytune-update/tests/data/generate_update_reference.py > update_reference.json

Quando o Python mudar, rode de novo e leia o que mudou no JSON. O teste
`the_reference_is_what_python_answers_today` refaz isto e falha se o arquivo ficou velho.
"""

from __future__ import annotations

import importlib
import json
import sys
import tempfile
import types
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[5]
SOURCE = ROOT / "src"


def load_service():
    """O `service.py` sem o pacote `player.update`, que importa a janela (wxPython)."""
    sys.path.insert(0, str(SOURCE))
    player = types.ModuleType("player")
    player.__path__ = [str(SOURCE / "player")]
    update = types.ModuleType("player.update")
    update.__path__ = [str(SOURCE / "player" / "update")]
    sys.modules["player"] = player
    sys.modules["player.update"] = update
    player.update = update
    return importlib.import_module("player.update.service")


service = load_service()
constants = importlib.import_module("player.constants")

MARKER = "KeyTune-Rust.txt"


def asset(tag: str, name: str, size=10) -> dict:
    return {"name": name, "browser_download_url": f"https://example.invalid/{tag}/{name}", "size": size}


def release(tag: str, *, prerelease=False, names=None, body=None, **extra) -> dict:
    names = ["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", MARKER] if names is None else names
    payload = {
        "tag_name": tag,
        "name": f"KeyTune {tag}",
        "prerelease": prerelease,
        "draft": False,
        "html_url": f"https://example.invalid/{tag}",
        "body": f"Notas {tag}" if body is None else body,
        "assets": [asset(tag, name) for name in names],
    }
    payload.update(extra)
    return payload


# --- versões ---------------------------------------------------------------------------------

VERSION_PAIRS = [
    ("3.0.0", "2.9.9"),
    ("2.9.9", "3.0.0"),
    ("3.0.0", "3.0.0"),
    ("3.0.1", "3.0.0"),
    ("3.1.0-alpha.1", "3.0.0"),
    ("3.0.0-alpha.9", "3.0.0"),
    ("3.0.0", "3.0.0-alpha.9"),
    ("3.1.0-alpha.10", "3.1.0-alpha.9"),
    ("3.1.0-alpha.9", "3.1.0-alpha.10"),
    ("3.1.0-alpha.2", "3.1.0-alpha.2"),
    ("3.1.0", "3.1.0-alpha.99"),
    ("v3.0.0", "2.8.1"),
    ("V3.0.0", "2.8.1"),
    ("KeyTune 3.0.0", "2.8.1"),
    ("v2.8.1", "v3.0.0"),
    ("3.0", "3.0.0"),
    ("3", "2.9.9"),
    ("3.0.0+build.5", "3.0.0"),
    ("3.0.1+build.5", "3.0.0"),
    ("2.10.0", "2.9.0"),
    ("2.9.0", "2.10.0"),
    ("3.0.0-rc.1", "3.0.0-alpha.3"),
    ("3.0.0-alpha", "3.0.0-alpha.1"),
    ("3.0.0-alpha.1", "3.0.0-alpha"),
    ("3.0.0-alpha.1.2", "3.0.0-alpha.1"),
    ("1.0.0-alpha.beta", "1.0.0-alpha.1"),
    ("1.0.0-alpha.1", "1.0.0-alpha.beta"),
    ("3.0.0.1", "3.0.0"),
    ("3.0.0", "3.0.0.1"),
    ("", "3.0.0"),
    ("3.0.0", ""),
    ("abc", "3.0.0"),
    ("3.0.0", "abc"),
    ("  3.0.1  ", "3.0.0"),
    ("3.0.0-ALPHA.2", "3.0.0-alpha.1"),
    ("2.0.0", "3.0.0-alpha.1"),
    ("3.0.0-alpha.1", "2.99.99"),
    ("10.0.0", "9.99.99"),
    ("3.0.0", "3.0.0-0"),
    ("3.0.0-1", "3.0.0-alpha.1"),
]


def versions() -> list[dict]:
    cases = []
    for candidate, current in VERSION_PAIRS:
        cases.append(
            {
                "candidate": candidate,
                "current": current,
                "newer": service.is_newer_version(candidate, current),
                "normalized_candidate": service.normalize_version(candidate),
                "normalized_current": service.normalize_version(current),
                "compare": service.channels.compare_versions(candidate, current),
                "prerelease_candidate": service.channels.is_prerelease_version(candidate),
            }
        )
    return cases


# --- checksum --------------------------------------------------------------------------------

HASH = "0123456789abcdef" * 4
UPPER = HASH.upper()
OTHER = "fedcba9876543210" * 4

CHECKSUM_TEXTS = [
    f"{HASH}  KeyTune-Setup.exe\n",
    f"{HASH} *KeyTune-Setup.exe\r\n",
    f"{UPPER}  KeyTune-Setup.exe",
    HASH,
    f"  {HASH}  \n",
    f"sha256:{HASH}",
    f"SHA256 ({'KeyTune-Setup.exe'}) = {HASH}",
    f"{HASH}\n{OTHER}\n",
    f"{OTHER}  a\n{HASH}  b\n",
    f"\ufeff{HASH}  KeyTune-Setup.exe\n",
    HASH[:63],
    HASH + "0",
    HASH + "_",
    "x" + HASH,
    HASH + "x",
    "g" * 64,
    "",
    "   \n",
    "sem hash nenhum",
    f"{HASH}-{OTHER}",
    f"hash={HASH}.",
]


def checksums() -> list[dict]:
    cases = []
    for text in CHECKSUM_TEXTS:
        with mock.patch.object(service, "_download_text", return_value=text):
            try:
                expected = service._download_expected_checksum("https://example.invalid/x.sha256")
            except service.UpdateError:
                expected = None
        cases.append({"text": text, "expected": expected})
    return cases


# --- o JSON da release ------------------------------------------------------------------------

LOCALIZED = {"https://example.invalid/v3.1.0/release-notes.en.md": "  English notes\n"}


def payload_cases() -> list[dict]:
    full = ["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256", MARKER]
    cases = [
        ("a normal release", release("v3.1.0"), False, "pt_BR"),
        ("a release with every file, for the installer", release("v3.1.0", names=full), False, "pt_BR"),
        ("a release with every file, for the portable", release("v3.1.0", names=full), True, "pt_BR"),
        ("a portable release without the zip", release("v3.1.0"), True, "pt_BR"),
        ("only the zip, for the installer", release("v3.1.0", names=["KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256", MARKER]), False, "pt_BR"),
        ("a differently named setup", release("v3.1.0", names=["Other-SETUP.exe", "Other-SETUP.exe.sha256", MARKER]), False, "pt_BR"),
        ("upper case asset names", release("v3.1.0", names=["KEYTUNE-SETUP.EXE", "KEYTUNE-SETUP.EXE.SHA256", MARKER]), False, "pt_BR"),
        ("no checksum", release("v3.1.0", names=["KeyTune-Setup.exe", MARKER]), False, "pt_BR"),
        ("a checksum of another file", release("v3.1.0", names=["KeyTune-Setup.exe", "Other.exe.sha256", MARKER]), False, "pt_BR"),
        ("a prerelease", release("v3.1.0-alpha.4", prerelease=True), False, "pt_BR"),
        ("an alpha tag not marked as prerelease", release("v3.1.0-alpha.4"), False, "pt_BR"),
        ("a stable tag marked as prerelease", release("v3.1.0", prerelease=True), False, "pt_BR"),
        ("english notes", release("v3.1.0", names=["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", MARKER, "release-notes.en.md"]), False, "en"),
        ("english notes asset missing", release("v3.1.0"), False, "en"),
        ("spanish notes asked, only english published", release("v3.1.0", names=["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", MARKER, "release-notes.en.md"]), False, "es"),
        ("empty language", release("v3.1.0"), False, ""),
        ("notes with spaces", release("v3.1.0", body="  \n  Novidades \n\n"), False, "pt_BR"),
        ("no body", {**release("v3.1.0"), "body": None}, False, "pt_BR"),
        ("no name", {k: v for k, v in release("v3.1.0").items() if k != "name"}, False, "pt_BR"),
        ("no tag, version in the name", {**release("v3.1.0"), "tag_name": ""}, False, "pt_BR"),
        ("no tag and no name", {**release("v3.1.0"), "tag_name": "", "name": ""}, False, "pt_BR"),
        ("assets not a list", {**release("v3.1.0"), "assets": None}, False, "pt_BR"),
        ("no assets key", {k: v for k, v in release("v3.1.0").items() if k != "assets"}, False, "pt_BR"),
        ("empty assets", release("v3.1.0", names=[]), False, "pt_BR"),
        ("empty download url", {**release("v3.1.0"), "assets": [{"name": "KeyTune-Setup.exe", "browser_download_url": "", "size": 5}]}, False, "pt_BR"),
        ("size as text", {**release("v3.1.0"), "assets": [{**asset("v3.1.0", "KeyTune-Setup.exe"), "size": " 1234 "}, asset("v3.1.0", "KeyTune-Setup.exe.sha256")]}, False, "pt_BR"),
        ("size missing", {**release("v3.1.0"), "assets": [{"name": "KeyTune-Setup.exe", "browser_download_url": "https://example.invalid/s"}, asset("v3.1.0", "KeyTune-Setup.exe.sha256")]}, False, "pt_BR"),
        ("real GitHub fields around the files", real_github_release(), False, "pt_BR"),
        ("real GitHub fields, portable", real_github_release(), True, "pt_BR"),
    ]
    results = []
    for title, payload, portable, language in cases:
        notes = {}
        for item in payload.get("assets") or []:
            if isinstance(item, dict) and str(item.get("name", "")).lower().startswith("release-notes."):
                notes[item["browser_download_url"]] = "  English notes\n" if item["name"].endswith(".en.md") else ""

        def download(url, **_kwargs):
            if url in notes:
                return notes[url]
            raise service.UpdateError("sem texto")

        with (
            mock.patch.object(service, "_in_portable_mode", return_value=portable),
            mock.patch.object(service, "get_active_language", return_value=language),
            mock.patch.object(service, "_download_text", side_effect=download),
            mock.patch.object(service, "APP_VERSION", "3.0.0"),
        ):
            try:
                info = service._update_info_from_payload(payload)
                answer = {
                    key: getattr(info, key)
                    for key in (
                        "current_version",
                        "latest_version",
                        "release_name",
                        "release_page_url",
                        "release_notes",
                        "archive_name",
                        "archive_url",
                        "archive_size_bytes",
                        "checksum_name",
                        "checksum_url",
                        "prerelease",
                    )
                }
                error = None
            except service.UpdateError as exc:
                answer, error = None, str(exc)
            has_archive = None
            with mock.patch.object(service, "_in_portable_mode", return_value=portable):
                has_archive = service._release_has_archive(payload)
        results.append(
            {
                "title": title,
                "payload": payload,
                "portable": portable,
                "language": language,
                "notes": notes,
                "info": answer,
                "error": error,
                "has_archive": has_archive,
            }
        )
    return results


def real_github_release() -> dict:
    """A resposta da API do GitHub com os campos que o KeyTune não lê, como ela vem de verdade."""
    names = ["KeyTune-Setup.exe", "KeyTune-Setup.exe.sha256", "KeyTune-Portable.zip", "KeyTune-Portable.zip.sha256", MARKER, "release-notes.en.md"]
    assets = []
    for number, name in enumerate(names, start=1):
        assets.append(
            {
                "url": f"https://api.github.com/repos/ed-fe/KeyTune/releases/assets/{number}",
                "id": number,
                "node_id": f"RA_{number}",
                "name": name,
                "label": None,
                "uploader": {"login": "github-actions[bot]", "id": 41898282, "type": "Bot", "site_admin": False},
                "content_type": "application/octet-stream",
                "state": "uploaded",
                "size": 50_000_000 + number,
                "digest": f"sha256:{HASH}",
                "download_count": 3,
                "created_at": "2026-01-02T03:04:05Z",
                "updated_at": "2026-01-02T03:04:06Z",
                "browser_download_url": f"https://github.com/ed-fe/KeyTune/releases/download/v3.1.0/{name}",
            }
        )
    return {
        "url": "https://api.github.com/repos/ed-fe/KeyTune/releases/1",
        "assets_url": "https://api.github.com/repos/ed-fe/KeyTune/releases/1/assets",
        "upload_url": "https://uploads.github.com/repos/ed-fe/KeyTune/releases/1/assets{?name,label}",
        "html_url": "https://github.com/ed-fe/KeyTune/releases/tag/v3.1.0",
        "id": 1,
        "author": {"login": "ed-fe", "id": 1, "type": "User", "site_admin": False},
        "node_id": "RE_1",
        "tag_name": "v3.1.0",
        "target_commitish": "main",
        "name": "KeyTune 3.1.0",
        "draft": False,
        "immutable": False,
        "prerelease": False,
        "created_at": "2026-01-02T03:04:00Z",
        "updated_at": "2026-01-02T03:04:07Z",
        "published_at": "2026-01-02T03:04:07Z",
        "assets": assets,
        "tarball_url": "https://api.github.com/repos/ed-fe/KeyTune/tarball/v3.1.0",
        "zipball_url": "https://api.github.com/repos/ed-fe/KeyTune/zipball/v3.1.0",
        "body": "## Novidades\n\n- Mais rápido.\n",
        "reactions": {"url": "x", "total_count": 0, "+1": 0, "-1": 0},
    }


# --- a procura da atualização na lista de releases ----------------------------------------------


def many(count: int, first: int, names=None) -> list[dict]:
    """Releases de 3.0.<first> para baixo, sem o marcador do Rust se `names` não o trouxer."""
    return [release(f"v2.{first - number}.0", names=names) for number in range(count)]


CHECK_CASES = [
    ("a newer alpha wins over the stable", "3.0.0", "alpha", [[release("v3.1.0-alpha.5", prerelease=True), release("v3.0.5")]]),
    ("the stable channel skips the alpha", "3.0.0", "stable", [[release("v3.1.0-alpha.5", prerelease=True), release("v3.0.5")]]),
    ("already on the newest", "3.0.5", "alpha", [[release("v3.0.5"), release("v3.0.4")]]),
    ("running a newer alpha than the published stable", "3.2.0-alpha.1", "alpha", [[release("v3.0.5")]]),
    ("the way back: 3.0.0 against the old 2.x releases", "3.0.0", "alpha", [[release("v2.9.9"), release("v2.9.8")]]),
    ("the way back, stable", "3.0.0", "stable", [[release("v2.9.9"), release("v2.9.8")]]),
    ("a python build against a newer release", "2.9.9", "stable", [[release("v3.0.0")]]),
    ("an alpha of the same number is older than the stable", "3.1.0-alpha.7", "alpha", [[release("v3.1.0")]]),
    ("the stable of the same number is not older than the alpha", "3.1.0", "alpha", [[release("v3.1.0-alpha.7", prerelease=True)]]),
    ("a release still uploading is skipped", "3.0.0", "alpha", [[release("v3.2.0", names=["KeyTune-Setup.exe", MARKER]), release("v3.1.0")]]),
    ("a draft is skipped", "3.0.0", "alpha", [[release("v3.2.0", draft=True), release("v3.1.0")]]),
    ("no releases at all", "3.0.0", "alpha", [[]]),
    ("the match is on the second page", "3.0.0", "alpha", [many(30, 40, names=["Other.zip"]), [release("v3.5.0")]]),
    ("the match is on the third page", "3.0.0", "alpha", [many(30, 80, names=["Other.zip"]), many(30, 50, names=["Other.zip"]), [release("v3.6.0")]]),
    ("a short first page stops the search", "3.0.0", "alpha", [many(5, 20, names=["Other.zip"]), [release("v3.5.0")]]),
    ("a tag with the same number twice", "3.0.0", "alpha", [[release("v3.1.0"), release("v3.1.0")]]),
    ("an unreadable tag is ignored", "3.0.0", "alpha", [[release("nightly"), release("v3.1.0")]]),
]


def pick_for_stable(pages):
    """O que `/releases/latest` devolve: a primeira que não é rascunho nem pré-release."""
    for page in pages:
        for item in page:
            if not item.get("draft") and not item.get("prerelease"):
                return item
    raise service.UpdateError("Not Found")


def checks() -> list[dict]:
    results = []
    for title, app_version, channel, pages in CHECK_CASES:
        def fetch_list(url):
            number = int(url.rsplit("page=", 1)[1])
            return list(pages[number - 1]) if number <= len(pages) else []

        with (
            mock.patch.object(service, "APP_VERSION", app_version),
            mock.patch.object(service, "_in_portable_mode", return_value=False),
            mock.patch.object(service, "get_active_language", return_value="pt_BR"),
            mock.patch.object(service, "_fetch_json_list", side_effect=fetch_list),
            mock.patch.object(service, "_fetch_json", side_effect=lambda url: pick_for_stable(pages)),
            mock.patch.object(service, "_download_text", side_effect=service.UpdateError("sem texto")),
        ):
            try:
                found = service.check_for_update(channel)
                latest = found.latest_version if found else None
            except service.UpdateError as exc:
                latest = f"erro: {exc}"
        results.append({"title": title, "app_version": app_version, "channel": channel, "pages": pages, "latest": latest})
    return results


# --- a anotação de atualização pendente -----------------------------------------------------------

PENDING_FILES = [
    ('{"target_version": "2.4.0", "from_version": "2.3.1"}', "2.3.1"),
    ('{"target_version": "2.4.0", "from_version": "2.3.1"}', "2.4.0"),
    ('{"target_version": "2.4.0", "from_version": "2.3.1"}', "2.5.0"),
    ('{"target_version": "v3.0.0", "from_version": "2.9.9"}', "2.9.9"),
    ('{"target_version": "v3.0.0", "from_version": "2.9.9"}', "3.0.0"),
    ('{"target_version": "3.1.0-alpha.2", "from_version": "3.0.0"}', "3.0.0"),
    ('{"target_version": "3.1.0-alpha.2", "from_version": "3.0.0"}', "3.1.0"),
    ('{"target_version": "3.0.0", "from_version": "3.1.0-alpha.2"}', "3.1.0-alpha.2"),
    ('{"target_version": "", "from_version": "2.3.1"}', "2.3.1"),
    ('{"from_version": "2.3.1"}', "2.3.1"),
    ('{"target_version": null}', "2.3.1"),
    ("[]", "2.3.1"),
    ('"2.4.0"', "2.3.1"),
    ("not json", "2.3.1"),
    ("", "2.3.1"),
]


def pending() -> dict:
    with tempfile.TemporaryDirectory() as folder:
        marker = Path(folder) / "pending_update.json"
        written = []
        for target, current in (("2.4.0", "2.3.1"), ("v3.0.0", "v2.9.9"), ("3.1.0-alpha.2", "3.0.0")):
            with (
                mock.patch.object(service, "_pending_update_path", return_value=marker),
                mock.patch.object(service, "APP_VERSION", current),
            ):
                service.record_pending_update(target)
            written.append({"target": target, "current": current, "text": marker.read_text(encoding="utf-8")})
        cases = []
        for text, current in PENDING_FILES:
            marker.write_text(text, encoding="utf-8")
            with (
                mock.patch.object(service, "_pending_update_path", return_value=marker),
                mock.patch.object(service, "APP_VERSION", current),
            ):
                failed = service.take_failed_update()
            cases.append(
                {
                    "file": text,
                    "current": current,
                    "failed": None if failed is None else {"target_version": failed.target_version, "current_version": failed.current_version},
                    "left_behind": marker.exists(),
                }
            )
    return {"written": written, "cases": cases}


def main() -> None:
    reference = {
        "note": "Gerado por tests/data/generate_update_reference.py com o service.py do KeyTune em Python.",
        "constants": {
            "setup": constants.WINDOWS_SETUP_EXECUTABLE_NAME,
            "setup_checksum": constants.WINDOWS_SETUP_CHECKSUM_NAME,
            "portable": constants.WINDOWS_PORTABLE_ARCHIVE_NAME,
            "portable_checksum": constants.WINDOWS_PORTABLE_CHECKSUM_NAME,
            "updater": constants.WINDOWS_UPDATER_EXECUTABLE_NAME,
            "owner": constants.GITHUB_REPOSITORY_OWNER,
            "name": constants.GITHUB_REPOSITORY_NAME,
            "owner_env": service.UPDATE_REPOSITORY_OWNER_ENV,
            "name_env": service.UPDATE_REPOSITORY_NAME_ENV,
            "silent_flags": list(service._SILENT_INSTALL_FLAGS),
            "pending_file": service._PENDING_UPDATE_FILE_NAME,
            "release_notes_asset": service.release_notes_asset_name("en"),
        },
        "versions": versions(),
        "checksums": checksums(),
        "payloads": payload_cases(),
        "checks": checks(),
        "pending": pending(),
    }
    text = json.dumps(reference, ensure_ascii=False, indent=1, sort_keys=True)
    sys.stdout.buffer.write((text + "\n").encode("utf-8"))


if __name__ == "__main__":
    main()
