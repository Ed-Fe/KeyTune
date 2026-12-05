from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from threading import Event
from urllib import error, request

from ..constants import (
    APP_VERSION,
    GITHUB_REPOSITORY_NAME,
    GITHUB_REPOSITORY_OWNER,
    UPDATE_DOWNLOAD_CHUNK_SIZE,
    UPDATE_HTTP_TIMEOUT_SECONDS,
    WINDOWS_PORTABLE_ARCHIVE_NAME,
    WINDOWS_PORTABLE_CHECKSUM_NAME,
    WINDOWS_SETUP_CHECKSUM_NAME,
    WINDOWS_SETUP_EXECUTABLE_NAME,
)
from ..i18n import SOURCE_LANGUAGE, _, get_active_language
from ..install_info import read_install_info
from ..log import get_logger
from . import channels
from .channels import ALPHA as CHANNEL_ALPHA
from .channels import STABLE as CHANNEL_STABLE


_logger = get_logger(__name__)


UPDATE_REPOSITORY_OWNER_ENV = "MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER"
UPDATE_REPOSITORY_NAME_ENV = "MEDIA_PLAYER_UPDATE_REPOSITORY_NAME"


class UpdateError(RuntimeError):
    pass


class UpdateCancelledError(UpdateError):
    pass


@dataclass(frozen=True)
class UpdateInfo:
    current_version: str
    latest_version: str
    release_name: str
    release_page_url: str
    release_notes: str
    archive_name: str
    archive_url: str
    archive_size_bytes: int
    checksum_name: str | None = None
    checksum_url: str | None = None
    # Verdadeiro quando a versão oferecida é uma alfa (pré-release).
    prerelease: bool = False


# Quantas releases o canal alfa lê de uma vez; as mais novas vêm primeiro.
_ALPHA_RELEASES_PAGE_SIZE = 30


def check_for_update(channel: str = CHANNEL_STABLE) -> UpdateInfo | None:
    channel = channels.normalize_channel(channel)
    current_version = normalize_version(APP_VERSION)
    _logger.info("Checking for updates (current version: %s, channel: %s)", current_version, channel)
    payload = _fetch_release_payload(channel)
    if payload is None:
        _logger.info("No release available on the %s channel", channel)
        return None
    latest_release = _update_info_from_payload(payload)
    if not is_newer_version(latest_release.latest_version, current_version):
        _logger.info("No update available; already on latest version %s", latest_release.latest_version)
        return None
    _logger.info("Update available: %s -> %s", current_version, latest_release.latest_version)
    return latest_release


def fetch_latest_release(channel: str = CHANNEL_STABLE) -> UpdateInfo:
    payload = _fetch_release_payload(channels.normalize_channel(channel))
    if payload is None:
        raise UpdateError(_("Não foi possível ler a versão mais recente."))
    return _update_info_from_payload(payload)


def _fetch_release_payload(channel: str) -> dict | None:
    """A release mais nova do canal, já com os arquivos que esta instalação usa.

    Estável: ``/releases/latest``, que o GitHub nunca aponta para uma
    pré-release. Alfa: a lista de releases, de onde sai a mais nova entre as
    estáveis e as alfas.
    """
    repository_owner, repository_name = _configured_update_repository()
    base_url = f"https://api.github.com/repos/{repository_owner}/{repository_name}/releases"
    if channel == CHANNEL_ALPHA:
        page = 1
        while True:
            api_url = f"{base_url}?per_page={_ALPHA_RELEASES_PAGE_SIZE}&page={page}"
            _logger.debug("Fetching release list from: %s", api_url)
            releases = _fetch_json_list(api_url)
            release = channels.pick_release(releases, CHANNEL_ALPHA, has_required_assets=_release_has_archive)
            if release is not None or len(releases) < _ALPHA_RELEASES_PAGE_SIZE:
                return release
            page += 1

    api_url = f"{base_url}/latest"
    _logger.debug("Fetching latest release info from: %s", api_url)
    payload = _fetch_json(api_url)
    # Mesmo que /latest aponte por engano para uma alfa, o canal estável não a oferece.
    return channels.pick_release([payload], CHANNEL_STABLE)


def _release_has_archive(payload: dict) -> bool:
    """A alfa só vale quando o arquivo e o ``.sha256`` dele já estão na release.

    O GitHub mostra a release antes de terminar de enviar os arquivos; sem
    esperar o checksum, uma alfa recém-publicada poderia ser instalada sem a
    conferência do SHA-256.
    """
    assets = payload.get("assets")
    if not isinstance(assets, list):
        return False
    archive = _select_archive_asset(assets)
    if archive is None or not archive.get("browser_download_url"):
        return False
    expected_checksum = f'{archive.get("name")}.sha256'.casefold()
    checksum = _select_checksum_asset(assets)
    return bool(
        checksum and checksum.get("browser_download_url")
        and str(checksum.get("name")).casefold() == expected_checksum
    )


