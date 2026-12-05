"""Minimal isolated-process lifecycle runner.

The process boundary prevents a crash from taking down the player. It is not an
OS sandbox: host permissions do not restrict ordinary Python or operating-system access.
"""

from __future__ import annotations

from collections import deque
import importlib
import json
import os
from pathlib import Path
import sys
import uuid


# Development starts this file with -I; load the trusted SDK before adding the plugin path.
if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from player.plugins.api import PermissionDeniedError, PluginAPI, PluginContext
    from player.plugins.manifest import PluginPermission
else:
    from .api import PermissionDeniedError, PluginAPI, PluginContext
    from .manifest import PluginPermission


MAX_RPC_LINE_CHARS = 4 * 1024 * 1024


def read_protocol_message(stream):
    line = stream.readline(MAX_RPC_LINE_CHARS + 1)
    if not line:
        raise EOFError("O canal do host foi encerrado.")
    if len(line.rstrip("\r\n")) > MAX_RPC_LINE_CHARS or (len(line) > MAX_RPC_LINE_CHARS and not line.endswith("\n")):
        raise ValueError("A mensagem do host excede o limite de 4 MB.")
    return json.loads(line)


class WorkerBridge:
    """Transport for the same SDK used by the in-process host."""

    _ERROR_TYPES = {
        "PermissionError": PermissionError,
        "PermissionDeniedError": PermissionDeniedError,
        "FileNotFoundError": FileNotFoundError,
        "TimeoutError": TimeoutError,
        "ValueError": ValueError,
        "NotImplementedError": NotImplementedError,
    }

    def __init__(self, protocol_output):
        self._menu_callbacks = {}
        self._pending_events = deque()
        self._protocol_output = protocol_output

    def invoke(self, method, arguments):
        request_id = uuid.uuid4().hex
        encoded = json.dumps({"type": "request", "id": request_id, "method": method, "arguments": arguments})
        if len(encoded) > MAX_RPC_LINE_CHARS:
            raise ValueError("A chamada excede o limite de 4 MB.")
        self._protocol_output.write(encoded + "\n")
        self._protocol_output.flush()
        while True:
            response = read_protocol_message(sys.stdin)
            if response.get("type") == "response" and response.get("id") == request_id:
                if response.get("error"):
                    error_type = self._ERROR_TYPES.get(response.get("error_type"), RuntimeError)
                    raise error_type(response["error"])
                return response.get("result")
            if response.get("type") == "event":
                if len(self._pending_events) >= 32:
                    raise RuntimeError("Eventos demais aguardando resposta do host.")
                self._pending_events.append(response)

    def next_message(self):
        return self._pending_events.popleft() if self._pending_events else read_protocol_message(sys.stdin)

    def register_contribution(self, kind, contribution):
        if kind != "menu":
            raise NotImplementedError("Abas e telas wxPython exigem o host Windows em processo.")
        payload = dict(contribution)
        callback = payload.pop("callback", None)
        if callback is not None and not callable(callback):
            raise ValueError("Callback de menu inválido.")
        self.invoke("ui.register_menu", payload)
        if callback is not None:
            self._menu_callbacks[str(payload["id"])] = callback


def main():
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure:
            reconfigure(encoding="utf-8", errors="replace")
    protocol_output = sys.stdout
    sys.stdout = sys.stderr
    first = read_protocol_message(sys.stdin)
    context = first["context"]
    sys.path.insert(0, context["plugin_path"])
    data_directory = Path(context["data_directory"])
    data_directory.mkdir(parents=True, exist_ok=True)
    os.chdir(data_directory)
    sys.dont_write_bytecode = True
    module_name, object_name = context["entrypoint"].split(":", 1)
    bridge = WorkerBridge(protocol_output)
    api = PluginAPI(PluginContext(
        context["plugin_id"], data_directory, frozenset(PluginPermission(p) for p in context["permissions"]),
    ), bridge)
    instance = getattr(importlib.import_module(module_name), object_name)(api)
    if hasattr(instance, "on_start"):
        instance.on_start()
    protocol_output.write(json.dumps({"type": "ready"}) + "\n")
    protocol_output.flush()
    while True:
        try:
            message = bridge.next_message()
        except EOFError:
            break
        if message.get("type") == "event":
            event = message["event"]
            payload = message.get("payload", {})
            callback = bridge._menu_callbacks.get(str(payload.get("id", ""))) if event == "ui.action" else None
            if callback:
                callback()
            elif hasattr(instance, "on_event"):
                instance.on_event(event, payload)
    if hasattr(instance, "on_stop"):
        instance.on_stop()


if __name__ == "__main__":
    main()
