"""Host bridge to the bundled Windows AppContainer view-only renderer."""

from __future__ import annotations

import hashlib
import hmac
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import threading
import unicodedata

from .portable_archive import MAX_SCRIPT_BYTES
from .portable_views import parse_view

_LAUNCHER = "keytune-portable-view-launcher.exe"
_WORKER = "keytune-portable-view-worker.exe"
_MANIFEST = "runtime-sha256.json"
_DEV_BUILD = Path("build", "portable-plugin-dev")
_HASH = re.compile(r"[0-9a-f]{64}")
_IDENTIFIER = re.compile(r"[A-Za-z][A-Za-z0-9_-]{0,47}")
_PRIVATE_ADDRESS = re.compile(r"[a-z][a-z0-9+.-]*://|(?:^|\s)[a-z]:[\\/]|(?:^|\s)\\\\|^(?:/|content:|file:)", re.I)
_MAX_INPUT = 32 * 1024
_MAX_OUTPUT = 32 * 1024 + 128
_MAX_EXECUTABLE = 32 * 1024 * 1024
_TIMEOUT = 7.0


class PortableRuntimeError(RuntimeError):
    pass


def _keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate runtime key")
        result[key] = value
    return result


def _invalid_constant(_):
    raise ValueError("non-finite runtime value")


def _json(payload):
    return json.loads(payload.decode("utf-8", errors="strict"),
                      object_pairs_hook=_keys, parse_constant=_invalid_constant)


def _check_path(path, type_check):
    before = path.lstat()
    if not type_check(before.st_mode) or getattr(before, "st_file_attributes", 0) & 0x400:
        raise PortableRuntimeError("Invalid portable runtime directory or file.")
    return before


def _read_checked(path, limit):
    info = _check_path(path, stat.S_ISREG)
    if not 0 < info.st_size <= limit:
        raise PortableRuntimeError("Invalid portable runtime file size.")
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) != info.st_size:
        raise PortableRuntimeError("Portable runtime file changed.")
    return data


def _integrity(path):
    value = _json(_read_checked(path, 2048))
    if (type(value) is not dict or set(value) != {"schema_version", "files"}
        or type(value["schema_version"]) is not int or value["schema_version"] != 1
        or type(value["files"]) is not dict or set(value["files"]) != {_LAUNCHER, _WORKER}
        or any(type(digest) is not str or not _HASH.fullmatch(digest) for digest in value["files"].values())):
        raise PortableRuntimeError("Invalid portable runtime integrity metadata.")
    return value["files"]


def _safe_playback_label(value):
    if type(value) is not str:
        return ""
    value = value.strip()
    if _PRIVATE_ADDRESS.search(value):
        return ""
    result = []
    utf16_units = 0
    for char in value:
        width = 2 if ord(char) > 0xFFFF else 1
        if utf16_units + width > 112:
            break
        result.append(" " if unicodedata.category(char) in {"Cc", "Cf", "Cs", "Zl", "Zp"} else char)
        utf16_units += width
    return "".join(result).strip()


def _encode_input(data):
    if type(data) is not dict or not set(data) <= {"event", "values", "playback"}:
        raise PortableRuntimeError("Invalid portable view input.")
    event = data.get("event")
    if event is not None and (
        type(event) is not dict or set(event) != {"viewId", "controlId", "type"} or event["type"] != "activate"
        or not all(type(event[key]) is str and _IDENTIFIER.fullmatch(event[key]) for key in ("viewId", "controlId"))
    ):
        raise PortableRuntimeError("Invalid portable view activation.")
    values = data.get("values", {})
    if (type(values) is not dict or len(values) > 32
        or any(type(key) is not str or not _IDENTIFIER.fullmatch(key)
               or not (type(value) is bool or type(value) is str and len(value) <= 512)
               for key, value in values.items())):
        raise PortableRuntimeError("Invalid portable view state.")
    playback = data.get("playback")
    if type(playback) is dict:
        playback = {
            "title": _safe_playback_label(playback.get("title")),
            "artist": _safe_playback_label(playback.get("artist")),
            "playing": playback.get("playing") is True,
        }
    else:
        playback = None
    body = json.dumps({"mode": "view", "input": {"event": event, "values": values, "playback": playback}},
                      ensure_ascii=False, separators=(",", ":"), allow_nan=False).encode("utf-8", errors="strict")
    if not 0 < len(body) <= _MAX_INPUT:
        raise PortableRuntimeError("Portable view request is too large.")
    return body + b"\n"


