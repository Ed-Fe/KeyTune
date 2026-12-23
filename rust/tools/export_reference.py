#!/usr/bin/env python3
"""Exporta do KeyTune em Python o que o Rust precisa repetir igual.

    python rust/tools/export_reference.py

Gera o catálogo de atalhos, os padrões das configurações, os casos de
referência dos testes e a lista de conferência em ``rust/FUNCOES.md``. Rode de
novo quando o KeyTune em Python mudar.
"""

from __future__ import annotations

import importlib.abc
import importlib.machinery
import json
import pathlib
import re
import sys
import types
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))


class _FakeWx(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    """Um wx de mentira: aqui só interessam as regras, e o wx não existe em todo sistema."""

    def find_spec(self, name, _path, _target=None):
        if name.split(".")[0] == "wx":
            return importlib.machinery.ModuleSpec(name, self, is_package=True)
        return None

    def create_module(self, spec):
        module = types.ModuleType(spec.name)
        module.__getattr__ = lambda name: type(name, (), {}) if name[:1].isupper() else mock.MagicMock()
        return module

    def exec_module(self, _module):
        pass


sys.meta_path.insert(0, _FakeWx())
CORE = ROOT / "rust" / "crates" / "keytune-core"


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")


def export_shortcuts():
    from player.keyboard import shortcuts

    payload = {}
    for scope in (shortcuts.SCOPE_LOCAL, shortcuts.SCOPE_GLOBAL):
        payload[scope] = [
            {
                "id": action.action_id,
                "category": action.category,
                "label": action.label,
                "default": shortcuts.normalize_shortcut(action.default),
                "handler": action.handler,
                "accelerator": action.accelerator,
            }
            for action in shortcuts.actions(scope)
        ]
    write_json(CORE / "data" / "shortcuts.json", payload)
    samples = ["ctrl+shift+p", "Ctrl++", "ctrl+-", "shift+ctrl+a", "a", "", "ctrl", "a+b", "Esc", "pgup",
               "espaço", "win+k", "Alt+F4", "F10", "f25", "ctrl+ç", " Ctrl + M ", "super+f1", "Shift+[", "Ctrl+Tab"]
    write_json(CORE / "tests" / "data" / "shortcuts.json", [
        {
            "input": text,
            "normalized": shortcuts.normalize_shortcut(text),
            "bare": shortcuts.is_bare_shortcut(shortcuts.normalize_shortcut(text)),
            "ok_local": not shortcuts.shortcut_problem(text, "local"),
            "ok_global": not shortcuts.shortcut_problem(text, "global"),
        }
        for text in samples
    ])
    return payload


def export_checklist(actions):
    manual = (ROOT / "docs" / "manual.md").read_text(encoding="utf-8")
    lines = [
        "# Lista de conferência das funções",
        "",
        "Gerada do manual e do catálogo de atalhos por `rust/tools/export_reference.py`.",
        "O estado de cada item fica em `rust/ESTADO.md`.",
        "",
        "## Partes do manual",
        "",
    ]
    for level, title in re.findall(r"^(#{2,3}) (.+)$", manual, flags=re.M):
        lines.append(f"{'    ' if len(level) == 3 else ''}- {title}")
    for scope, heading in (("local", "Ações com atalho na janela"), ("global", "Ações com atalho global")):
        lines += ["", f"## {heading}", ""]
        for action in actions[scope]:
            shortcut = f" (`{action['default']}`)" if action["default"] else " (sem atalho padrão)"
            lines.append(f"- {action['label']}{shortcut}")
    (ROOT / "rust" / "FUNCOES.md").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


SETTINGS_SAMPLES = [None, True, False, 0, 1, 7, -3, 10**7, 2.7, "", "12", " 8 ", "x", "ALPHA", " Party ", "video", "mp3_320",
                    "720", 720, "flac", "off", "night", "hall", "8d", "album", "debug", "pt-br", "en_US", "fr", "wasapi/{0.0.0.00000000}.{ab}",
                    "auto", "alsa/x", ["sponsor", " intro ", 3], ["errors", "chat_status", "x"], {"open": " a.wav ", "x": "b"},
                    {"stop": "ctrl+k", "nada": "F5", "play_pause": "", "next_track": "Ctrl+PageDown", "seek_start": "Tab"},
                    "{artista} - {título}", "{x}", "{a", "a}b", "a/b", [], {}]


def export_extra_settings():
    from player.preferences.models import AppSettings

    defaults = AppSettings().to_dict()
    cases = [{"input": {}, "output": AppSettings.from_dict({}).to_dict()}]
    for sample in SETTINGS_SAMPLES:
        # O mesmo valor em todas as chaves: cada regra recebe todo tipo de coisa.
        data = {key: sample for key in defaults if key not in ("equalizer_custom_presets", "smart_library_smart_playlists")}
        cases.append({"input": data, "output": AppSettings.from_dict(data).to_dict()})
    presets = [{"id": "custom:1", "name": " Meu ", "preamp_db": "3.25", "band_gains_db": [1, "2.35", 99, None]},
               {"id": "custom:2", "band_gains_db": []}, 5]
    rules = [{"name": " A ", "minimum_rating": 9, "limit": "0", "sort_order": "title", "not_played_for_days": -4},
             {"name": ""}, {"name": "B", "exclude_remote": 0, "minimum_play_count": "x"}, "x"]
    data = {"equalizer_custom_presets": presets, "smart_library_smart_playlists": rules,
            "remember_last_folder": False, "last_open_dir": "/x",
            "autodj_enabled": True, "autodj_optional_resources_confirmed": True}
    cases.append({"input": data, "output": AppSettings.from_dict(data).to_dict()})
    write_json(CORE / "tests" / "data" / "settings.json", {"defaults": defaults, "cases": cases})


def export_extra_sound():
    from player.equalizer import dynamics, effects, loudness, models
    from player.equalizer.backend import build_audio_processing_chain, build_mpv_equalizer_filter, load_equalizer_catalog
    from player.preferences.models import AppSettings

    catalog = load_equalizer_catalog()
    frequencies = catalog.band_frequencies_hz
    write_json(CORE / "data" / "sound.json", {
        "presets": [
            {"id": p.preset_id, "name": p.name, "description": p.description, "secret": p.builtin_key in models.SECRET_PRESET_KEYS,
             "preamp_db": p.preamp_db, "band_gains_db": p.band_gains_db,
             "filter": build_mpv_equalizer_filter(p, band_frequencies_hz=frequencies)}
            for p in catalog.builtin_presets
        ],
        "frequencies_hz": frequencies,
        "effects": [
            {"id": e, "name": effects.effect_labels()[e], "description": effects.effect_descriptions()[e],
             "filter": effects.build_mpv_effect_filter(e)} for e in effects.EFFECTS
        ],
        "compressors": [
            {"id": m, "name": dynamics.compressor_mode_labels()[m], "description": dynamics.compressor_mode_descriptions()[m],
             "filter": dynamics.build_mpv_compressor_filter(m)} for m in dynamics.COMPRESSOR_MODES
        ],
        "normalization": loudness.build_mpv_normalization_filter(True),
    })
    cases = []
    for index, gains in enumerate(([0] * 10, [1.5] * 10, [12, -12] * 5, [0, 0, 3.3, 0, 0, -1.2, 0, 0, 0, 9.9], [-5] * 10)):
        settings = AppSettings()
        settings.audio_effect = effects.EFFECTS[index % len(effects.EFFECTS)]
        settings.audio_compressor_mode = dynamics.COMPRESSOR_MODES[index % len(dynamics.COMPRESSOR_MODES)]
        settings.audio_normalization_enabled = bool(index % 2)
        preset = models.create_custom_preset("x", index - 2, list(gains), preset_id="custom:x")
        settings.equalizer_custom_presets = [preset]
        equalizer = build_mpv_equalizer_filter(preset, band_frequencies_hz=frequencies)
        cases.append({"settings": settings.to_dict(), "chain": build_audio_processing_chain(settings, equalizer_chain=equalizer)})
    write_json(CORE / "tests" / "data" / "sound.json", cases)


def export_extra_playlists():
    import random

    from player.playlists.models import PlaylistState

    generator = random.Random(20261222)
    # Embaralhamento fixo, igual ao Shuffler::Reverse do Rust.
    random.shuffle, random.randint = (lambda items: items.reverse()), (lambda low, _high: low)

    def snapshot(state):
        return {
            "current": state.current_index, "queue": list(state.custom_queue), "order": list(state.playback_order),
            "order_position": state.playback_order_position, "history": list(state.shuffle_history),
            "cursor": state.shuffle_history_cursor,
        }

    cases = []
    for case in range(120):
        count = generator.choice([0, 1, 2, 3, 5, 8, 12])
        data = {"items": [f"/m/{i}.mp3" for i in range(count)], "shuffle_enabled": case % 3 != 0,
                "current_index": generator.randint(-2, 13)}
        state = PlaylistState.from_dict(data)
        steps = [{"op": "load", "state": snapshot(state)}]
        added = 100
        for _ in range(40):
            op = generator.choice(["next", "next", "next", "previous", "previous", "select", "enqueue", "append", "reorder", "failed", "peek"])
            step = {"op": op}
            wrap = generator.random() < 0.5
            size = len(state.items)
            if op in ("next", "previous"):
                step["wrap"] = wrap
                step["result"] = state.move_in_playback_order(1 if op == "next" else -1, wrap=wrap)
            elif op == "peek":
                step["wrap"] = wrap
                step["result"] = [state.peek_in_playback_order(d, wrap=wrap) for d in (1, -1)]
            elif op == "select" and size:
                step["index"] = generator.randrange(size)
                state.select_index(step["index"])
            elif op == "enqueue" and size:
                step["path"] = state.items[generator.randrange(size)]
                step["result"] = state.enqueue_item(step["path"])
            elif op == "append":
                step["paths"] = [f"/m/{added}.mp3", *state.items[:1]]
                added += 1
                step["result"] = state.append_items(step["paths"])
            elif op == "reorder" and size > 1:
                step["items"] = generator.sample(state.items, size)
                state.reorder_items(step["items"])
            elif op == "failed" and size and state.current_media_path:
                step["path"] = state.current_media_path
                step["forward"] = wrap
                step["result"] = state.forget_failed_shuffle_entry(step["path"], 1 if wrap else -1)
            else:
                continue
            step["state"] = snapshot(state)
            steps.append(step)
        cases.append({"input": data, "steps": steps})

    saved = []
    for data in (
        {}, {"title": "", "items": ["/a/b/c.d.mp3"]}, {"items": ["/a/b/1.mp3", "/a/b/2.mp3", "", None]},
        {"items": ["/a/1.mp3", "/b/2.mp3"], "browser_item_labels": ["  Um ", ""], "current_media_path": "/b/2.mp3"},
        {"items": ["https://music.youtube.com/watch?v=x"], "repeat_mode": "all", "last_position_ms": "55"},
        {"title": "T", "items": ["/a/1.mp3", "/a/1.mp3"], "custom_queue": ["/a/1.mp3", "/z"], "current_index": 1,
         "playback_gain_db": -9, "tab_type": "x", "folder_sort_by": "size", "equalizer_preset_id": "",
         "autodj_settings": {"enabled": "sim", "beats": "32", "profile": "PARTY", "crossfade_seconds": 99, "transition_sounds": 0},
         "autodj_source_items": ["a", "b"], "autodj_remaining_items": ["b", "c"], "autodj_source_labels": ["", "B"]},
        {"items": ["/a/1.mp3"], "repeat_mode": "nada", "last_position_ms": -4, "was_playing": 1, "shuffle_enabled": 1},
    ):
        saved.append({"input": data, "output": PlaylistState.from_dict(data).to_dict()})
    write_json(CORE / "tests" / "data" / "playlists.json", {"cases": cases, "saved": saved})


def main():
    exported = export_shortcuts()
    export_checklist(exported)
    for name in sorted(globals()):
        if name.startswith("export_extra_"):
            globals()[name]()
    print("local", len(exported["local"]), "global", len(exported["global"]))


if __name__ == "__main__":
    main()
