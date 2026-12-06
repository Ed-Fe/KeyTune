"""Bounded Windows AppContainer smoke harness, not a public plugin entry point.

Only the checked-in synthetic module is submitted. The launcher is a native,
trusted build artifact supplied by a developer/CI (never by plugin metadata).
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import threading

_MAX_FRAME = 512 * 1024
_CALL = {"type": "call", "id": 1, "method": "http.request",
         "args": {"method": "GET", "url": "https://archive.example/smoke"}}
_BODY = "fixture: no network"
_RESULT = {"type": "result", "value": {"body": _BODY}}
_INVOCATION = {"source": "archive", "operation": "search", "args": {}}
_SOURCE = b"""export const createPlugin = api => ({sources: {archive: {
    async search() {
        const fixture = await api.http.request({method: "GET", url: "https://archive.example/smoke"});
        return {body: fixture.body};
    }
}}});"""


class FixtureFailed(RuntimeError):
    """The launch or isolated worker protocol failed."""


def _encode_frame(value):
    encoded = json.dumps(value, allow_nan=False, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    if len(encoded) > _MAX_FRAME:
        raise FixtureFailed("Oversized fixture message.")
    return encoded + b"\n"


def _no_duplicates(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate object key")
        result[key] = value
    return result


def _invalid_constant(_value):
    raise ValueError("Invalid JSON constant")


def _read_frame(pipe):
    line = pipe.readline(_MAX_FRAME + 1)
    if not line or len(line) > _MAX_FRAME + 1 or not line.endswith(b"\n"):
        raise FixtureFailed("Missing, truncated, or oversized fixture response.")
    try:
        return json.loads(line[:-1].decode("utf-8"), object_pairs_hook=_no_duplicates,
                          parse_constant=_invalid_constant)
    except (ValueError, RecursionError):
        raise FixtureFailed("Invalid fixture response.") from None


def _fixture_exchange(stdin, stdout):
    stdin.write(str(len(_SOURCE)).encode("ascii") + b"\n" + _SOURCE + b"\n")
    stdin.write(_encode_frame(_INVOCATION))
    stdin.flush()
    request = _read_frame(stdout)
    if (type(request) is not dict or type(request.get("id")) is not int or
            request != _CALL):
        raise FixtureFailed("Unexpected fixture capability request.")
    stdin.write(_encode_frame({"id": 1, "ok": True, "value": {"status": 200, "body": _BODY}}))
    stdin.flush()
    if _read_frame(stdout) != _RESULT:
        raise FixtureFailed("Unexpected fixture result.")
    if stdout.read(1):
        raise FixtureFailed("Extra data after fixture result.")
    return dict(_RESULT["value"])


def run_windows_fixture(launcher: Path) -> dict:
    """Run the built-in synthetic operation, only through the native launcher."""
    if os.name != "nt":
        raise FixtureFailed("Windows fixture launcher requires Windows.")
    try:
        launcher = Path(launcher).resolve(strict=True)
        system_root = os.environ["SystemRoot"]
        if launcher.name != "keytune-portable-fixture-launcher.exe" or not launcher.is_file():
            raise FixtureFailed("Trusted fixture launcher is unavailable.")
        with subprocess.Popen(
            [str(launcher)], executable=str(launcher), close_fds=True, shell=False,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            env={"SystemRoot": system_root}, cwd=str(Path(system_root) / "System32"),
            creationflags=subprocess.CREATE_NO_WINDOW,
        ) as proc:
            expired = threading.Event()

            def kill_at_deadline():
                expired.set()
                try:
                    proc.kill()
                except OSError:
                    pass

            timer = threading.Timer(6.0, kill_at_deadline)
            timer.start()
            try:
                result = _fixture_exchange(proc.stdin, proc.stdout)
                if proc.wait(timeout=1.0) != 0 or expired.is_set():
                    raise FixtureFailed("The isolated fixture worker did not exit cleanly.")
                return result
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
    except (OSError, KeyError, subprocess.SubprocessError):
        raise FixtureFailed("The isolated fixture launcher did not complete.") from None
