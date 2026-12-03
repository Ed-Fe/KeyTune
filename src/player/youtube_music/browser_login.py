"""Login do YouTube pelo navegador do KeyTune, em duas fases.

No Windows, o ``--cookies-from-browser`` do yt-dlp não abre os cookies do Chrome,
do Brave e do Edge (criptografia *app-bound*). Aqui o próprio navegador entrega os
cookies, sem extensão e sem Playwright:

1. **Login, sem porta de depuração.** O KeyTune abre o Chrome, o Brave ou o Edge
   instalado num perfil temporário, em music.youtube.com. A pessoa entra na conta e
   fecha a janela. Nada fica escutando enquanto ela digita a senha.
2. **Leitura, headless.** O KeyTune reabre o mesmo perfil sem janela
   (``--headless=new``), com ``--remote-debugging-port`` numa porta livre e em
   ``about:blank``, lê os cookies com ``Storage.getCookies`` (CDP) e fecha com
   ``Browser.close``. Só os cookies do YouTube vão para o arquivo, e só se a sessão
   tiver ``LOGIN_INFO`` e ``SAPISID``.

O perfil é apagado no fim, mesmo depois de erro, com novas tentativas porque o
Windows pode segurar os arquivos por um instante. Sobras de logins interrompidos são
limpas ao abrir o KeyTune e antes de cada login. Como o perfil some, nenhum navegador
volta a usar essa sessão, e os cookies guardados não são trocados por uso.

Nada aqui registra valores de cookie.
"""
import glob
import logging
import os
import shutil
import socket
import stat
import subprocess
import tempfile
import threading
import time

from . import cdp
from .auth import (
    _LOGIN_INFO_COOKIE_NAME,
    _NETSCAPE_HTTP_ONLY_PREFIX,
    _SAPISID_COOKIE_NAMES,
    _normalize_netscape_cookie_text,
    harden_sensitive_file_permissions,
)
from ..i18n import _

_logger = logging.getLogger(__name__)

# Quanto o KeyTune espera a pessoa entrar na conta e fechar a janela.
LOGIN_TIMEOUT_SECONDS = 600
# Tempo para o navegador headless subir e entregar os cookies.
_HEADLESS_READ_TIMEOUT_SECONDS = 30
# Um navegador que "fecha" antes disso não abriu de verdade: costuma ser o Edge
# entregando a janela a uma instância que já estava rodando.
_EARLY_EXIT_SECONDS = 3.0
_PROFILE_REMOVE_ATTEMPTS = 10
_PROFILE_REMOVE_DELAY_SECONDS = 0.5

_LOGIN_PROFILE_PREFIX = "ytmusic_login_"
_LOGIN_URL = "https://music.youtube.com/"

# Navegadores que o KeyTune pode abrir para o login (Chromium). Chrome e Brave vêm
# primeiro: o Edge, com a Inicialização rápida, às vezes ignora o perfil separado e
# entrega a janela à sessão que já está aberta. Caminhos com variáveis do Windows.
_LOGIN_BROWSERS: tuple[tuple[str, str, tuple[str, ...]], ...] = (
    ("Google Chrome", "chrome", (
        r"%ProgramFiles%\Google\Chrome\Application\chrome.exe",
        r"%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe",
        r"%LocalAppData%\Google\Chrome\Application\chrome.exe",
    )),
    ("Brave", "brave", (
        r"%ProgramFiles%\BraveSoftware\Brave-Browser\Application\brave.exe",
        r"%ProgramFiles(x86)%\BraveSoftware\Brave-Browser\Application\brave.exe",
        r"%LocalAppData%\BraveSoftware\Brave-Browser\Application\brave.exe",
    )),
    ("Microsoft Edge", "msedge", (
        r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe",
        r"%ProgramFiles%\Microsoft\Edge\Application\msedge.exe",
    )),
)

# Opções comuns às duas fases: instância isolada, sem sincronizar nem chamar a rede
# por conta própria.
_COMMON_BROWSER_ARGS = (
    "--no-first-run",
    "--no-default-browser-check",
    "--no-service-autorun",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-features=Translate,MediaRouter",
)

_active_profiles_lock = threading.Lock()
_active_profile_dirs: set[str] = set()


class BrowserLoginCancelledError(RuntimeError):
    """A pessoa fechou a janela do navegador sem entrar na conta."""

    def __init__(self, message=None):
        if message is None:
            message = _(
                "A janela do navegador foi fechada antes de você entrar na conta do YouTube. "
                "A conexão foi cancelada."
            )
        super().__init__(message)


