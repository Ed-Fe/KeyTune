"""Compare KeyTune's visionOS client with the one yt-dlp uses.

KeyTune asks YouTube for the audio the way yt-dlp's ``visionos`` client does
(``src/player/youtube_music/youtubejs/lib/visionos.mjs``). Those values only
change when YouTube starts refusing them, and yt-dlp usually updates first. This
script reads yt-dlp's ``yt_dlp/extractor/youtube/_base.py`` and reports any
difference, so the weekly workflow can open an issue.

Exit codes: 0 = same values, 1 = different (report on stdout), 2 = could not check.

    python scripts/check_visionos_client.py
    python scripts/check_visionos_client.py --yt-dlp-source path/to/_base.py
"""

from __future__ import annotations

import argparse
import ast
import re
import sys
import urllib.request
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parents[1]
KEYTUNE_CLIENT = PROJECT_ROOT / "src" / "player" / "youtube_music" / "youtubejs" / "lib" / "visionos.mjs"
YT_DLP_SOURCE_URL = "https://raw.githubusercontent.com/yt-dlp/yt-dlp/master/yt_dlp/extractor/youtube/_base.py"
FIELDS = ("clientName", "clientVersion", "deviceMake", "deviceModel", "userAgent", "osName", "osVersion")
CLIENT_ID = "INNERTUBE_CONTEXT_CLIENT_NAME"


class CheckError(Exception):
    """The values could not be read from one of the sources."""


def ytdlp_visionos_client(source: str) -> dict:
    """The ``visionos`` client fields from yt-dlp's source, plus its numeric id."""
    try:
        tree = ast.parse(source)
    except SyntaxError as exc:
        raise CheckError(f"yt-dlp source does not parse: {exc}") from exc
    for node in ast.walk(tree):
        if not isinstance(node, ast.Dict):
            continue
        for key, value in zip(node.keys, node.values):
            if isinstance(key, ast.Constant) and key.value == "visionos":
                try:
                    entry = ast.literal_eval(value)
                except ValueError as exc:
                    raise CheckError("yt-dlp's visionos entry is no longer a plain literal") from exc
                client = dict(entry.get("INNERTUBE_CONTEXT", {}).get("client", {}))
                client[CLIENT_ID] = entry.get(CLIENT_ID)
                return client
    raise CheckError("yt-dlp no longer defines a visionos client")


def keytune_visionos_client(source: str) -> dict:
    """The fields of ``VISIONOS_CLIENT`` and ``VISIONOS_CLIENT_ID`` in visionos.mjs."""
    block = re.search(r"VISIONOS_CLIENT\s*=\s*Object\.freeze\(\{(.*?)\}\)", source, re.S)
    client_id = re.search(r"VISIONOS_CLIENT_ID\s*=\s*(\d+)", source)
    if not block or not client_id:
        raise CheckError("VISIONOS_CLIENT or VISIONOS_CLIENT_ID not found in visionos.mjs")
    client = dict(re.findall(r'(\w+):\s*"([^"]*)"', block.group(1)))
    client[CLIENT_ID] = int(client_id.group(1))
    return client


def differences(keytune: dict, ytdlp: dict) -> list[tuple[str, object, object]]:
    return [
        (field, keytune.get(field), ytdlp.get(field))
        for field in (*FIELDS, CLIENT_ID)
        if keytune.get(field) != ytdlp.get(field)
    ]


def report(changes: list[tuple[str, object, object]]) -> str:
    lines = [
        "yt-dlp changed its `visionos` client. KeyTune still sends the old values, so YouTube.js may",
        "start failing and every track would fall back to yt-dlp (slower).",
        "",
        f"Update `VISIONOS_CLIENT` in `{KEYTUNE_CLIENT.relative_to(PROJECT_ROOT).as_posix()}`, test a few",
        "tracks, and ship it in the YouTube.js resource.",
        "",
        "| Field | KeyTune | yt-dlp |",
        "| --- | --- | --- |",
    ]
    lines += [f"| `{field}` | `{ours}` | `{theirs}` |" for field, ours, theirs in changes]
    lines += ["", f"Source: {YT_DLP_SOURCE_URL}"]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--yt-dlp-source", type=Path, help="Local copy of yt-dlp's _base.py (default: download it).")
    args = parser.parse_args(argv)
    try:
        if args.yt_dlp_source:
            ytdlp_source = args.yt_dlp_source.read_text(encoding="utf-8")
        else:
            with urllib.request.urlopen(YT_DLP_SOURCE_URL, timeout=30) as response:
                ytdlp_source = response.read().decode("utf-8")
        changes = differences(
            keytune_visionos_client(KEYTUNE_CLIENT.read_text(encoding="utf-8")),
            ytdlp_visionos_client(ytdlp_source),
        )
    except (CheckError, OSError) as exc:
        print(f"Could not compare the visionOS client: {exc}", file=sys.stderr)
        return 2
    if not changes:
        print("KeyTune's visionOS client matches yt-dlp.")
        return 0
    print(report(changes))
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
