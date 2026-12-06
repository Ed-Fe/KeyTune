"""Inspect and stage portable packages as inert bytes. Never extracts or activates code."""

from __future__ import annotations

from dataclasses import dataclass
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import stat
import tempfile
from threading import Lock
import zipfile
import zlib

from .manifest import PLUGIN_ID_RE, PluginManifest, PluginPermission
from .marketplace import MarketplaceEntry

MANIFEST_PATH = "keytune-plugin.json"
MAX_ARCHIVE_BYTES = 4 * 1024 * 1024
MAX_UNPACKED_BYTES = 8 * 1024 * 1024
MAX_MEMBERS = 128
MAX_MANIFEST_BYTES = 64 * 1024
MAX_SCRIPT_BYTES = 256 * 1024
MAX_INSTALLED = 64
_STORE_LOCK = Lock()
_COMPONENT = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_.-]{0,63}")
_RESERVED = re.compile(r"(?i)(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)")


class PackageError(ValueError):
    pass


@dataclass(frozen=True, slots=True)
class InactivePackage:
    manifest: PluginManifest
    sha256: str


def _unique_keys(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise PackageError("duplicate manifest field")
        obj[key] = value
    return obj


def _reject_constant(_):
    raise PackageError("non-finite manifest value")


def _strict_manifest(body):
    data = json.loads(body, object_pairs_hook=_unique_keys, parse_constant=_reject_constant)
    mandatory = ("id", "name", "version", "api_version", "entrypoint", "author", "runtime", "minimum_keytune_version")
    if not isinstance(data, dict) or any(not isinstance(data.get(field), str) for field in mandatory):
        raise PackageError("portable manifest requires explicit string metadata")
    if "platforms" not in data:
        raise PackageError("missing portable platform metadata")
    for label, limit in (("name", 120), ("author", 120), ("description", 2048)):
        value = data.get(label, "")
        if type(value) is not str or len(value.encode("utf-16-le")) > limit * 2:
            raise PackageError("invalid display metadata")
        if any(ord(c) < 32 or 127 <= ord(c) <= 159 or c in "\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069" for c in value):
            raise PackageError("invalid display metadata")
    return PluginManifest.from_dict(data)


def _bounded_read(archive, entry, maximum):
    if entry is None or entry.file_size > maximum:
        raise PackageError("required package member is missing or too large")
    with archive.open(entry) as stream:
        content = stream.read(maximum + 1)
    if len(content) != entry.file_size:
        raise PackageError("package member size does not match its directory record")
    return content


def _validate_members(archive):
    entries = archive.infolist()
    if len(entries) > MAX_MEMBERS or sum(item.file_size for item in entries) > MAX_UNPACKED_BYTES:
        raise PackageError("package exceeds content limits")
    files = {}
    paths = {}
    explicit = set()
    for entry in entries:
        original = entry.orig_filename
        is_dir = entry.is_dir()
        name = original[:-1] if is_dir and original.endswith("/") else original
        parts = name.split("/")
        mode = stat.S_IFMT(entry.external_attr >> 16)
        if (
            len(name) > 240 or len(parts) > 8
            or any(not _COMPONENT.fullmatch(part) or part.endswith(".") or _RESERVED.match(part) for part in parts)
            or mode not in (0, stat.S_IFDIR if is_dir else stat.S_IFREG)
            or entry.flag_bits & 1 or entry.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
            or (is_dir and entry.file_size != 0)
        ):
            raise PackageError("invalid archive member")
        for i in range(1, len(parts) + 1):
            component_path = "/".join(parts[:i])
            directory = is_dir or i < len(parts)
            key = component_path.lower()
            value = (component_path, directory)
            if key in paths and paths[key] != value:
                raise PackageError("conflicting archive paths")
            paths[key] = value
        if name in explicit:
            raise PackageError("duplicate archive member")
        explicit.add(name)
        if not is_dir:
            files[name] = entry
    return files


def inspect_package(payload: bytes, *, platform="windows", api_version="3.0",
                    keytune_version: str, catalog_entry: MarketplaceEntry | None = None) -> InactivePackage:
    inspected, _source = _inspect_package(payload, platform=platform, api_version=api_version,
                                          keytune_version=keytune_version, catalog_entry=catalog_entry)
    return inspected


def _inspect_package(payload: bytes, *, platform="windows", api_version="3.0",
                     keytune_version: str, catalog_entry: MarketplaceEntry | None = None):
    if type(payload) is not bytes or not 0 < len(payload) <= MAX_ARCHIVE_BYTES:
        raise PackageError("archive size is invalid")
    digest = hashlib.sha256(payload).hexdigest()
    if catalog_entry is not None:
        if catalog_entry.sha256 != digest:
            raise PackageError("catalog checksum mismatch")
        if catalog_entry.api_version is None or catalog_entry.minimum_keytune_version is None:
            raise PackageError("portable catalog entry lacks compatibility metadata")
    try:
        with zipfile.ZipFile(BytesIO(payload)) as archive:
            files = _validate_members(archive)
            body = _bounded_read(archive, files.get(MANIFEST_PATH), MAX_MANIFEST_BYTES).decode("utf-8")
            manifest = _strict_manifest(body)
            if _RESERVED.match(manifest.id) or manifest.id.endswith("."):
                raise PackageError("invalid plugin id")
            if manifest.runtime != "javascript" or manifest.isolation != "sandbox":
                raise PackageError("not a portable JavaScript package")
            error = manifest.compatibility_error(
                platform=platform, api_version=api_version, keytune_version=keytune_version,
                runtimes=frozenset({"javascript"}),
            )
            if error:
                raise PackageError(error)
            if catalog_entry is not None:
                catalog_entry.validate_manifest(manifest)
            source = _bounded_read(archive, files.get(manifest.entrypoint), MAX_SCRIPT_BYTES)
            script = source.decode("utf-8", errors="strict")
            if not script.strip() or b"\x00" in source:
                raise PackageError("invalid script bytes")
            if archive.testzip() is not None:
                raise PackageError("package contents did not pass archive checks")
    except PackageError:
        raise
    except (zipfile.BadZipFile, RuntimeError, ValueError, OSError, EOFError,
            RecursionError, NotImplementedError, zlib.error) as exc:
        raise PackageError("invalid portable archive") from exc
    return InactivePackage(manifest, digest), source


def supports_portable_view(manifest: PluginManifest) -> bool:
    return (
        manifest.runtime == "javascript" and manifest.isolation == "sandbox"
        and manifest.api_version == "3.0" and not manifest.network_origins
        and manifest.permissions in (
            frozenset({PluginPermission.UI_VIEW}),
            frozenset({PluginPermission.UI_VIEW, PluginPermission.PLAYBACK_READ}),
        )
    )


def source_for_view(store: Path, plugin_id: str, approved_sha256: str, keytune_version: str):
    """Read the exact reviewed archive without extracting anything to disk."""
    if not PLUGIN_ID_RE.fullmatch(plugin_id) or _RESERVED.match(plugin_id) or plugin_id.endswith("."):
        raise PackageError("invalid plugin id")
    if not re.fullmatch(r"[a-f0-9]{64}", approved_sha256):
        raise PackageError("invalid approval checksum")
    with _STORE_LOCK:
        if not _is_real(store.lstat(), stat.S_ISDIR):
            raise PackageError("invalid plugin storage")
        target = store / (plugin_id + ".ktplugin")
        info = target.lstat()
        if not _is_real(info, stat.S_ISREG) or not 0 < info.st_size <= MAX_ARCHIVE_BYTES:
            raise PackageError("invalid entry in plugin storage")
        with target.open("rb") as handle:
            payload = handle.read(MAX_ARCHIVE_BYTES + 1)
        if len(payload) != info.st_size or hashlib.sha256(payload).hexdigest() != approved_sha256:
            raise PackageError("installed plugin changed after review")
        package, source = _inspect_package(payload, keytune_version=keytune_version)
        if package.manifest.id != plugin_id or not supports_portable_view(package.manifest):
            raise PackageError("plugin cannot run as a portable view")
        return package.manifest, source


def _is_real(info, file_type):
    # On Windows a junction is also a reparse point even if it appears to be a directory.
    return file_type(info.st_mode) and not getattr(info, "st_file_attributes", 0) & 0x400


def _current_digest(target):
    try:
        info = target.lstat()
    except FileNotFoundError:
        return None
    if not _is_real(info, stat.S_ISREG) or info.st_size > MAX_ARCHIVE_BYTES:
        raise PackageError("invalid entry in plugin storage")
    with target.open("rb") as handle:
        payload = handle.read(MAX_ARCHIVE_BYTES + 1)
    if len(payload) != info.st_size:
        raise PackageError("installed plugin changed during review")
    return hashlib.sha256(payload).hexdigest()


def store_inactive(payload: bytes, store: Path, *, approved_sha256: str, keytune_version: str,
                   catalog_entry: MarketplaceEntry | None = None,
                   replace_sha256: str | None = None) -> InactivePackage:
    """Publish the approved ZIP to an app-owned store outside the live plugin registry."""
    inspected = inspect_package(payload, keytune_version=keytune_version, catalog_entry=catalog_entry)
    if inspected.sha256 != approved_sha256:
        raise PackageError("archive changed after approval")
    target = store / (inspected.manifest.id + ".ktplugin")
    with _STORE_LOCK:
        store.mkdir(parents=True, exist_ok=True)
        if not _is_real(store.lstat(), stat.S_ISDIR):
            raise PackageError("invalid plugin storage")
        previous = _current_digest(target)
        if previous != replace_sha256:
            raise PackageError("installed plugin changed or replacement was not approved")
        if previous is None and sum(p.name.endswith(".ktplugin") for p in store.iterdir()) >= MAX_INSTALLED:
            raise PackageError("too many installed plugins")
        temporary = None
        try:
            with tempfile.NamedTemporaryFile(prefix=".portable-", dir=store, delete=False) as output:
                temporary = Path(output.name)
                output.write(payload)
                output.flush()
                os.fsync(output.fileno())
            os.replace(temporary, target)
        finally:
            if temporary is not None:
                temporary.unlink(missing_ok=True)
    return inspected


def remove_inactive(store: Path, plugin_id: str, *, approved_sha256: str) -> bool:
    if not PLUGIN_ID_RE.fullmatch(plugin_id) or _RESERVED.match(plugin_id) or plugin_id.endswith("."):
        raise PackageError("invalid plugin id")
    with _STORE_LOCK:
        try:
            info = store.lstat()
        except FileNotFoundError:
            return False
        if not _is_real(info, stat.S_ISDIR):
            raise PackageError("invalid plugin storage")
        target = store / (plugin_id + ".ktplugin")
        current = _current_digest(target)
        if current is None:
            return False
        if current != approved_sha256:
            raise PackageError("installed plugin changed after approval")
        target.unlink()
        return True


def list_inactive(store: Path, *, keytune_version: str) -> list[InactivePackage]:
    """Discover portable archives without adding them to the Python plugin registry."""
    with _STORE_LOCK:
        try:
            info = store.lstat()
        except FileNotFoundError:
            return []
        if not _is_real(info, stat.S_ISDIR):
            raise PackageError("invalid plugin storage")
        packages = []
        for target in sorted(store.glob("*.ktplugin"))[:MAX_INSTALLED]:
            try:
                expected = _current_digest(target)
                with target.open("rb") as handle:
                    payload = handle.read(MAX_ARCHIVE_BYTES + 1)
                package = inspect_package(payload, keytune_version=keytune_version)
                if package.sha256 == expected and target.name == package.manifest.id + ".ktplugin":
                    packages.append(package)
            except (OSError, ValueError):
                continue
        return packages