def find_login_browser():
    """O caminho do primeiro Chrome/Brave/Edge instalado e o seu nome. Levanta se não achar."""
    for label, which_name, paths in _LOGIN_BROWSERS:
        for raw_path in paths:
            expanded = os.path.expandvars(raw_path)
            if "%" not in expanded and os.path.isfile(expanded):
                return expanded, label
        found = shutil.which(which_name)
        if found:
            return found, label
    raise RuntimeError(
        _("Não encontrei o Chrome, o Brave nem o Edge instalados para abrir o login.")
    )


def _free_tcp_port() -> int:
    """Uma porta TCP livre no localhost (não 0, que deixa ``navigator.webdriver`` como true)."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as temp_socket:
        temp_socket.bind(("127.0.0.1", 0))
        return int(temp_socket.getsockname()[1])


def _launch_browser(args):
    return subprocess.Popen(
        args,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _wait_for_exit(process, timeout_seconds) -> bool:
    """Espera o processo terminar; devolve ``False`` se o tempo acabar."""
    try:
        process.wait(timeout=max(0.0, float(timeout_seconds)))
        return True
    except subprocess.TimeoutExpired:
        return False


def _stop_browser_process(process) -> None:
    if process is None or process.poll() is not None:
        return
    try:
        process.terminate()
        process.wait(timeout=10)
    except Exception:
        try:
            process.kill()
            process.wait(timeout=5)
        except Exception:
            pass


def _make_writable_and_retry(function, path, _exc_info):
    """``rmtree`` no Windows esbarra em arquivos só-leitura; tira o atributo e tenta de novo."""
    try:
        os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
        function(path)
    except OSError:
        pass


def _remove_profile_dir(profile_dir) -> bool:
    """Apaga o perfil, tentando de novo enquanto o Windows ainda segura algum arquivo."""
    for attempt in range(_PROFILE_REMOVE_ATTEMPTS):
        if not os.path.exists(profile_dir):
            return True
        try:
            shutil.rmtree(profile_dir, onexc=_make_writable_and_retry)
        except OSError:
            pass
        if not os.path.exists(profile_dir):
            return True
        if attempt + 1 < _PROFILE_REMOVE_ATTEMPTS:
            time.sleep(_PROFILE_REMOVE_DELAY_SECONDS)
    _logger.warning("Browser login profile could not be removed yet; it will be cleaned up later")
    return False


def cleanup_leftover_login_profiles() -> int:
    """Apaga perfis de logins interrompidos na pasta temporária. Devolve quantos apagou.

    Um perfil desses guarda uma sessão do Google; não pode ficar para trás. Os perfis
    de um login em andamento são preservados.
    """
    pattern = os.path.join(tempfile.gettempdir(), _LOGIN_PROFILE_PREFIX + "*")
    with _active_profiles_lock:
        active = set(_active_profile_dirs)
    removed = 0
    for leftover in glob.glob(pattern):
        if not os.path.isdir(leftover) or os.path.normcase(os.path.abspath(leftover)) in active:
            continue
        if _remove_profile_dir(leftover):
            removed += 1
    if removed:
        _logger.info("Removed %d leftover browser login profile(s)", removed)
    return removed


def cookies_to_netscape_text(cookies) -> str:
    """Converte a lista de cookies do CDP em texto Netscape bruto.

    O resultado passa depois por ``_normalize_netscape_cookie_text``, então o
    arquivo final fica no mesmo formato do caminho ``--cookies-from-browser``.
    """
    lines = ["# Netscape HTTP Cookie File"]
    for cookie in cookies or ():
        if not isinstance(cookie, dict):
            continue
        domain = str(cookie.get("domain") or "")
        name = str(cookie.get("name", "") or "")
        if not domain or not name:
            continue
        include_subdomains = "TRUE" if domain.startswith(".") else "FALSE"
        secure = "TRUE" if cookie.get("secure") else "FALSE"
        expiry = cookie.get("expires", 0)
        try:
            expiry = 0 if (expiry is None or float(expiry) < 0) else int(float(expiry))
        except (TypeError, ValueError):
            expiry = 0
        prefix = _NETSCAPE_HTTP_ONLY_PREFIX if cookie.get("httpOnly") else ""
        lines.append(
            prefix
            + "\t".join(
                [
                    domain,
                    include_subdomains,
                    str(cookie.get("path", "/") or "/"),
                    secure,
                    str(expiry),
                    name,
                    str(cookie.get("value", "") or ""),
                ]
            )
        )
    return "\n".join(lines) + "\n"


def _is_youtube_domain(domain) -> bool:
    normalized = str(domain or "").strip().lstrip(".").lower()
    return normalized == "youtube.com" or normalized.endswith(".youtube.com")


def _youtube_session_cookies(cookies):
    """Só os cookies do YouTube, e só se a sessão estiver conectada (LOGIN_INFO + SAPISID)."""
    candidate = [
        cookie
        for cookie in cookies or ()
        if isinstance(cookie, dict) and _is_youtube_domain(cookie.get("domain"))
    ]
    names = {str(cookie.get("name") or "") for cookie in candidate}
    if _LOGIN_INFO_COOKIE_NAME in names and names & set(_SAPISID_COOKIE_NAMES):
        return candidate
    return []


def _run_login_phase(browser_exe, browser_label, profile_dir, timeout_seconds):
    """Fase 1: janela visível, sem porta de depuração, até a pessoa fechá-la."""
    started = time.monotonic()
    process = _launch_browser(
        [
            browser_exe,
            f"--user-data-dir={profile_dir}",
            *_COMMON_BROWSER_ARGS,
            "--new-window",
            _LOGIN_URL,
        ]
    )
    try:
        if not _wait_for_exit(process, timeout_seconds):
            raise RuntimeError(
                _(
                    "O tempo para entrar na conta acabou e o KeyTune fechou o navegador. "
                    "Tente de novo e feche a janela do navegador quando terminar."
                )
            )
        if time.monotonic() - started < _EARLY_EXIT_SECONDS:
            raise RuntimeError(
                _(
                    "O {browser} fechou logo ao abrir, sem mostrar a janela do login. "
                    "Feche todas as janelas do {browser} e tente de novo."
                ).format(browser=browser_label)
            )
    finally:
        _stop_browser_process(process)


def _run_read_phase(browser_exe, browser_label, profile_dir):
    """Fase 2: reabre o perfil headless, com a porta de depuração, e lê os cookies."""
    port = _free_tcp_port()
    process = _launch_browser(
        [
            browser_exe,
            f"--user-data-dir={profile_dir}",
            *_COMMON_BROWSER_ARGS,
            "--headless=new",
            f"--remote-debugging-port={port}",
            "about:blank",
        ]
    )
    try:
        try:
            return cdp.read_youtube_cookies(
                port,
                timeout_seconds=_HEADLESS_READ_TIMEOUT_SECONDS,
                close_after=True,
            )
        except cdp.CDPError as exc:
            _logger.warning("Browser login: reading cookies over DevTools failed: %s", exc)
            raise RuntimeError(
                _("Não consegui ler os cookies do {browser} depois do login. Tente de novo.").format(
                    browser=browser_label
                )
            ) from exc
    finally:
        if not _wait_for_exit(process, 10):
            _stop_browser_process(process)


def export_cookies_via_browser_login(output_path: str, *, timeout_seconds: int = LOGIN_TIMEOUT_SECONDS) -> str:
    """Faz o login em duas fases e grava os cookies do YouTube em ``output_path``.

    Levanta :class:`BrowserLoginCancelledError` se a janela for fechada sem login e
    ``RuntimeError`` (com mensagem traduzida) nas outras falhas.
    """
    normalized_output_path = os.path.abspath(os.path.normpath(str(output_path or "").strip()))
    if not str(output_path or "").strip():
        raise RuntimeError(_("Caminho de saída inválido para o arquivo de cookies."))
    os.makedirs(os.path.dirname(normalized_output_path), exist_ok=True)

    browser_exe, browser_label = find_login_browser()
    cleanup_leftover_login_profiles()
    profile_dir = tempfile.mkdtemp(prefix=_LOGIN_PROFILE_PREFIX)
    profile_key = os.path.normcase(os.path.abspath(profile_dir))
    with _active_profiles_lock:
        _active_profile_dirs.add(profile_key)
    _logger.info("Browser login started (browser=%s)", browser_label)
    try:
        _run_login_phase(browser_exe, browser_label, profile_dir, timeout_seconds)
        cookies = _run_read_phase(browser_exe, browser_label, profile_dir)
        youtube_cookies = _youtube_session_cookies(cookies)
        if not youtube_cookies:
            raise BrowserLoginCancelledError()

        cookie_content = _normalize_netscape_cookie_text(cookies_to_netscape_text(youtube_cookies))
        if not cookie_content:
            raise RuntimeError(_("Nenhum cookie válido do YouTube foi encontrado após o login."))

        newline = "\r\n" if os.name == "nt" else "\n"
        cookie_content = cookie_content.replace("\r\n", "\n").replace("\r", "\n")
        with open(normalized_output_path, "w", encoding="utf-8", newline="") as cookie_file:
            cookie_file.write(cookie_content.replace("\n", newline))
        harden_sensitive_file_permissions(normalized_output_path)
        _logger.info("Browser login finished (cookies=%d)", len(youtube_cookies))
        return normalized_output_path
    finally:
        _remove_profile_dir(profile_dir)
        with _active_profiles_lock:
            _active_profile_dirs.discard(profile_key)
