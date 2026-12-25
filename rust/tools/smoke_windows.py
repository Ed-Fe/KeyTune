#!/usr/bin/env python3
"""Abre o KeyTune em Rust no Windows, usa o teclado e confere o que um leitor de tela veria.

Lê a árvore de acessibilidade (UI Automation) e a fala que o programa pediria ao
leitor de tela. Não substitui o teste de uma pessoa com o NVDA.
"""

import math
import os
import struct
import subprocess
import sys
import tempfile
import time
import wave
from pathlib import Path

import uiautomation as auto

FOCUSABLE = {
    "ButtonControl", "CheckBoxControl", "ComboBoxControl", "EditControl", "ListControl", "ListItemControl",
    "RadioButtonControl", "SliderControl", "SpinnerControl", "TabControl", "TabItemControl", "TreeControl",
    "TableControl", "DataGridControl", "DataItemControl", "ProgressBarControl",
}
problems = []


def make_tone(path, frequency, seconds=20):
    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(8000)
        samples = (int(8000 * math.sin(2 * math.pi * frequency * i / 8000)) for i in range(8000 * seconds))
        output.writeframes(b"".join(struct.pack("<h", sample) for sample in samples))


def check(condition, message):
    print(("ok: " if condition else "FALHOU: ") + message, flush=True)
    if not condition:
        problems.append(message)


def names(window, depth=8):
    """Tudo o que a janela mostra ao leitor de tela, e o que ficou sem nome."""
    found = []
    for control, level in auto.WalkControl(window, maxDepth=depth):
        kind, name = control.ControlTypeName, (control.Name or "").strip()
        found.append((kind, name))
        print("  " * level + f"{kind}: {name!r}", flush=True)
    # A barra de rolagem é do Windows; o leitor de tela não para nela.
    return found, [kind for kind, name in found if kind in FOCUSABLE and not name and kind != "TabControl"]


