"""GitHub-friendly marketplace catalog parsing and retrieval."""

from __future__ import annotations

from dataclasses import dataclass
import json
from typing import Any
from urllib.parse import urlparse
from urllib.request import Request, urlopen

from ..i18n import _
from .manifest import API_VERSION_RE, PLUGIN_ID_RE, VERSION_RE, ManifestError, PluginManifest, compatibility_error, parse_target

DEFAULT_CATALOG_URL = "https://raw.githubusercontent.com/ed-fe/keytune-plugins/main/catalog.json"
MAX_CATALOG_BYTES = 2 * 1024 * 1024
COMPATIBILITY_FIELDS = frozenset({"runtime", "platforms", "api_version", "minimum_keytune_version"})


class MarketplaceError(RuntimeError):
    pass


@dataclass(frozen=True)
class MarketplaceEntry:
    id: str
    name: str
    version: str
    description: str
    author: str
    download_url: str
    sha256: str
    homepage: str = ""
    verified: bool = False
    runtime: str = "python"
    platforms: frozenset[str] = frozenset({"windows"})
    api_version: str | None = None
    minimum_keytune_version: str | None = None

    def compatibility_error(self, **host) -> str | None:
        return compatibility_error(
            runtime=self.runtime, platforms=self.platforms, requested_api=self.api_version,
            minimum_keytune_version=self.minimum_keytune_version, **host,
        )

    def validate_manifest(self, manifest: PluginManifest) -> None:
        if (
            manifest.id != self.id or manifest.version != self.version
            or manifest.runtime != self.runtime or manifest.platforms != self.platforms
            or (self.api_version is not None and manifest.api_version != self.api_version)
            or (
                self.minimum_keytune_version is not None
                and manifest.minimum_keytune_version != self.minimum_keytune_version
            )
        ):
            raise MarketplaceError(_("O manifesto do pacote não corresponde à entrada do marketplace."))

    @classmethod
    def from_dict(cls, value: dict[str, Any]) -> "MarketplaceEntry":
        required = ("id", "name", "version", "author", "download_url", "sha256")
        if not isinstance(value, dict) or any(not value.get(key) for key in required):
            raise MarketplaceError(_("Entrada incompleta no catálogo."))
        if not PLUGIN_ID_RE.fullmatch(str(value["id"])) or not VERSION_RE.fullmatch(str(value["version"])):
            raise MarketplaceError(_("Identificador ou versão inválida no catálogo."))
        parsed = urlparse(str(value["download_url"]))
        if parsed.scheme != "https" or not parsed.netloc:
            raise MarketplaceError(_("Downloads do marketplace devem usar HTTPS."))
        checksum = str(value["sha256"]).lower()
        if len(checksum) != 64 or any(char not in "0123456789abcdef" for char in checksum):
            raise MarketplaceError(_("Checksum SHA-256 inválido no catálogo."))
        if "verified" in value and not isinstance(value["verified"], bool):
            raise MarketplaceError(_("O campo verified deve ser verdadeiro ou falso."))
        profile = cls._compatibility_profile(value)
        return cls(
            id=str(value["id"]), name=str(value["name"]), version=str(value["version"]),
            description=str(value.get("description", "")), author=str(value["author"]),
            download_url=str(value["download_url"]), sha256=checksum,
            homepage=str(value.get("homepage", "")), verified=bool(value.get("verified", False)),
            **profile,
        )


    @staticmethod
    def _compatibility_profile(value: dict[str, Any]) -> dict[str, Any]:
        fields = COMPATIBILITY_FIELDS.intersection(value)
        if not fields:
            return {}
        if fields != COMPATIBILITY_FIELDS:
            raise MarketplaceError(_("Metadados de compatibilidade incompletos no catálogo."))
        try:
            runtime, platforms = parse_target(value["runtime"], value["platforms"])
        except ManifestError as exc:
            raise MarketplaceError(str(exc)) from exc
        requested = value["api_version"]
        minimum = value["minimum_keytune_version"]
        if not isinstance(requested, str) or not API_VERSION_RE.fullmatch(requested):
            raise MarketplaceError(_("Versão de API inválida no catálogo."))
        if not isinstance(minimum, str) or not VERSION_RE.fullmatch(minimum):
            raise MarketplaceError(_("Versão mínima do KeyTune inválida no catálogo."))
        return {"runtime": runtime, "platforms": platforms, "api_version": requested, "minimum_keytune_version": minimum}


def parse_catalog(payload: bytes | str) -> list[MarketplaceEntry]:
    try:
        document = json.loads(payload)
    except (json.JSONDecodeError, UnicodeDecodeError) as exc:
        raise MarketplaceError(_("O catálogo não contém JSON válido.")) from exc
    if not isinstance(document, dict) or document.get("schema_version") != 1:
        raise MarketplaceError(_("Versão de catálogo incompatível."))
    plugins = document.get("plugins")
    if not isinstance(plugins, list):
        raise MarketplaceError(_("A lista de plugins do catálogo é inválida."))
    entries = [MarketplaceEntry.from_dict(item) for item in plugins]
    if len({item.id for item in entries}) != len(entries):
        raise MarketplaceError(_("O catálogo contém ids duplicados."))
    return entries


def fetch_catalog(url: str = DEFAULT_CATALOG_URL, *, timeout: int = 15) -> list[MarketplaceEntry]:
    request = Request(url, headers={"Accept": "application/json", "User-Agent": "KeyTune/2 plugin-marketplace"})
    try:
        with urlopen(request, timeout=timeout) as response:
            if not str(response.geturl()).startswith("https://"):
                raise MarketplaceError(_("O catálogo foi redirecionado para uma conexão não segura."))
            payload = response.read(MAX_CATALOG_BYTES + 1)
    except OSError as exc:
        raise MarketplaceError(_("Não foi possível acessar o marketplace: {error}").format(error=exc)) from exc
    if len(payload) > MAX_CATALOG_BYTES:
        raise MarketplaceError(_("O catálogo excede o limite de tamanho."))
    return parse_catalog(payload)