def _update_info_from_payload(payload: dict) -> UpdateInfo:
    tag_name = normalize_version(payload.get("tag_name") or payload.get("name") or "")
    if not tag_name:
        raise UpdateError(_("Não foi possível ler a versão mais recente."))

    _logger.debug("Latest release tag: %s", tag_name)

    assets = payload.get("assets")
    if not isinstance(assets, list):
        raise UpdateError(_("Não foi possível ler os arquivos da atualização."))

    archive_asset = _select_archive_asset(assets)
    if archive_asset is None:
        raise UpdateError(_("Não foi encontrado o arquivo da atualização."))

    checksum_asset = _select_checksum_asset(assets)
    archive_name = str(archive_asset.get("name") or _preferred_archive_name())
    archive_url = str(archive_asset.get("browser_download_url") or "").strip()
    if not archive_url:
        raise UpdateError(_("Não foi possível abrir o arquivo da atualização."))

    return UpdateInfo(
        current_version=normalize_version(APP_VERSION),
        latest_version=tag_name,
        release_name=str(payload.get("name") or payload.get("tag_name") or archive_name),
        release_page_url=str(payload.get("html_url") or "").strip(),
        release_notes=_localized_release_notes(assets, str(payload.get("body") or "").strip()),
        archive_name=archive_name,
        archive_url=archive_url,
        archive_size_bytes=_safe_int(archive_asset.get("size")),
        checksum_name=str(checksum_asset.get("name") or "").strip() or None if checksum_asset else None,
        checksum_url=str(checksum_asset.get("browser_download_url") or "").strip() or None if checksum_asset else None,
        prerelease=bool(payload.get("prerelease")) or channels.is_prerelease_version(tag_name),
    )


def release_notes_asset_name(language: str) -> str:
    return f"release-notes.{language}.md"


def _localized_release_notes(assets: list[dict], default_notes: str) -> str:
    """Notas da release no idioma ativo, publicadas como asset ``release-notes.<idioma>.md``.

    O corpo da release está em português; sem o asset do idioma, ou se ele não
    puder ser baixado, vale o corpo.
    """
    language = get_active_language()
    if not language or language == SOURCE_LANGUAGE:
        return default_notes

    asset_name = release_notes_asset_name(language).casefold()
    for asset in assets:
        if str(asset.get("name") or "").casefold() != asset_name:
            continue
        url = str(asset.get("browser_download_url") or "").strip()
        if not url:
            break
        try:
            localized = _download_text(url).strip()
        except (UpdateError, OSError, UnicodeDecodeError):
            _logger.warning("Could not download localized release notes (%s)", asset_name)
            break
        return localized or default_notes
    return default_notes


def download_release_archive(
    update_info: UpdateInfo,
    *,
    progress_callback=None,
    cancel_event: Event | None = None,
) -> Path:
    from ..portable import is_portable

    # A versão portátil substitui os arquivos no lugar. Sem o hash, não baixa.
    portable = is_portable()
    if portable and not update_info.checksum_url:
        raise UpdateError(_("Não foi possível validar a integridade do arquivo."))

    download_dir = Path(tempfile.mkdtemp(prefix="keytune-update-"))
    target_path = download_dir / update_info.archive_name
    partial_path = target_path.with_suffix(f"{target_path.suffix}.part")

    try:
        downloaded_bytes, total_bytes = _download_file(
            update_info.archive_url,
            partial_path,
            expected_size=update_info.archive_size_bytes,
            progress_callback=progress_callback,
            cancel_event=cancel_event,
        )
        os.replace(partial_path, target_path)
        _logger.info(
            "Release archive downloaded: %s (%s)",
            update_info.archive_name,
            format_byte_count(update_info.archive_size_bytes),
        )

        if update_info.checksum_url:
            if progress_callback is not None:
                progress_callback(downloaded_bytes, total_bytes, _("Validando integridade do pacote..."))
            expected_checksum = _download_expected_checksum(update_info.checksum_url)
            actual_checksum = _calculate_sha256(target_path)
            if actual_checksum.lower() != expected_checksum.lower():
                raise UpdateError(_("O arquivo baixado não pôde ser validado."))

        if portable:
            from ..portable_update import PortableApplyError, validate_portable_archive

            def check_cancelled():
                if cancel_event is not None and cancel_event.is_set():
                    raise UpdateCancelledError()

            try:
                check_cancelled()
                validate_portable_archive(
                    target_path, Path(sys.executable).name, check_cancelled=check_cancelled
                )
                check_cancelled()
            except PortableApplyError as exc:
                raise UpdateError(str(exc)) from exc

        _logger.info("Release archive integrity verified: %s", target_path)
        return target_path
    except Exception:
        shutil.rmtree(download_dir, ignore_errors=True)
        raise