class PortableWindowsViewRuntime:
    def __init__(self, *, package_dir: Path | None = None, embedded_manifest: Path | None = None):
        # Explicit paths are only used by packaging verification, never app data or plugin input.
        self._directory = package_dir
        self._anchor = embedded_manifest
        self._checkout_output = None
        if package_dir is None:
            if getattr(sys, "frozen", False):
                self._directory = Path(sys.executable).resolve().parent / "portable_plugins"
                self._anchor = Path(__file__).with_name(_MANIFEST)
            else:
                checkout = Path(__file__).resolve().parents[3]
                self._checkout_output = checkout / _DEV_BUILD
                self._directory = self._checkout_output / "portable_plugins"
                self._anchor = self._checkout_output / _MANIFEST

    def _paths(self, *, verify_bytes):
        directory, anchor = self._directory, self._anchor
        if os.name != "nt" or directory is None or anchor is None:
            raise PortableRuntimeError("Windows plugin runtime is unavailable.")
        if self._checkout_output is not None:
            _check_path(self._checkout_output.parent, stat.S_ISDIR)
            _check_path(self._checkout_output, stat.S_ISDIR)
        _check_path(directory, stat.S_ISDIR)
        trusted = _integrity(anchor)
        if trusted != _integrity(directory / _MANIFEST):
            raise PortableRuntimeError("Portable runtime integrity manifests differ.")
        for name, digest in trusted.items():
            path = directory / name
            if verify_bytes:
                observed = hashlib.sha256(_read_checked(path, _MAX_EXECUTABLE)).hexdigest()
                if not hmac.compare_digest(observed, digest):
                    raise PortableRuntimeError("Portable runtime executable integrity check failed.")
            else:
                _check_path(path, stat.S_ISREG)
        return directory / _LAUNCHER

    def available(self):
        try:
            self._paths(verify_bytes=False)
            return True
        except (OSError, UnicodeError, ValueError, RecursionError, PortableRuntimeError):
            return False

    def render(self, source: bytes, input_data: dict) -> dict:
        if type(source) is not bytes or not 0 < len(source) <= MAX_SCRIPT_BYTES or b"\x00" in source:
            raise PortableRuntimeError("Invalid portable plugin entrypoint.")
        try:
            source.decode("utf-8", errors="strict")
            frame = str(len(source)).encode("ascii") + b"\n" + source + b"\n" + _encode_input(input_data)
            launcher = self._paths(verify_bytes=True)
            system_root = os.environ["SystemRoot"]
            local_appdata = os.environ["LOCALAPPDATA"]
            if not Path(system_root).is_absolute() or not Path(local_appdata).is_absolute():
                raise PortableRuntimeError("Windows profile unavailable.")
            with subprocess.Popen(
                [str(launcher)], executable=str(launcher), shell=False, close_fds=True,
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                env={"SystemRoot": system_root, "LOCALAPPDATA": local_appdata},
                cwd=Path(system_root) / "System32", creationflags=subprocess.CREATE_NO_WINDOW,
            ) as proc:
                expired = threading.Event()

                def stop():
                    expired.set()
                    try:
                        proc.kill()
                    except OSError:
                        pass

                deadline = threading.Timer(_TIMEOUT, stop)
                deadline.start()
                try:
                    proc.stdin.write(frame)
                    proc.stdin.close()
                    output = proc.stdout.read(_MAX_OUTPUT + 1)
                    if len(output) > _MAX_OUTPUT:
                        stop()
                        raise PortableRuntimeError("Invalid portable plugin response size.")
                    status = proc.wait(timeout=1.0)
                    if expired.is_set() or status or not output.endswith(b"\n") or b"\n" in output[:-1]:
                        raise PortableRuntimeError("The isolated plugin could not render a view.")
                finally:
                    deadline.cancel()
                    if proc.poll() is None:
                        proc.kill()
            response = _json(output[:-1])
            if (type(response) is not dict or set(response) != {"type", "value"}
                or response["type"] != "result" or type(response["value"]) is not dict):
                raise PortableRuntimeError("The isolated plugin returned an invalid view.")
            parse_view(response["value"])
            return response["value"]
        except (OSError, KeyError, ValueError, RecursionError, subprocess.SubprocessError) as exc:
            raise PortableRuntimeError("The isolated plugin could not render a view.") from exc