def main():
    executable = Path(sys.argv[1]).resolve()
    folder = Path(tempfile.mkdtemp())
    data, music = folder / "programa", folder / "Músicas"
    data.mkdir()
    music.mkdir()
    for number in (1, 2, 3):
        make_tone(music / f"Faixa {number}.wav", 220 * number)
    # A tela de boas-vindas abre sozinha na primeira vez e tira o foco do player;
    # este teste quer o programa já "conhecido".
    (data / "data").mkdir()
    # A central do KeyTube só abre com a integração do YouTube Music ligada (padrão do Python: desligada),
    # e sem a atualização automática, para o teste não baixar nada.
    (data / "data" / "settings.json").write_text(
        '{"welcome_screen_completed": true, "youtube_music_manage_dependencies": true, '
        '"youtube_music_auto_update_dependencies": false}',
        encoding="utf-8",
    )
    environment = dict(
        os.environ, KEYTUNE_PORTABLE_DIR=str(data), KEYTUNE_PRINT_SPEECH="1", KEYTUNE_PRINT_KEYS="1", LANGUAGE="pt_BR", PYTHONUTF8="1"
    )
    log = open(folder / "saida.txt", "w+", encoding="utf-8", errors="replace")
    process = subprocess.Popen(
        [str(executable), "--startup-times", str(music)], env=environment, stdout=log, stderr=subprocess.STDOUT
    )

    def said():
        return Path(log.name).read_text(encoding="utf-8", errors="replace")

    def press(keys, expected=None, wait=6.0):
        before = len(said())
        # Teclas de verdade; sem isto as letras chegam como texto, sem código.
        auto.SendKeys(keys, waitTime=0.2, charMode=False)
        if expected is None:
            time.sleep(0.4)
            return
        deadline = time.time() + wait
        while time.time() < deadline and expected not in said()[before:]:
            time.sleep(0.1)
        check(expected in said()[before:], f"{keys} deveria falar {expected!r}; falou {said()[before:]!r}")

    window = auto.WindowControl(searchDepth=1, RegexName="^KeyTune")
    if not window.Exists(30, 0.5):
        shown = [(item.ControlTypeName, item.ClassName, item.Name) for item in auto.GetRootControl().GetChildren()]
        for item in auto.GetRootControl().GetChildren():
            if item.ClassName == "#32770":
                shown += [child.Name for child, _ in auto.WalkControl(item, maxDepth=3)]
        code = process.poll()
        process.kill()
        details = f"a janela não abriu; código {code}; janelas {shown}; saída {said()[-1500:]!r}"
        print("::error title=Teste da janela::" + details.replace("%", "%25").replace("\n", " "))
        return 1
    time.sleep(3)
    try:
        window.SetActive()
        window.SetFocus()
        _, unnamed = names(window)
        check(not unnamed, f"controles sem nome na janela principal: {unnamed}")
        check("Faixa 1.wav. Item 1 de 3." in said(), "a pasta abriu e tocou")
        focused = auto.GetFocusedControl()
        check(focused is not None and focused.Name == "Área do player", f"foco no player: {focused}")
        press("{Space}", "Pausado.")
        press("{Space}", "Reprodução retomada.")
        press("{Ctrl}{PageDown}", "Faixa 2.wav. Item 2 de 3.")
        press("{Right}")
        for code, words in ((auto.Keys.VK_V, "80%."), (auto.Keys.VK_T, " de 0:20."), (auto.Keys.VK_S, "Faixa 2.wav, tocando.")):
            before = len(said())
            auto.SendKey(code)
            time.sleep(1)
            check(words in said()[before:], f"a letra {chr(code)} deveria falar {words!r}; saída {said()[before:]!r}")
        press("{Tab}")
        focused = auto.GetFocusedControl()
        # A lista não segue a faixa: fica onde a pessoa a deixou.
        check("Faixa 1" in (focused.Name or ""), f"foco na lista: {focused}")
        press("{Down}")
        press("{Down}")
        focused = auto.GetFocusedControl()
        check("Faixa 3" in (focused.Name or ""), f"a seta andou na lista: {focused}")
        press("{Enter}", "Faixa 3.wav. Item 3 de 3.")
        press("{Tab}")
        for keys, title in EXTRA_WINDOWS:
            auto.SendKeys(keys, waitTime=1.2, charMode=False)
            dialog = auto.GetForegroundControl()
            check(title in (dialog.Name or ""), f"{keys} abriu {dialog.Name!r}, esperado {title!r}")
            _, unnamed = names(dialog, 6)
            check(not unnamed, f"controles sem nome em {title!r}: {unnamed}")
            auto.SendKeys("{Esc}", waitTime=0.5)
        for keys, words in (("{Ctrl}{Shift}n", "Rádios online"), ("{Ctrl}{Shift}p", "Podcasts")):
            press(keys, words)
            _, unnamed = names(window)
            check(not unnamed, f"controles sem nome em {words!r}: {unnamed}")
            press("{Ctrl}w", "Fechou")
        # O explorador, ao lado das abas: abrir, andar e fechar.
        press("{Ctrl}e")
        time.sleep(1)
        focused = auto.GetFocusedControl()
        check(focused.ControlTypeName == "ListItemControl", f"foco no explorador: {focused}")
        _, unnamed = names(window)
        check(not unnamed, f"controles sem nome com o explorador aberto: {unnamed}")
        press("{Ctrl}e", "Explorador de pastas fechado.")
        # A letra, com o foco no texto.
        press("{Ctrl}{Alt}l")
        time.sleep(2)
        focused = auto.GetFocusedControl()
        check((focused.Name or "").startswith("Letra da música"), f"foco na letra: {focused}")
        _, unnamed = names(window)
        check(not unnamed, f"controles sem nome com a letra aberta: {unnamed}")
        press("{Ctrl}{Alt}l")
        # O equalizador é uma aba: abre pelo atalho, tem tudo com nome e fecha com Ctrl+W.
        press("{Ctrl}{Shift}e", "Aba Equalizador.")
        _, unnamed = names(window)
        check(not unnamed, f"controles sem nome na aba do equalizador: {unnamed}")
        # Um preset novo do equalizador, criado e excluído.
        auto.SendKeys("{Alt}n", waitTime=1.2, charMode=False)
        dialog = auto.GetForegroundControl()
        _, unnamed = names(dialog, 8)
        check(dialog.Name == "Novo preset do equalizador", f"Novo abriu {dialog.Name!r}")
        check(not unnamed, f"controles sem nome no preset: {unnamed}")
        press("{Alt}s", "Preset criado e aplicado:")
        auto.SendKeys("{Alt}x", waitTime=1.2, charMode=False)
        press("{Enter}", "Preset excluído:")
        press("{Ctrl}w", "Fechou Equalizador.")
        # Converter: a escolha do tipo e as opções.
        auto.SendKeys("{Ctrl}{Shift}k", waitTime=1.2, charMode=False)
        dialog = auto.GetForegroundControl()
        found, unnamed = names(dialog, 6)
        check(dialog.Name == "Converter mídia" and not unnamed, f"{dialog.Name!r} sem nome: {unnamed}")
        auto.SendKeys("{Enter}", waitTime=1.2, charMode=False)
        found, unnamed = names(auto.GetForegroundControl(), 8)
        check(any(name.startswith("Formato de destino") for _, name in found), f"as opções da conversão: {found}")
        check(not unnamed, f"controles sem nome nas opções da conversão: {unnamed}")
        auto.SendKeys("{Esc}", waitTime=0.5)
        # Playlists inteligentes, pelo menu.
        # Biblioteca e Abas têm a mesma letra: Alt+B só marca o menu, e Enter o abre.
        auto.SendKeys("{Alt}b", waitTime=0.5, charMode=False)
        auto.SendKeys("{Enter}", waitTime=0.5, charMode=False)
        # "Playlists inteligentes" é um submenu (uma linha por regra); "Gerenciar..." abre a janela.
        auto.SendKeys("i", waitTime=0.8, charMode=False)
        auto.SendKeys("g", waitTime=1.2, charMode=False)
        dialog = auto.GetForegroundControl()
        check(dialog.Name == "Playlists inteligentes", f"o menu abriu {dialog.Name!r}")
        auto.SendKeys("{Alt}n", waitTime=1.2, charMode=False)
        dialog = auto.GetForegroundControl()
        _, unnamed = names(dialog, 8)
        check(dialog.Name == "Regra da playlist inteligente", f"Nova abriu {dialog.Name!r}")
        check(not unnamed, f"controles sem nome na regra: {unnamed}")
        auto.SendKeys("{Esc}", waitTime=0.5)
        auto.SendKeys("{Esc}", waitTime=0.5)
        # Gravar as tags do arquivo que está tocando.
        song = folder / "Teste de tags.mp3"
        song.write_bytes((b"\xff\xfb\x90\x00" + bytes(413)) * 800)
        subprocess.run([str(executable), str(song)], env=environment, timeout=20)
        time.sleep(2)
        window.SetActive()
        auto.SendKeys("{Ctrl}i", waitTime=1.5, charMode=False)
        dialog = auto.GetForegroundControl()
        _, unnamed = names(dialog, 8)
        check(dialog.Name == "Editar tags de Teste de tags.mp3", f"Ctrl+I abriu {dialog.Name!r}")
        check(not unnamed, f"controles sem nome no editor de tags: {unnamed}")
        auto.SendKeys("Titulo novo", waitTime=0.3)
        press("{Alt}s", "Tags salvas.")
        check("Titulo novo".encode("utf-16-le") in song.read_bytes(), "o título foi gravado no arquivo")
        time.sleep(1)
        check("Titulo novo" in window.Name, f"o nome novo aparece na janela: {window.Name!r}")
        press("{Ctrl}w")
        press("{Ctrl}{Shift}y", "Central do KeyTube")
        found, unnamed = names(window)
        check(not unnamed, f"controles sem nome no KeyTube: {unnamed}")
        # O foco começa na busca, e Tab passa por todos os controles.
        stops = []
        for _ in range(5):
            stops.append(auto.GetFocusedControl().ControlTypeName)
            press("{Tab}")
        expected = ["EditControl", "ComboBoxControl", "ComboBoxControl", "ListItemControl", "ButtonControl"]
        check(stops == expected, f"Tab no KeyTube passou por {stops}")
        # A busca escolhe onde procurar e, no YouTube Music, o tipo.
        for label, first in (("Onde buscar:", "YouTube Music"), ("Tipo:", "Músicas")):
            box = window.ComboBoxControl(Name=label)
            shown = box.GetValuePattern().Value if box.Exists(2, 0.3) else None
            check(shown == first, f"{label} começa em {shown!r}, esperado {first!r}")
        # A lista inicial é a do Python; sem conta, a conexão fica dentro da pasta do YouTube.
        for title in ("YouTube", "YouTube Music", "Em alta", "Moods e gêneros"):
            check(any(name.startswith(title) for _, name in found), f"a lista inicial do KeyTube tem {title!r}: {found}")
        group = window.ListItemControl(RegexName="^YouTube(?! Music)")
        if group.Exists(3, 0.5):
            group.SetFocus()
            press("{Enter}", "YouTube")
            time.sleep(1)
            found, _ = names(window)
            check(any("Conectar conta do YouTube" in name for _, name in found), f"o KeyTube oferece conectar a conta: {found}")
        # O teste só confere as janelas da conexão.
        connect = window.ListItemControl(RegexName="^Conectar conta do YouTube")
        if connect.Exists(3, 0.5):
            connect.SetFocus()
            auto.SendKeys("{Enter}", waitTime=1.2, charMode=False)
            dialog = auto.GetForegroundControl()
            check(dialog.Name == "Conectar ao YouTube", f"Enter abriu {dialog.Name!r}")
            found, unnamed = names(dialog, 6)
            check(not unnamed, f"controles sem nome ao conectar: {unnamed}")
            # É uma janela só, com os três modos numa caixa de opções; Esc desiste.
            check(any("Informar manualmente" in name for _, name in found), f"os modos da conexão: {found}")
            press("{Esc}", "Conexão com o YouTube Music cancelada.")
        press("{Ctrl}w", "Fechou")
        press("{Ctrl}t", "Nenhuma mídia tocando agora.")
        press("{Ctrl}w", "Fechou")
        auto.SendKeys("{Alt}{F4}")
        try:
            check(process.wait(timeout=15) == 0, f"fechou com o código {process.returncode}")
        except subprocess.TimeoutExpired:
            check(False, "fechou em 15 segundos")
        check((data / "data" / "session.json").is_file(), "a sessão foi gravada")
    except Exception as error:  # noqa: BLE001 - qualquer falha precisa sair no relatório
        problems.append(repr(error))
    finally:
        process.kill()
        print("===== saída do programa =====")
        print(said())
    times = " / ".join(line for line in said().splitlines() if line.endswith(" ms"))
    print(f"::notice title=Abertura do Rust::{times}")
    for problem in problems:
        print("::error title=Teste da janela::" + problem.replace("%", "%25").replace("\n", " ")[:900])
    return 1 if problems else 0


# As janelas que abrem por atalho a partir do player.
EXTRA_WINDOWS = [
    ("{Ctrl}f", "Localizar item"),
    ("{Ctrl}{Shift}d", "Temporizador"),
    ("{F1}", "Ajuda rápida de atalhos"),
    ("{Ctrl},", "Preferências"),
    ("{Ctrl}g", "Buscar na biblioteca"),
    ("{Ctrl}{Shift}h", "Histórico de reprodução"),
]

if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(main())
