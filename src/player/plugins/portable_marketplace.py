"""Windows transport for the official portable plugin catalog and reviewed releases."""

from __future__ import annotations

from dataclasses import dataclass
import json
import re
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

from ..constants import APP_VERSION
from ..i18n import _
from .contract import API_VERSION
from .marketplace import MAX_CATALOG_BYTES, MarketplaceEntry, MarketplaceError, parse_catalog
from .portable_archive import MAX_ARCHIVE_BYTES, InactivePackage, inspect_package, store_inactive

CATALOG_URL = "https://raw.githubusercontent.com/Ed-Fe/keytune-plugins/main/catalog-v3.json"
_REPO_DOWNLOAD = "/ed-fe/keytune-plugins/releases/download/"
_ASSET_HOSTS = frozenset({"release-assets.githubusercontent.com", "objects.githubusercontent.com"})


def _download_url_allowed(url, *, redirected=False):
    try:
        info = urlsplit(url)
        if (info.scheme != "https" or info.username is not None or info.password is not None
                or info.port not in (None, 443) or info.fragment
                or any(ord(c) <= 32 or ord(c) >= 127 or c == "\\" for c in url)):
            return False
        if info.hostname == "raw.githubusercontent.com" and not info.query:
            return re.fullmatch(r"/Ed-Fe/keytune-plugins/[0-9a-f]{40}/packages/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,120}\.ktplugin",
                                info.path, flags=re.IGNORECASE) is not None
        if redirected and info.hostname in _ASSET_HOSTS:
            return True
        return (info.hostname == "github.com" and not info.query
                and info.path.lower().startswith(_REPO_DOWNLOAD)
                and len(info.path[len(_REPO_DOWNLOAD):].split("/")) == 2
                and all(part and part not in {".", ".."} and "%" not in part
                        for part in info.path[len(_REPO_DOWNLOAD):].split("/"))
                and info.path.lower().endswith(".ktplugin"))
    except ValueError:
        return False


class _Redirects(HTTPRedirectHandler):
    max_redirections = 4

    def __init__(self, allowed):
        self.allowed = allowed

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not self.allowed(newurl):
            raise MarketplaceError(_("O download foi redirecionado para um endereço não permitido."))
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _read(url, *, maximum, valid_redirect, accept):
    request = Request(url, headers={"Accept": accept, "User-Agent": "KeyTune plugin marketplace"})
    with build_opener(_Redirects(valid_redirect)).open(request, timeout=10) as response:
        payload = response.read(maximum + 1)
    if len(payload) > maximum:
        raise MarketplaceError(_("O marketplace retornou um arquivo maior que o limite permitido."))
    return payload


def _unique_fields(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise MarketplaceError(_("O catálogo contém campos duplicados."))
        obj[key] = value
    return obj


def fetch_portable_catalog():
    payload = _read(CATALOG_URL, maximum=MAX_CATALOG_BYTES, valid_redirect=lambda url: url == CATALOG_URL,
                    accept="application/json")
    # Strict duplicate-key parsing before sharing the compatibility parser with legacy.
    document = json.loads(payload.decode("utf-8"), object_pairs_hook=_unique_fields)
    if not isinstance(document, dict) or type(document.get("schema_version")) is not int:
        raise MarketplaceError(_("Versão de catálogo incompatível."))
    entries = parse_catalog(json.dumps(document))
    if any(not valid_portable_entry(entry) for entry in entries):
        raise MarketplaceError(_("O catálogo portátil contém uma entrada inválida."))
    return [entry for entry in entries if "windows" in entry.platforms]


def valid_portable_entry(entry):
    return (entry.runtime == "javascript" and entry.api_version is not None
            and entry.minimum_keytune_version is not None and _download_url_allowed(entry.download_url))


def portable_compatibility(entry):
    # This checks whether the package can be stored. It does not claim a live Windows runtime.
    return entry.compatibility_error(platform="windows", api_version=API_VERSION,
                                     keytune_version=APP_VERSION, runtimes=frozenset({"javascript"}))


@dataclass(frozen=True)
class PortableReview:
    entry: MarketplaceEntry
    payload: bytes
    package: InactivePackage


def download_for_review(entry):
    if not valid_portable_entry(entry):
        raise MarketplaceError(_("A entrada não pertence ao catálogo de plugins portáteis."))
    error = portable_compatibility(entry)
    if error:
        raise MarketplaceError(error)
    payload = _read(entry.download_url, maximum=MAX_ARCHIVE_BYTES,
                    valid_redirect=lambda url: _download_url_allowed(url, redirected=True),
                    accept="application/octet-stream")
    return PortableReview(entry, payload, inspect_package(payload, keytune_version=APP_VERSION, catalog_entry=entry))


def install_reviewed(review, store, *, replace_sha256=None):
    return store_inactive(review.payload, store, approved_sha256=review.package.sha256,
                          keytune_version=APP_VERSION, catalog_entry=review.entry,
                          replace_sha256=replace_sha256)


def plugin_matches(entry, query):
    value = " ".join((entry.name, entry.author, entry.description, entry.id)).casefold()
    return all(word in value for word in query.casefold().split())