def can_self_update() -> bool:
    return sys.platform.startswith("win") and getattr(sys, "frozen", False)


def unsupported_install_message() -> str:
    return (
        _("A instalação automática só está disponível na versão do Windows empacotada.")
    )


# Silent install flags for the Inno Setup installer. The installer's [Run]
# section relaunches KeyTune automatically when invoked silently.
_SILENT_INSTALL_FLAGS = (
    "/VERYSILENT",
    "/SP-",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/NOCANCEL",
)


_INSTALLER_STARTUP_CHECK_SECONDS = 2.0
_PENDING_UPDATE_FILE_NAME = "pending_update.json"


def launch_installer_update(
    installer_path: str | os.PathLike[str],
    *,
    parent_pid: int | None = None,
    target_version: str = "",
) -> None:
    """Run the downloaded setup .exe silently to upgrade in place.

    The installer closes the running KeyTune (``CloseApplications=yes``),
    replaces the files, and relaunches the app. Per-machine installs require
    elevation, so we re-launch the installer via ``runas`` in that case.
    """
    if not can_self_update():
        raise UpdateError(unsupported_install_message())

    installer_file = Path(installer_path).resolve()
    if not installer_file.exists():
        raise UpdateError(_("Não foi possível encontrar o arquivo baixado."))

    # Copy out of the temp download dir so it isn't cleaned while the installer runs.
    runner_directory = Path(tempfile.mkdtemp(prefix="keytune-setup-runner-"))
    runner_installer = runner_directory / installer_file.name
    shutil.copy2(installer_file, runner_installer)

    install_info = read_install_info()
    needs_elevation = install_info is not None and install_info.mode == "machine"

    record_pending_update(target_version)
    try:
        if needs_elevation:
            _launch_elevated(runner_installer)
        else:
            process = subprocess.Popen(
                [str(runner_installer), *_SILENT_INSTALL_FLAGS],
                cwd=str(runner_directory),
                close_fds=True,
            )
            _ensure_installer_did_not_fail_at_once(process)
        _logger.info("Installer update launched (elevated=%s): %s", needs_elevation, runner_installer)
    except OSError as exc:
        _logger.error("Failed to launch installer update: %s", exc)
        clear_pending_update()
        raise UpdateError(_("Não foi possível abrir o instalador da atualização.")) from exc


@dataclass(frozen=True)
class PendingUpdate:
    target_version: str
    current_version: str


def _pending_update_path() -> Path:
    from ..session import get_app_storage_dir

    return Path(get_app_storage_dir()) / _PENDING_UPDATE_FILE_NAME


def record_pending_update(target_version: str) -> None:
    """Anota que uma atualização foi entregue ao instalador.

    No próximo início, ``take_failed_update`` compara com a versão em execução
    para saber se o instalador concluiu o trabalho.
    """
    try:
        _pending_update_path().write_text(
            json.dumps({"target_version": normalize_version(target_version), "from_version": normalize_version(APP_VERSION)}),
            encoding="utf-8",
        )
    except OSError as exc:
        _logger.warning("Could not record the pending update marker: %s", exc)


def clear_pending_update() -> None:
    try:
        _pending_update_path().unlink()
    except OSError:
        pass


def take_failed_update() -> PendingUpdate | None:
    """Lê e apaga a anotação; devolve os dados só se a atualização não se completou."""
    path = _pending_update_path()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    clear_pending_update()

    target_version = normalize_version(str(data.get("target_version") or "")) if isinstance(data, dict) else ""
    current_version = normalize_version(APP_VERSION)
    if not target_version or not is_newer_version(target_version, current_version):
        _logger.info("Previous update completed (now on %s)", current_version)
        return None
    _logger.warning(
        "The previous update to %s did not complete; still running %s. See the Inno Setup log "
        "('Setup Log *.txt') in the temporary folder.",
        target_version,
        current_version,
    )
    return PendingUpdate(target_version=target_version, current_version=current_version)


