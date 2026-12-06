"""Build and stage the Windows portable plugin runtime from a pinned QuickJS source."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import urllib.request


QUICKJS_COMMIT = "d7215b0ad3fc2c562e8317fd9bca058fd4863804"
QUICKJS_SHA256 = "a49defe70cbcae9226d9fac025af116e87ebae2440dcff1ca3c80b79e1cdef0b"
QUICKJS_URL = f"https://codeload.github.com/quickjs-ng/quickjs/tar.gz/{QUICKJS_COMMIT}"
MAX_DOWNLOAD = 16 * 1024 * 1024
TARGETS = ("keytune-portable-view-launcher", "keytune-portable-view-worker")
MANIFEST = "runtime-sha256.json"
REPO_ROOT = Path(__file__).resolve().parents[1]


def prepare_source(build_dir: Path) -> Path:
    with urllib.request.urlopen(QUICKJS_URL, timeout=60) as response:
        archive_bytes = response.read(MAX_DOWNLOAD + 1)
    if len(archive_bytes) > MAX_DOWNLOAD or hashlib.sha256(archive_bytes).hexdigest() != QUICKJS_SHA256:
        raise RuntimeError("QuickJS source archive failed its pinned SHA-256 check.")

    source_root = build_dir / "vendor"
    # This directory holds build-time dependencies only. Extract into a new directory,
    # never into an existing source tree containing local changes or links.
    source_root.mkdir()
    with tarfile.open(fileobj=io.BytesIO(archive_bytes), mode="r:gz") as archive:
        archive.extractall(source_root, filter="data")
    source_dir = source_root / f"quickjs-{QUICKJS_COMMIT}"
    if not (source_dir / "quickjs.c").is_file() or not (source_dir / "LICENSE").is_file():
        raise RuntimeError("Pinned QuickJS archive did not provide the expected source and license.")
    return source_dir


def build(build_dir: Path, staging: Path) -> None:
    if sys.platform != "win32":
        raise RuntimeError("This packaging step requires Windows and MSVC x64 CMake tools.")
    build_dir.mkdir(parents=True)
    source_dir = prepare_source(build_dir)
    cmake_dir = build_dir / "cmake"
    subprocess.run([
        "cmake", "-S", str(REPO_ROOT / "runtime" / "portable_plugins"), "-B", str(cmake_dir),
        "-A", "x64", f"-DQUICKJS_SOURCE_DIR={source_dir}",
    ], check=True)
    subprocess.run([
        "cmake", "--build", str(cmake_dir), "--config", "Release", "--target", *TARGETS, "--parallel",
    ], check=True)

    staging.mkdir(parents=True)
    files = {}
    for target in TARGETS:
        name = target + ".exe"
        output = staging / name
        shutil.copyfile(cmake_dir / "Release" / name, output)
        with output.open("rb") as stream:
            files[name] = hashlib.file_digest(stream, "sha256").hexdigest()
    (staging / MANIFEST).write_bytes(
        (json.dumps({"schema_version": 1, "files": files}, sort_keys=True, indent=2) + "\n").encode("ascii")
    )
    shutil.copyfile(source_dir / "LICENSE", staging / "QUICKJS-NG-LICENSE.txt")


def bundle(staging: Path, bundle_dir: Path) -> None:
    embedded_manifest = bundle_dir / "_internal" / "player" / "plugins" / MANIFEST
    if not (bundle_dir / "KeyTune.exe").is_file():
        raise RuntimeError("The PyInstaller KeyTune executable is missing.")
    if embedded_manifest.read_bytes() != (staging / MANIFEST).read_bytes():
        raise RuntimeError("The PyInstaller bundle did not embed the matching runtime manifest.")
    shutil.copytree(staging, bundle_dir / "portable_plugins")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    builder = commands.add_parser("build")
    builder.add_argument("--build-dir", required=True, type=Path)
    builder.add_argument("--staging", required=True, type=Path)
    bundler = commands.add_parser("bundle")
    bundler.add_argument("--staging", required=True, type=Path)
    bundler.add_argument("--bundle-dir", required=True, type=Path)
    args = parser.parse_args()
    if args.action == "build":
        build(args.build_dir.resolve(), args.staging.resolve())
    else:
        bundle(args.staging.resolve(), args.bundle_dir.resolve())


if __name__ == "__main__":
    main()
