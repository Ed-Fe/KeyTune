"""Pure pre-transport policy for portable plugin HTTP requests.

No resolver, network client, OS handle, or app account is exposed here. Call
only from the host, beyond the isolated worker's IPC boundary.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable
from dataclasses import dataclass
from ipaddress import IPv4Address, IPv6Address, ip_address, ip_network
import re
from urllib.parse import urljoin, urlsplit

from .manifest import PLUGIN_ID_RE, PluginPermission

MAX_URL_BYTES = 2048
MAX_HEADER_BYTES = 512
MAX_DNS_ANSWERS = 16
MAX_REDIRECTS = 3
MAX_RESPONSE_BYTES = 256 * 1024
HTTP_DEADLINE_SECONDS = 5
_ALLOWED_HEADERS = frozenset({"accept", "accept-language"})
_HEX_SHA256 = re.compile(r"[0-9a-f]{64}")
_LABEL = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
_AUTHORITY = re.compile(r"([a-zA-Z0-9.-]+)(?::([1-9][0-9]{0,4}))?")
_BAD_ESCAPE = re.compile(r"%(?![0-9a-fA-F]{2})")
_PUBLIC_V6_RANGE = ip_network("2000::/3")
_BLOCK_V6 = tuple(map(ip_network, ("2001::/23", "2002::/16", "3fff::/20")))
_BLOCK_V4 = tuple(map(ip_network, ("192.0.0.0/24", "192.88.99.0/24")))
Address = IPv4Address | IPv6Address


class CapabilityDenied(ValueError):
    """Safe to report without exposing URLs, DNS answers, or plugin data."""


@dataclass(frozen=True, slots=True)
class PluginArtifact:
    """Construct from verified installed bytes, never from worker JSON."""

    plugin_id: str
    sha256: str

    def __post_init__(self) -> None:
        if (
            not isinstance(self.plugin_id, str)
            or not PLUGIN_ID_RE.fullmatch(self.plugin_id)
            or not isinstance(self.sha256, str)
            or not _HEX_SHA256.fullmatch(self.sha256)
        ):
            raise CapabilityDenied("invalid_plugin_artifact")


@dataclass(frozen=True, slots=True)
class HttpGrant:
    """An immutable snapshot read from the host's active consent store."""

    artifact: PluginArtifact
    enabled: bool
    permissions: frozenset[PluginPermission]
    declared_origins: frozenset[str]
    approved_origins: frozenset[str]


@dataclass(frozen=True, slots=True)
class HttpRequestPlan:
    artifact: PluginArtifact
    url: str
    origin: str
    host: str
    port: int
    target: str
    headers: tuple[tuple[str, str], ...]
    redirects: int
    method: str = "GET"


@dataclass(frozen=True, slots=True)
class ConnectionPlan:
    request: HttpRequestPlan
    addresses: tuple[Address, ...]
    max_response_bytes: int = MAX_RESPONSE_BYTES


def _safe_reference(value: object) -> str:
    if (
        not isinstance(value, str) or not 0 < len(value) <= MAX_URL_BYTES
        or any(not 0x21 <= ord(c) <= 0x7e for c in value)
        or any(c in value for c in "\\#") or _BAD_ESCAPE.search(value)
    ):
        raise CapabilityDenied("invalid_http_url")
    return value


def _destination(url: object) -> tuple[str, str, str, int, str]:
    raw = _safe_reference(url)
    try:
        parts = urlsplit(raw)
    except ValueError:
        raise CapabilityDenied("invalid_http_url") from None
    authority = _AUTHORITY.fullmatch(parts.netloc)
    if parts.scheme != "https" or authority is None or not raw.startswith("https://"):
        raise CapabilityDenied("invalid_http_url")
    host = authority[1].lower()
    labels = host.split(".")
    # Use only ASCII FQDNs, never bare names, ambiguous numeric hosts, or literals.
    if len(host) > 253 or len(labels) < 2 or not labels[-1][:1].isalpha() or any(
        not _LABEL.fullmatch(label) for label in labels
    ):
        raise CapabilityDenied("invalid_http_url")
    port = int(authority[2]) if authority[2] else 443
    if port > 65535:
        raise CapabilityDenied("invalid_http_url")
    origin = f"https://{host}" + (f":{port}" if port != 443 else "")
    target = (parts.path or "/") + (f"?{parts.query}" if parts.query else "")
    if target.startswith("//"):
        raise CapabilityDenied("invalid_http_url")
    return origin + target, origin, host, port, target