def _ensure_installer_did_not_fail_at_once(process: subprocess.Popen) -> None:
    """Falha cedo se o instalador morrer logo ao abrir (bloqueio, erro de início).

    Sem isso o KeyTune fecharia para atualizar e nada o reabriria. Um código 0
    é normal (o setup pode reabrir a si mesmo elevado); só código de erro conta.
    """
    try:
        return_code = process.wait(timeout=_INSTALLER_STARTUP_CHECK_SECONDS)
    except subprocess.TimeoutExpired:
        return
    if return_code != 0:
        raise OSError(f"Installer exited immediately with code {return_code}")


def _launch_elevated(installer: Path) -> None:
    import ctypes

    parameters = " ".join(_SILENT_INSTALL_FLAGS)
    # SW_SHOWNORMAL = 1. ShellExecuteW returns > 32 on success.
    result = ctypes.windll.shell32.ShellExecuteW(
        None, "runas", str(installer), parameters, str(installer.parent), 1
    )
    if int(result) <= 32:
        raise OSError(f"ShellExecuteW failed with code {result}")


def normalize_version(value: str) -> str:
    """``v2.6.0`` -> ``2.6.0``; ``v2.7.0-alpha.3`` -> ``2.7.0-alpha.3``."""
    return channels.normalize_version(value)


def is_newer_version(candidate: str, current: str) -> bool:
    """Compara como o SemVer: ``2.7.0-alpha.3`` < ``2.7.0`` < ``2.7.1-alpha.1``."""
    return channels.is_newer_version(candidate, current)


def format_byte_count(byte_count: int) -> str:
    size = max(0, int(byte_count or 0))
    units = ["B", "KB", "MB", "GB", "TB"]
    numeric_size = float(size)
    for unit in units:
        if numeric_size < 1024 or unit == units[-1]:
            if unit == "B":
                return f"{int(numeric_size)} {unit}"
            return f"{numeric_size:.1f} {unit}".replace(".", ",")
        numeric_size /= 1024.0
    return f"{size} B"


def release_notes_to_plain_text(release_notes: str) -> str:
    text = str(release_notes or "").strip()
    if not text:
        return ""

    text = re.sub(r"(?m)^[ \t]{0,3}#{1,6}[ \t]*", "", text)
    text = re.sub(r"(?m)^\s*>\s?", "", text)
    text = re.sub(r"(?m)^\s*```.*$", "", text)
    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r"\1 (\2)", text)
    text = re.sub(r"`([^`\r\n]+)`", r"\1", text)
    text = re.sub(r"(\*\*|__)(.+?)\1", r"\2", text)
    text = re.sub(r"(?<!\w)([*_])(.+?)\1", r"\2", text)
    text = re.sub(r"(?m)^\[(\d+(?:\.\d+)*)\]", r"\1", text)
    return "\n".join(line.rstrip() for line in text.splitlines()).strip()


def _in_portable_mode() -> bool:
    from ..portable import is_portable

    return is_portable()


def _preferred_archive_name() -> str:
    if _in_portable_mode():
        return WINDOWS_PORTABLE_ARCHIVE_NAME
    return WINDOWS_SETUP_EXECUTABLE_NAME


def _preferred_checksum_name() -> str:
    if _in_portable_mode():
        return WINDOWS_PORTABLE_CHECKSUM_NAME
    return WINDOWS_SETUP_CHECKSUM_NAME


def _select_archive_asset(assets: list[dict]) -> dict | None:
    preferred_name = _preferred_archive_name().casefold()
    for asset in assets:
        name = str(asset.get("name") or "").casefold()
        if name == preferred_name:
            return asset

    # Sem o zip portátil não cai no instalador: rodá-lo gravaria no Windows.
    if _in_portable_mode():
        return None

    for asset in assets:
        name = str(asset.get("name") or "").casefold()
        if name.endswith("setup.exe"):
            return asset

    return None


def _select_checksum_asset(assets: list[dict]) -> dict | None:
    preferred_name = _preferred_checksum_name().casefold()
    for asset in assets:
        name = str(asset.get("name") or "").casefold()
        if name == preferred_name:
            return asset

    if _in_portable_mode():
        return None

    excluded = WINDOWS_PORTABLE_CHECKSUM_NAME.casefold()
    for asset in assets:
        name = str(asset.get("name") or "").casefold()
        if name.endswith(".sha256") and name != excluded:
            return asset

    return None


