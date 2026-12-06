"""Strict, dependency-free parsing for ``keytune-plugin.json`` manifests."""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
import re
from typing import Any
from urllib.parse import urlsplit

from ..i18n import _


PLUGIN_ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{2,63}$")
VERSION_RE = re.compile(r"^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$")
API_VERSION_RE = re.compile(r"^[0-9]{1,6}\.[0-9]{1,6}$")
JS_ENTRYPOINT_RE = re.compile(r"(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-][a-zA-Z0-9_.-]*\.mjs")
PLATFORMS = frozenset({"windows", "android"})
RUNTIMES = frozenset({"python", "javascript"})


class ManifestError(ValueError):
    pass


class PluginPermission(str, Enum):
    PLAYBACK_READ = "playback.read"
    PLAYBACK_CONTROL = "playback.control"
    LIBRARY_READ = "library.read"
    LIBRARY_WRITE = "library.write"
    NETWORK = "network"
    FILESYSTEM_READ = "filesystem.read"
    FILESYSTEM_WRITE = "filesystem.write"
    CLIPBOARD = "clipboard"
    NOTIFICATIONS = "notifications"
    UI_MENU = "ui.menu"
    UI_TAB = "ui.tab"
    UI_VIEW = "ui.view"
    SETTINGS = "settings"
    YOUTUBE_MUSIC_READ = "youtube_music.read"
    YOUTUBE_MUSIC_WRITE = "youtube_music.write"
    YT_DLP = "yt_dlp"
    AUTODJ_ANALYZE = "autodj.analyze"
    MEDIA_SOURCE = "media.source"


PERMISSION_DESCRIPTIONS = {
    PluginPermission.PLAYBACK_READ: _("Ler a faixa, a posição e o estado de reprodução"),
    PluginPermission.PLAYBACK_CONTROL: _("Controlar reprodução, volume, fila e troca de faixa"),
    PluginPermission.LIBRARY_READ: _("Consultar a biblioteca carregada, playlists e metadados"),
    PluginPermission.LIBRARY_WRITE: _("Alterar biblioteca, playlists, favoritos e avaliações"),
    PluginPermission.MEDIA_SOURCE: _("Oferecer fontes de mídia para busca e navegação"),
    PluginPermission.NETWORK: _("Acessar a internet e outros serviços de rede"),
    PluginPermission.FILESYSTEM_READ: _("Usar a API do KeyTune para ler arquivos externos"),
    PluginPermission.FILESYSTEM_WRITE: _("Usar a API do KeyTune para criar ou alterar arquivos externos"),
    PluginPermission.CLIPBOARD: _("Ler ou alterar a área de transferência"),
    PluginPermission.NOTIFICATIONS: _("Mostrar avisos e fazer anúncios pelo leitor de telas"),
    PluginPermission.UI_MENU: _("Adicionar ações e submenus"),
    PluginPermission.UI_TAB: _("Adicionar abas ao player"),
    PluginPermission.UI_VIEW: _("Adicionar telas ou painéis"),
    PluginPermission.SETTINGS: _("Armazenar configurações próprias"),
    PluginPermission.YOUTUBE_MUSIC_READ: _("Consultar a conta e a biblioteca do YouTube Music"),
    PluginPermission.YOUTUBE_MUSIC_WRITE: _("Alterar playlists e avaliações do YouTube Music"),
    PluginPermission.YT_DLP: _("Usar o resolvedor de mídia yt-dlp"),
    PluginPermission.AUTODJ_ANALYZE: _("Analisar BPM, batidas, energia e tonalidade de faixas"),
}


def parse_target(runtime: Any, platforms: Any) -> tuple[str, frozenset[str]]:
    if not isinstance(runtime, str) or runtime not in RUNTIMES:
        raise ManifestError(_("Runtime de plugin desconhecido."))
    if (
        not isinstance(platforms, list) or not platforms or len(platforms) > len(PLATFORMS)
        or any(not isinstance(item, str) or item not in PLATFORMS for item in platforms)
        or len(set(platforms)) != len(platforms)
    ):
        raise ManifestError(_("Informe plataformas válidas, sem duplicatas."))
    targets = frozenset(platforms)
    if runtime == "python" and targets != {"windows"}:
        raise ManifestError(_("Plugins Python só são compatíveis com Windows."))
    return runtime, targets


def parse_network_origins(value: Any) -> tuple[str, ...]:
    if not isinstance(value, list) or len(value) > 32:
        raise ManifestError(_("Informe até 32 origens HTTPS para o plugin."))
    origins: list[str] = []
    for item in value:
        if not isinstance(item, str) or not re.fullmatch(r"https://[A-Za-z0-9.-]+(?::[0-9]{1,5})?", item):
            raise ManifestError(_("Cada origem deve usar HTTPS, sem caminho, credenciais ou curingas."))
        try:
            url = urlsplit(item)
            host = url.hostname or ""
            labels = host.split(".")
            if len(host) > 253 or any(
                not re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", label) for label in labels
            ) or url.port == 0:
                raise ValueError()
            origin = f"https://{host}" + (f":{url.port}" if url.port not in (None, 443) else "")
        except ValueError as exc:
            raise ManifestError(_("Origem HTTPS inválida no manifesto.")) from exc
        if origin in origins:
            raise ManifestError(_("Origem HTTPS duplicada no manifesto."))
        origins.append(origin)
    return tuple(sorted(origins))