def _headers(value: object) -> tuple[tuple[str, str], ...]:
    if type(value) is not dict or len(value) > len(_ALLOWED_HEADERS):
        raise CapabilityDenied("invalid_http_headers")
    result: dict[str, str] = {}
    for key, data in value.items():
        if not isinstance(key, str) or len(key) > 32:
            raise CapabilityDenied("invalid_http_headers")
        name = key.lower()
        if (
            name not in _ALLOWED_HEADERS or name in result or not isinstance(data, str)
            or not 0 < len(data) <= MAX_HEADER_BYTES or data != data.strip()
            or any(not 0x20 <= ord(c) <= 0x7e for c in data)
        ):
            raise CapabilityDenied("invalid_http_headers")
        result[name] = data
    return tuple(sorted(result.items()))


def _public_address(value: object) -> Address:
    if not isinstance(value, str) or len(value) > 45 or "%" in value:
        raise CapabilityDenied("unsafe_dns_answer")
    try:
        address = ip_address(value)
    except ValueError:
        raise CapabilityDenied("unsafe_dns_answer") from None
    if (
        not address.is_global or address.is_multicast or address.is_reserved
        or address.is_loopback or address.is_link_local or address.is_unspecified
    ):
        raise CapabilityDenied("unsafe_dns_answer")
    if isinstance(address, IPv6Address):
        if address not in _PUBLIC_V6_RANGE or any(address in block for block in _BLOCK_V6):
            raise CapabilityDenied("unsafe_dns_answer")
    elif any(address in block for block in _BLOCK_V4):
        raise CapabilityDenied("unsafe_dns_answer")
    return address


class PortableHttpPolicy:
    """Validate requests on permission checks, redirects, and after DNS.

    `load_grant` must perform a fresh lookup for this artifact each time. A
    transport must connect only to a returned address, verify the hostname/TLS,
    never retry via an unpinned path, and enforce its own monotonic deadline.
    """

    def __init__(self, load_grant: Callable[[PluginArtifact], HttpGrant | None]) -> None:
        self._load_grant = load_grant

    def _require_grant(self, artifact: PluginArtifact, origin: str) -> None:
        grant = self._load_grant(artifact)
        if (
            grant is None or grant.artifact != artifact or grant.enabled is not True
            or PluginPermission.NETWORK not in grant.permissions
            or origin not in grant.declared_origins or origin not in grant.approved_origins
        ):
            raise CapabilityDenied("network_permission_denied")

    def request(self, artifact: PluginArtifact, args: object) -> HttpRequestPlan:
        # Allow exactly one read-only method and no body field, even if null.
        if type(args) is not dict or len(args) > 3 or args.keys() - {"url", "method", "headers"}:
            raise CapabilityDenied("invalid_http_request")
        if args.get("method", "GET") != "GET":
            raise CapabilityDenied("invalid_http_method")
        url, origin, host, port, target = _destination(args.get("url"))
        headers = _headers(args.get("headers", {}))
        self._require_grant(artifact, origin)
        return HttpRequestPlan(artifact, url, origin, host, port, target, headers, 0)

    def redirect(self, previous: HttpRequestPlan, location: str) -> HttpRequestPlan:
        self._require_grant(previous.artifact, previous.origin)
        if previous.redirects >= MAX_REDIRECTS:
            raise CapabilityDenied("too_many_redirects")
        ref = _safe_reference(location)
        if ref.startswith("//"):
            raise CapabilityDenied("invalid_http_url")
        url, origin, host, port, target = _destination(urljoin(previous.url, ref))
        # A source can explicitly request another approved origin, but an
        # automatic redirect must not carry its request there.
        if origin != previous.origin:
            raise CapabilityDenied("redirect_origin_denied")
        self._require_grant(previous.artifact, origin)
        return HttpRequestPlan(
            previous.artifact, url, origin, host, port, target, previous.headers, previous.redirects + 1,
        )

    def after_dns(self, request: HttpRequestPlan, answers: Iterable[str]) -> ConnectionPlan:
        # Do not accept the public subset of a mixed response. Abort in its
        # entirety, and put a bound on consumption before allocating more.
        addresses: list[Address] = []
        for index, answer in enumerate(answers):
            if index >= MAX_DNS_ANSWERS:
                raise CapabilityDenied("unsafe_dns_answer")
            address = _public_address(answer)
            if address not in addresses:
                addresses.append(address)
        if not addresses:
            raise CapabilityDenied("unsafe_dns_answer")
        self._require_grant(request.artifact, request.origin)
        return ConnectionPlan(request, tuple(addresses))

    def verify_peer(self, connection: ConnectionPlan, actual_address: str) -> None:
        """Recheck consent and the numeric peer before sending any HTTP bytes."""
        if _public_address(actual_address) not in connection.addresses:
            raise CapabilityDenied("unexpected_http_peer")
        self._require_grant(connection.request.artifact, connection.request.origin)