def _fetch_json(url: str) -> dict:
    try:
        response_text = _download_text(url, accept_header="application/vnd.github+json")
        payload = json.loads(response_text)
    except error.URLError as exc:
        _logger.warning("Network error while fetching release info: %s", exc)
        raise UpdateError(_("Não foi possível verificar as atualizações.")) from exc
    except json.JSONDecodeError as exc:
        _logger.warning("Failed to parse release info response: %s", exc)
        raise UpdateError(_("Não foi possível verificar as atualizações.")) from exc

    if not isinstance(payload, dict):
        raise UpdateError(_("Não foi possível verificar as atualizações."))
    return payload


def _fetch_json_list(url: str) -> list[dict]:
    try:
        payload = json.loads(_download_text(url, accept_header="application/vnd.github+json"))
    except error.URLError as exc:
        _logger.warning("Network error while fetching release list: %s", exc)
        raise UpdateError(_("Não foi possível verificar as atualizações.")) from exc
    except json.JSONDecodeError as exc:
        _logger.warning("Failed to parse release list response: %s", exc)
        raise UpdateError(_("Não foi possível verificar as atualizações.")) from exc

    if not isinstance(payload, list):
        raise UpdateError(_("Não foi possível verificar as atualizações."))
    return [item for item in payload if isinstance(item, dict)]


def _download_expected_checksum(url: str) -> str:
    checksum_text = _download_text(url)
    match = re.search(r"\b[a-fA-F0-9]{64}\b", checksum_text)
    if not match:
        raise UpdateError(_("Não foi possível validar a integridade do arquivo."))
    return match.group(0)


def _download_text(url: str, *, accept_header: str = "text/plain") -> str:
    request_headers = _request_headers(accept_header)
    release_request = request.Request(url, headers=request_headers)
    try:
        with request.urlopen(release_request, timeout=UPDATE_HTTP_TIMEOUT_SECONDS) as response:
            return response.read().decode("utf-8")
    except error.HTTPError as exc:
        raise UpdateError(_("Não foi possível acessar as atualizações.")) from exc
    except error.URLError as exc:
        raise UpdateError(_("Não foi possível acessar as atualizações.")) from exc


def _download_file(url: str, target_path: Path, *, expected_size: int, progress_callback=None, cancel_event: Event | None = None):
    download_request = request.Request(url, headers=_request_headers("application/octet-stream"))
    downloaded_bytes = 0
    total_bytes = max(0, int(expected_size or 0))

    try:
        with request.urlopen(download_request, timeout=UPDATE_HTTP_TIMEOUT_SECONDS) as response:
            content_length = _safe_int(response.headers.get("Content-Length"))
            if content_length > 0:
                total_bytes = content_length

            if progress_callback is not None:
                progress_callback(0, total_bytes, _("Baixando atualização..."))

            with open(target_path, "wb") as target_file:
                while True:
                    if cancel_event is not None and cancel_event.is_set():
                        raise UpdateCancelledError("Download cancelado pelo usuário.")

                    chunk = response.read(UPDATE_DOWNLOAD_CHUNK_SIZE)
                    if not chunk:
                        break

                    target_file.write(chunk)
                    downloaded_bytes += len(chunk)
                    if progress_callback is not None:
                        progress_callback(downloaded_bytes, total_bytes, _("Baixando atualização..."))
    except error.HTTPError as exc:
        raise UpdateError(_("Não foi possível baixar a atualização.")) from exc
    except error.URLError as exc:
        raise UpdateError(_("Não foi possível baixar a atualização.")) from exc
    finally:
        if cancel_event is not None and cancel_event.is_set() and target_path.exists():
            try:
                target_path.unlink()
            except OSError:
                pass

    return downloaded_bytes, total_bytes


def _calculate_sha256(file_path: Path) -> str:
    digest = hashlib.sha256()
    with open(file_path, "rb") as source_file:
        while True:
            chunk = source_file.read(UPDATE_DOWNLOAD_CHUNK_SIZE)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def _request_headers(accept_header: str) -> dict[str, str]:
    return {
        "Accept": accept_header,
        "User-Agent": f"KeyTune/{APP_VERSION}",
    }


def _configured_update_repository() -> tuple[str, str]:
    repository_owner = str(os.environ.get(UPDATE_REPOSITORY_OWNER_ENV) or GITHUB_REPOSITORY_OWNER).strip()
    repository_name = str(os.environ.get(UPDATE_REPOSITORY_NAME_ENV) or GITHUB_REPOSITORY_NAME).strip()

    if not repository_owner or not repository_name:
        raise UpdateError(_("Não foi possível verificar as atualizações."))

    return repository_owner, repository_name


def _safe_int(value) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return 0
