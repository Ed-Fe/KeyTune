"""Exercise the installed native pair with only self-contained source and no fixture ACLs."""
import json
from pathlib import Path
import os
import subprocess
import sys

launcher = Path(sys.argv[1]).resolve(strict=True)
if launcher.name.casefold() != "keytune-portable-view-launcher.exe":
    raise ValueError("Not the production portable view launcher")

source = b"""
export function render({event,values,playback}) {
    const updated = event?.controlId === 'refresh' ? values.text : playback.title;
    return {version:1,id:'test',title:updated,
      controls:[{id:'fetch',kind:'label',label:typeof fetch + '/' + typeof require}]};
}
"""
source_request = {
    "type": "result",
    "value": {"version": 1, "id": "test", "title": "Canção", "controls": [
        {"id": "fetch", "kind": "label", "label": "undefined/undefined"},
    ]},
}


def execute(mode, state=None, args=()):
    frame = json.dumps({"mode": mode, "input": state or {}}, ensure_ascii=False).encode("utf-8")
    payload = str(len(source)).encode("ascii") + b"\n" + source + b"\n" + frame + b"\n"
    environment = {key: os.environ[key] for key in ("SystemRoot", "LOCALAPPDATA")}
    return subprocess.run(
        [str(launcher), *args], executable=str(launcher), input=payload, capture_output=True,
        timeout=7, check=False, env=environment, shell=False,
        cwd=Path(environment["SystemRoot"]) / "System32",
        creationflags=subprocess.CREATE_NO_WINDOW,
    )


first = execute("view", {"event": None, "values": {}, "playback": {"title": "Canção"}})
assert first.returncode == 0, (first.returncode, first.stderr)
assert json.loads(first.stdout) == source_request

second = execute("view", {
    "event": {"viewId": "test", "controlId": "refresh", "type": "activate"},
    "values": {"text": "Outro título"}, "playback": {},
})
assert second.returncode == 0, (second.returncode, second.stderr)
assert json.loads(second.stdout)["value"]["title"] == "Outro título"

invalid = execute("source")
assert invalid.returncode != 0
assert json.loads(invalid.stdout) == {"type": "error", "code": "plugin_failed"}
assert execute("view", args=("invalid-argument",)).returncode != 0
print("Production Windows portable view worker passed.")