def compatibility_error(
    *, runtime: str, platforms: frozenset[str], requested_api: str | None,
    minimum_keytune_version: str | None, platform: str, api_version: str,
    keytune_version: str, runtimes: frozenset[str],
) -> str | None:
    if platform not in platforms:
        return _("O plugin não é compatível com {platform}.").format(platform=platform)
    if runtime not in runtimes:
        return _("O runtime {runtime} ainda não está disponível nesta versão do KeyTune.").format(runtime=runtime)
    if requested_api is not None:
        requested = tuple(map(int, requested_api.split(".")))
        supported = tuple(map(int, api_version.split(".")))
        if requested[0] != supported[0] or requested > supported:
            return _("Plugin requer API {api_version}; o KeyTune oferece {host_version}.").format(
                api_version=requested_api, host_version=api_version,
            )
    if minimum_keytune_version is not None:
        # Match the existing host's numeric version comparison.
        def version_parts(value):
            prefix = re.match(r"^[0-9]+\.[0-9]+\.[0-9]+", value)
            return tuple(map(int, prefix[0].split("."))) if prefix else (0, 0, 0)
        if version_parts(minimum_keytune_version) > version_parts(keytune_version):
            return _("Plugin requer KeyTune {required_version} ou posterior; esta versão é {app_version}.").format(
                required_version=minimum_keytune_version, app_version=keytune_version,
            )
    return None


@dataclass(frozen=True)
class PluginManifest:
    id: str
    name: str
    version: str
    api_version: str
    entrypoint: str
    author: str
    description: str = ""
    homepage: str = ""
    license: str = ""
    permissions: frozenset[PluginPermission] = field(default_factory=frozenset)
    isolation: str = "process"
    minimum_keytune_version: str = "2.0.0"
    runtime: str = "python"
    platforms: frozenset[str] = frozenset({"windows"})
    network_origins: tuple[str, ...] = ()

    def compatibility_error(self, **host) -> str | None:
        return compatibility_error(
            runtime=self.runtime, platforms=self.platforms,
            requested_api=self.api_version, minimum_keytune_version=self.minimum_keytune_version, **host,
        )

    @classmethod
    def from_dict(cls, value: dict[str, Any]) -> "PluginManifest":
        if not isinstance(value, dict):
            raise ManifestError(_("O manifesto deve ser um objeto JSON."))
        required = ("id", "name", "version", "api_version", "entrypoint", "author")
        missing = [key for key in required if not str(value.get(key, "")).strip()]
        if missing:
            raise ManifestError(_("Campos obrigatórios ausentes: {fields}").format(fields=", ".join(missing)))
        plugin_id = str(value["id"]).strip()
        if not PLUGIN_ID_RE.fullmatch(plugin_id):
            raise ManifestError(_("O id deve ter de 3 a 64 caracteres minúsculos seguros."))
        version = str(value["version"]).strip()
        if not VERSION_RE.fullmatch(version):
            raise ManifestError(_("A versão deve seguir o versionamento semântico."))
        api_version = str(value["api_version"]).strip()
        if not API_VERSION_RE.fullmatch(api_version):
            raise ManifestError(_("api_version deve usar o formato principal.secundária."))
        minimum_keytune_version = str(value.get("minimum_keytune_version", "2.0.0")).strip()
        if not VERSION_RE.fullmatch(minimum_keytune_version):
            raise ManifestError(_("minimum_keytune_version deve seguir o versionamento semântico."))
        runtime = value.get("runtime", "python")
        runtime, platforms = parse_target(runtime, value.get("platforms", ["windows"] if runtime == "python" else None))
        entrypoint = str(value["entrypoint"]).strip()
        if runtime == "python" and not re.fullmatch(r"[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*:[A-Za-z_]\w*", entrypoint):
            raise ManifestError(_("O entrypoint deve usar o formato modulo:objeto."))
        if runtime == "javascript" and not JS_ENTRYPOINT_RE.fullmatch(entrypoint):
            raise ManifestError(_("O entrypoint JavaScript deve ser um arquivo .mjs relativo ao pacote."))
        try:
            raw_permissions = value.get("permissions", [])
            if not isinstance(raw_permissions, list):
                raise TypeError("permissions")
            permissions = frozenset(PluginPermission(item) for item in raw_permissions)
        except (TypeError, ValueError) as exc:
            raise ManifestError(_("Permissão desconhecida: {error}").format(error=exc)) from exc
        network_origins = parse_network_origins(value.get("network_origins", []))
        if network_origins and (runtime != "javascript" or PluginPermission.NETWORK not in permissions):
            raise ManifestError(_("Origens de rede exigem um plugin JavaScript com permissão de rede."))
        isolation = value.get("isolation", "sandbox" if runtime == "javascript" else "process")
        if runtime == "javascript" and isolation != "sandbox":
            raise ManifestError(_("Plugins JavaScript exigem o modo sandbox."))
        if runtime == "python" and isolation not in ("process", "in_process"):
            raise ManifestError(_("isolation deve ser process ou in_process."))
        return cls(
            id=plugin_id,
            name=str(value["name"]).strip(),
            version=version,
            api_version=api_version,
            entrypoint=entrypoint,
            author=str(value["author"]).strip(),
            description=str(value.get("description", "")).strip(),
            homepage=str(value.get("homepage", "")).strip(),
            license=str(value.get("license", "")).strip(),
            permissions=permissions,
            isolation=isolation,
            minimum_keytune_version=minimum_keytune_version,
            runtime=runtime,
            platforms=platforms,
            network_origins=network_origins,
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.id, "name": self.name, "version": self.version,
            "api_version": self.api_version, "entrypoint": self.entrypoint,
            "author": self.author, "description": self.description,
            "homepage": self.homepage, "license": self.license,
            "permissions": sorted(item.value for item in self.permissions),
            "isolation": self.isolation,
            "minimum_keytune_version": self.minimum_keytune_version,
            "runtime": self.runtime,
            "platforms": sorted(self.platforms),
            "network_origins": list(self.network_origins),
        }
