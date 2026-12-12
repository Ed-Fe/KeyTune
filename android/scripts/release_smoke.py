#!/usr/bin/env python3
"""Abre o APK de release (o que passou pelo R8) num emulador e troca de tela.

O teste das abas (TabsSmokeTest) roda no APK de testes, que não passa pelo R8. Este script
pega o que só o R8 quebra: uma classe removida ou renomeada que o app procura ao abrir uma
tela. Ele instala o APK, abre o app, toca em cada aba e nos botões do alto pelo id e confere
que o app continua aberto e que nada caiu no registro de erros.

Uso: python3 scripts/release_smoke.py caminho/do/app-release.apk
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

PACKAGE = "io.github.edfe.keytune"
# "back" é o Voltar do aparelho: o KeyTube e as Preferências só ficam na barra das abas.
SCREENS = ["tab_library", "tab_playlists", "tab_radios", "tab_podcasts", "tab_plugins", "action_keytube", "back", "action_settings"]
ADB = os.path.join(os.environ.get("ANDROID_HOME", ""), "platform-tools", "adb")


def adb(*args: str, check: bool = True, timeout: int = 60) -> str:
    result = subprocess.run([ADB, *args], capture_output=True, text=True, timeout=timeout)
    if check and result.returncode != 0:
        raise SystemExit(f"adb {' '.join(args)} falhou: {result.stdout}{result.stderr}")
    return result.stdout


def alive() -> bool:
    return adb("shell", "pidof", PACKAGE, check=False).strip() != ""


def crashes() -> str:
    return adb("logcat", "-d", "-b", "crash", check=False).strip()


def ensure_running(step: str) -> None:
    log = crashes()
    if log or not alive():
        print(log or "(o registro de erros está vazio)")
        raise SystemExit(f"O APK de release fechou em: {step}")


def dump() -> ET.Element:
    for _ in range(5):
        adb("shell", "uiautomator", "dump", "/sdcard/keytune-ui.xml", check=False)
        text = adb("exec-out", "cat", "/sdcard/keytune-ui.xml", check=False)
        if text.lstrip().startswith("<?xml"):
            return ET.fromstring(text)
        time.sleep(2)
    raise SystemExit("Não deu para ler a tela pelo uiautomator.")


def tap(resource: str) -> None:
    full = f"{PACKAGE}:id/{resource}"
    root = dump()
    for node in root.iter("node"):
        if node.get("resource-id") == full:
            left, top, right, bottom = map(int, re.findall(r"\d+", node.get("bounds", "")))
            adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))
            return
    print(ET.tostring(root, encoding="unicode")[:6000])
    raise SystemExit(f"Não achei {full} na tela.")


def main() -> int:
    apk = sys.argv[1]
    adb("uninstall", PACKAGE, check=False)
    adb("install", apk, timeout=180)
    adb("logcat", "-c", check=False)
    adb("logcat", "-b", "crash", "-c", check=False)
    adb("shell", "monkey", "-p", PACKAGE, "-c", "android.intent.category.LAUNCHER", "1")
    time.sleep(8)
    ensure_running("abrir o app")
    for resource in SCREENS:
        if resource == "back":
            adb("shell", "input", "keyevent", "KEYCODE_BACK")
        else:
            tap(resource)
        time.sleep(4)
        ensure_running(resource)
        print(f"ok: {resource}")
    print("O APK de release abriu todas as telas sem fechar.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
