"""Versões e canais de atualização, sem depender de wx nem do resto do app.

O canal estável recebe só as releases normais (``vX.Y.Z``). O canal alfa recebe
também as pré-releases que o workflow publica a cada push no branch ``alpha``,
com versões como ``2.7.0-alpha.12``. A comparação segue o SemVer: uma alfa vem
antes da estável de mesmo número (``2.7.0-alpha.12`` < ``2.7.0``), e alfas do
mesmo número se ordenam pelo contador (``alpha.9`` < ``alpha.10``).

Este módulo não importa nada do pacote: o script ``scripts/alpha_release.py`` e
os testes o carregam direto pelo caminho do arquivo.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Callable, Iterable

# Os mesmos valores de ``UPDATE_CHANNEL_*`` em ``constants.py`` (um teste confere).
STABLE = "stable"
ALPHA = "alpha"
CHANNELS = (STABLE, ALPHA)

ALPHA_LABEL = "alpha"

_VERSION_PATTERN = re.compile(r"(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?")


@dataclass(frozen=True)
class Version:
    core: tuple[int, ...]
    prerelease: tuple[str, ...] = ()

    @property
    def is_prerelease(self) -> bool:
        return bool(self.prerelease)

    def __str__(self) -> str:
        text = ".".join(str(part) for part in self.core)
        if self.prerelease:
            text = f"{text}-{'.'.join(self.prerelease)}"
        return text


def normalize_channel(value) -> str:
    text = str(value or "").strip().casefold()
    return text if text in CHANNELS else STABLE


def parse_version(value) -> Version:
    """Lê ``v2.7.0-alpha.3``, ``2.6.0`` ou ``KeyTune 2.6``; o que não tiver número vira 0."""
    text = str(value or "").strip()
    if text[:1] in ("v", "V"):
        text = text[1:]
    match = _VERSION_PATTERN.search(text)
    if not match:
        return Version(core=(0,))
    core = tuple(int(part) for part in match.group(1).split("."))
    prerelease = tuple(item for item in (match.group(2) or "").split(".") if item)
    return Version(core=core, prerelease=prerelease)


def normalize_version(value) -> str:
    """A versão sem o ``v`` nem texto em volta, com a parte de pré-release (``2.7.0-alpha.3``)."""
    text = str(value or "").strip()
    if text[:1] in ("v", "V"):
        text = text[1:]
    match = _VERSION_PATTERN.search(text)
    if not match:
        return text
    core = match.group(1)
    prerelease = match.group(2)
    return f"{core}-{prerelease}" if prerelease else core


def compare_versions(left, right) -> int:
    """-1, 0 ou 1, como no SemVer; ``2.6`` e ``2.6.0`` são iguais."""
    left_key = version_sort_key(left)
    right_key = version_sort_key(right)
    return (left_key > right_key) - (left_key < right_key)


def is_newer_version(candidate, current) -> bool:
    return compare_versions(candidate, current) > 0


def is_prerelease_version(value) -> bool:
    return parse_version(value).is_prerelease


def version_sort_key(value):
    version = value if isinstance(value, Version) else parse_version(value)
    core = list(version.core)
    while len(core) > 1 and core[-1] == 0:
        core.pop()
    # Sem pré-release ordena depois de qualquer pré-release do mesmo número.
    if not version.prerelease:
        return (tuple(core), (1,))
    identifiers = []
    for identifier in version.prerelease:
        if identifier.isdigit():
            identifiers.append((0, int(identifier), ""))
        else:
            identifiers.append((1, 0, identifier.casefold()))
    return (tuple(core), (0, tuple(identifiers)))


def release_version(payload: dict) -> str:
    return normalize_version(payload.get("tag_name") or payload.get("name") or "")


def pick_release(
    releases: Iterable[dict],
    channel: str,
    *,
    has_required_assets: Callable[[dict], bool] = lambda _payload: True,
) -> dict | None:
    """A release mais nova que o canal aceita, entre as que trazem os arquivos certos.

    O canal estável nunca escolhe uma pré-release, nem uma release cujo número
    tenha parte de pré-release (``-alpha``), mesmo que alguém esqueça de
    marcá-la. O alfa escolhe a mais nova de todas, estável ou alfa. Rascunhos
    ficam de fora.
    """
    channel = normalize_channel(channel)
    best_payload = None
    best_key = None
    for payload in releases:
        if not isinstance(payload, dict) or payload.get("draft"):
            continue
        version_text = release_version(payload)
        if not version_text or not re.match(r"\d", version_text):
            continue
        version = parse_version(version_text)
        if channel == STABLE and (payload.get("prerelease") or version.is_prerelease):
            continue
        if not has_required_assets(payload):
            continue
        key = version_sort_key(version)
        if best_key is None or key > best_key:
            best_payload = payload
            best_key = key
    return best_payload


def alpha_version(app_version: str, published_versions: Iterable[str], build_number: int) -> str:
    """O número de uma alfa: ``<base>-alpha.<build_number>``.

    A base é a versão do código (``APP_VERSION``). Se já existe uma estável com
    esse número ou maior, a alfa fica logo acima da maior estável (sobe o último
    número), para que quem está no canal alfa sempre veja a alfa como novidade.
    """
    if int(build_number) < 1:
        raise ValueError("build_number must be positive")
    base = parse_version(app_version).core
    stable_cores = [
        parse_version(text).core
        for text in published_versions
        if text and not parse_version(text).is_prerelease and re.match(r"v?\d", str(text).strip())
    ]
    if stable_cores:
        newest_stable = max(stable_cores, key=lambda core: version_sort_key(Version(core=core)))
        if compare_versions(Version(core=base), Version(core=newest_stable)) <= 0:
            padded = list(newest_stable) + [0] * max(0, 3 - len(newest_stable))
            padded[-1] += 1
            base = tuple(padded)
    base_text = ".".join(str(part) for part in base)
    return f"{base_text}-{ALPHA_LABEL}.{int(build_number)}"


_VERSION_FIELD_MAX = 65535


def numeric_version(version_text: str) -> str:
    """Quatro números para o Windows (``2.7.0-alpha.12`` -> ``2.7.0.12``).

    Cada campo do VersionInfo do Windows vai até 65535; um número maior faria
    o Inno Setup recusar o build, então ele fica no limite. Esses números só
    aparecem nas propriedades do arquivo: o atualizador compara pela tag.
    """
    version = parse_version(version_text)
    core = list(version.core[:3]) + [0] * max(0, 3 - len(version.core))
    build = 0
    for identifier in reversed(version.prerelease):
        if identifier.isdigit():
            build = int(identifier)
            break
    return ".".join(str(min(int(part), _VERSION_FIELD_MAX)) for part in [*core[:3], build])
