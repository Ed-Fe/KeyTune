"""Bounded Windows AppContainer smoke harness, not a public plugin entry point.

Only the checked-in synthetic module is submitted. The launcher is a native,
trusted build artifact supplied by a developer/CI (never by plugin metadata).
"""
from __future__ import annotations

import json
import os
import re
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


_VIEW_SOURCE = b"""export function render({values}) {
    return {version: 1, id: "fixture", title: values.title,
            controls: [{id: "available", kind: "label", label: typeof fetch}]};
}"""
_VIEW_INPUT = {"mode": "view", "input": {"event": None, "values": {"title": "Canção"}}}
_VIEW_RESULT = {"type": "result", "value": {"version": 1, "id": "fixture", "title": "Canção",
                "controls": [{"id": "available", "kind": "label", "label": "undefined"}]}}


def _view_fixture_exchange(stdin, stdout):
    stdin.write(str(len(_VIEW_SOURCE)).encode("ascii") + b"\n" + _VIEW_SOURCE + b"\n")
    stdin.write(_encode_frame(_VIEW_INPUT))
    stdin.flush()
    if _read_frame(stdout) != _VIEW_RESULT or stdout.read(1):
        raise FixtureFailed("Unexpected isolated view result.")
    return dict(_VIEW_RESULT["value"])



_STAGE = {
    1: "worker path", 2: "AppContainer profile", 3: "worker input pipe",
    4: "worker output pipe", 5: "worker log sink", 6: "job creation",
    7: "job limits", 8: "process attributes", 9: "AppContainer attributes",
    10: "child-process policy", 11: "handle allow-list", 12: "job assignment",
    13: "system environment", 14: "isolated process creation",
    15: "AppContainer token validation", 16: "worker resume",
    17: "worker wait", 18: "worker exit",
}


def _launcher_diagnostic(stderr, exit_code):
    # The worker's stderr is redirected to NUL. Accept only a fixed numeric
    # record from the trusted launcher; never include raw stderr in an error.
    line = stderr.read(64)
    record = re.fullmatch(rb"KTFS ([0-9]{1,2}) ([0-9]{1,10})\r?\n", line)
    if record:
        stage = _STAGE.get(int(record[1]))
        code = int(record[2])
        if stage and code <= 0xFFFFFFFF:
            return f"Isolated fixture failed at {stage} (code {code:#010x})."
    return f"Isolated fixture launcher exited with status {exit_code:#010x}."


def _launcher_environment(environment):
    # CreateProcessW resolves the newly created AppContainer profile under the
    # calling launcher's LOCALAPPDATA. This is only for the trusted launcher;
    # the isolated worker still gets the native launcher's explicit block.
    try:
        system_root = environment["SystemRoot"]
        local_app_data = environment["LOCALAPPDATA"]
    except KeyError:
        raise FixtureFailed("Windows fixture requires SystemRoot and LOCALAPPDATA.") from None
    if not system_root or not local_app_data:
        raise FixtureFailed("Windows fixture requires SystemRoot and LOCALAPPDATA.")
    return {"SystemRoot": system_root, "LOCALAPPDATA": local_app_data}


def run_windows_fixture(launcher: Path) -> dict:
    """Run the built-in synthetic operation, only through the native launcher."""
    return _run_windows_fixture(launcher, _fixture_exchange)


def run_windows_view_fixture(launcher: Path) -> dict:
    """Run the built-in portable view contract through the native launcher."""
    return _run_windows_fixture(launcher, _view_fixture_exchange)


def _run_windows_fixture(launcher, exchange):
    if os.name != "nt":
        raise FixtureFailed("Windows fixture launcher requires Windows.")
    try:
        launcher = Path(launcher).resolve(strict=True)
        environment = _launcher_environment(os.environ)
        if launcher.name != "keytune-portable-fixture-launcher.exe" or not launcher.is_file():
            raise FixtureFailed("Trusted fixture launcher is unavailable.")
        with subprocess.Popen(
            [str(launcher)], executable=str(launcher), close_fds=True, shell=False,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            env=environment, cwd=str(Path(environment["SystemRoot"]) / "System32"),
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
                try:
                    result = exchange(proc.stdin, proc.stdout)
                except (OSError, FixtureFailed):
                    try:
                        status = proc.wait(timeout=0.75)
                    except subprocess.TimeoutExpired:
                        # Malformed protocol may leave the worker waiting on
                        # the broker; don't wait indefinitely for diagnostics.
                        raise FixtureFailed("The isolated fixture exchange did not complete.") from None
                    if expired.is_set():
                        raise FixtureFailed("The isolated fixture worker timed out.") from None
                    if status != 0:
                        raise FixtureFailed(_launcher_diagnostic(proc.stderr, status)) from None
                    raise
                status = proc.wait(timeout=1.0)
                if expired.is_set():
                    raise FixtureFailed("The isolated fixture worker timed out.")
                if status != 0:
                    raise FixtureFailed(_launcher_diagnostic(proc.stderr, status))
                return result
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
    except (OSError, KeyError, subprocess.SubprocessError):
        raise FixtureFailed("The isolated fixture launcher did not complete.") from None
