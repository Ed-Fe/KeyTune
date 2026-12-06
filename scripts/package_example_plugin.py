"""Gera o pacote instalável do plugin de exemplo do KeyTune."""

from __future__ import annotations

import json
from pathlib import Path
import zipfile


ROOT = Path(__file__).resolve().parents[1]
PLUGIN_DIR = ROOT / "examples" / "plugins" / "now-playing"
FILES = ("keytune-plugin.json", "plugin.py")


def main() -> None:
    version = json.loads((PLUGIN_DIR / "keytune-plugin.json").read_text(encoding="utf-8"))["version"]
    output = PLUGIN_DIR / f"now-playing-example-{version}.ktplugin"
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name in FILES:
            archive.write(PLUGIN_DIR / name, name)
    print(output)


if __name__ == "__main__":
    main()
