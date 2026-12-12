"""Check the production runner from the final bundle, installer or portable zip."""

from __future__ import annotations

import argparse
from pathlib import Path
import sys
import tempfile
from zipfile import ZipFile

from build_portable_plugin_runtime import MANIFEST, REPO_ROOT, TARGETS


FILES = tuple(target + ".exe" for target in TARGETS) + (MANIFEST, "QUICKJS-NG-LICENSE.txt")
ANCHOR = Path("_internal", "player", "plugins", MANIFEST)
WORKER_DIR = Path("portable_plugins")
SOURCE = b"""export function render(input) {
    return {version:1,id:"fixture",title:input.values.label,controls:[
      {id:"boundary",kind:"label",label:[typeof fetch,typeof require,typeof std,typeof os].join("/")}
    ]};
}"""


def check(worker_dir: Path | None = None, manifest: Path | None = None) -> None:
    # Scripts are also used directly from the repository, not just from uv.
    sys.path.insert(0, str(REPO_ROOT / "src"))
    from player.plugins.portable_windows_runtime import PortableWindowsViewRuntime

    runtime = PortableWindowsViewRuntime(package_dir=worker_dir, embedded_manifest=manifest)
    if not runtime.available():
        raise RuntimeError("The Windows portable runtime is not available or did not match its manifest.")
    for marker in ("Acessibilidade", "Escuta ágil"):
        result = runtime.render(SOURCE, {"event": None, "values": {"label": marker}, "playback": None})
        if (result.get("id"), result.get("title")) != ("fixture", marker):
            raise RuntimeError("The packaged native runtime failed to return the expected view.")
        if result.get("controls") != [{"id": "boundary", "kind": "label", "label": "undefined/undefined/undefined/undefined"}]:
            raise RuntimeError("A packaged runtime capability was unexpectedly present.")
    print(f"Verified Windows plugin runtime: {worker_dir or 'source checkout'}")


def check_zip(path: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="keytune-portable-smoke-") as temp, ZipFile(path) as archive:
        root = Path(temp)
        for name in [ANCHOR, *(WORKER_DIR / file for file in FILES)]:
            entry = name.as_posix()
            if archive.namelist().count(entry) != 1:
                raise RuntimeError(f"A required runtime file was absent or duplicated: {entry}")
            if archive.getinfo(entry).file_size > 16 * 1024 * 1024:
                raise RuntimeError(f"Unexpectedly large runtime file: {entry}")
            destination = root / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(archive.read(entry))
        check(root / WORKER_DIR, root / ANCHOR)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument("--bundle-dir", type=Path)
    target.add_argument("--portable-zip", type=Path)
    target.add_argument("--staging", type=Path)
    target.add_argument("--source-checkout", action="store_true")
    args = parser.parse_args()
    if args.bundle_dir:
        check((args.bundle_dir / WORKER_DIR).resolve(), (args.bundle_dir / ANCHOR).resolve())
    elif args.portable_zip:
        check_zip(args.portable_zip.resolve())
    elif args.source_checkout:
        check()
    else:
        check(args.staging.resolve(), (args.staging / MANIFEST).resolve())


if __name__ == "__main__":
    main()
