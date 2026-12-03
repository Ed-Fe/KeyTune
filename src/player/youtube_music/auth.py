import glob
import hashlib
import json
import os
import re
import shutil
import socket
import stat
import subprocess
import tempfile
import time
from dataclasses import dataclass
from http.cookies import SimpleCookie

from player.session import APP_STORAGE_DIR
from . import cdp
from ..i18n import _


YTMUSIC_BROWSER_AUTH_FILE_NAME = "ytmusic_browser.json"
YTMUSIC_BROWSER_AUTH_COOKIE_FILE_NAME = "ytmusic_cookies.txt"
_REDACTED_VALUE = "[oculto]"
_NETSCAPE_HTTP_ONLY_PREFIX = "#HttpOnly_"
# Ordem de preferência: o ytmusicapi só lê o primeiro, mas os três carregam o mesmo valor.
_SAPISID_COOKIE_NAMES = ("__Secure-3PAPISID", "SAPISID", "__Secure-1PAPISID")
_LOGIN_INFO_COOKIE_NAME = "LOGIN_INFO"
# Cookies de sessão cuja presença ou falta vai para o log ao conectar (só os nomes).
_DIAGNOSTIC_COOKIE_NAMES = (
    *_SAPISID_COOKIE_NAMES,
    _LOGIN_INFO_COOKIE_NAME,
    "SID",
    "HSID",
    "SSID",
    "APISID",
    "__Secure-1PSID",
    "__Secure-3PSID",
    "__Secure-1PSIDTS",
    "__Secure-3PSIDTS",
)

# Pares (nome_yt_dlp, rótulo exibido) para navegadores suportados nativamente
# pelo yt-dlp via --cookies-from-browser. A ordem determina a sequência na ListBox.
# Sentinela: em vez de só ler um navegador instalado, o KeyTune abre o Edge, o
# Chrome ou o Brave num perfil temporário para a pessoa logar uma vez, depois reabre
# esse perfil headless e lê os cookies pelo DevTools (CDP). Resolve Chrome/Brave/Edge
# no Windows, onde o --cookies-from-browser falha pela criptografia app-bound, e sem
# depender do Playwright (que não vem no app instalado).
KEYTUNE_BROWSER_LOGIN = "__keytune_browser_login__"

SUPPORTED_BROWSERS: tuple[tuple[str, str], ...] = (
    (KEYTUNE_BROWSER_LOGIN, _("Entrar pelo navegador do KeyTune (recomendado)")),
    ("firefox", _("Firefox")),
    ("edge", _("Microsoft Edge (pode falhar no Windows)")),
    ("chrome", _("Google Chrome (pode falhar no Windows)")),
    ("brave", _("Brave (pode falhar no Windows)")),
    ("opera", _("Opera")),
)


@dataclass(slots=True)
class YouTubeMusicPlaybackAuth:
    cookie_header: str = ""
    user_agent: str = ""
    cookie_file_path: str = ""
    # Qual das contas Google da sessão o KeyTune usa (o X-Goog-AuthUser salvo).
    account_index: int = 0

    @property
    def yt_dlp_http_headers(self):
        headers = {}
        if self.user_agent:
            headers["User-Agent"] = self.user_agent
        return headers

    @property
    def playback_http_headers(self):
        headers = {}
        if self.cookie_header:
            headers["Cookie"] = self.cookie_header
        if self.user_agent:
            headers["User-Agent"] = self.user_agent
        return headers


def sanitize_sensitive_text(raw_text, *, max_length=400):
    message = str(raw_text or "").strip()
    if not message:
        return ""

    sanitized_message = re.sub(r"(?i)(cookie\s*:)\s*[^\r\n]+", rf"\1 {_REDACTED_VALUE}", message)
    sanitized_message = re.sub(
        r"(?i)(set-cookie\s*:)\s*[^\r\n]+",
        rf"\1 {_REDACTED_VALUE}",
        sanitized_message,
    )
    sanitized_message = re.sub(
        r"(?i)(authorization\s*:)\s*[^\r\n]+",
        rf"\1 {_REDACTED_VALUE}",
        sanitized_message,
    )
    sanitized_message = re.sub(
        r"(?i)(\b(?:Bearer|SAPISIDHASH)\s+)[A-Za-z0-9._\-:+/=]+",
        rf"\1{_REDACTED_VALUE}",
        sanitized_message,
    )
    sanitized_message = re.sub(
        r"(?i)(\b(?:__Secure-3PAPISID|__Secure-1PAPISID|SAPISID|APISID|SID|HSID|SSID|LOGIN_INFO)\s*=)\s*[^;\s,]+",
        rf"\1{_REDACTED_VALUE}",
        sanitized_message,
    )
    sanitized_message = re.sub(
        r"(?i)([?&](?:token|po_token|sig|signature|lsig|spc|x-goog-visitor-id)=)[^&\s]+",
        rf"\1{_REDACTED_VALUE}",
        sanitized_message,
    )

    if len(sanitized_message) > max_length:
        return sanitized_message[:max_length].rstrip() + "..."
    return sanitized_message


def harden_sensitive_file_permissions(file_path):
    normalized_file_path = os.path.abspath(os.path.normpath(str(file_path or "").strip()))
    if not normalized_file_path or not os.path.isfile(normalized_file_path):
        return False

    try:
        if os.name == "nt":
            os.chmod(normalized_file_path, stat.S_IREAD | stat.S_IWRITE)
        else:
            os.chmod(normalized_file_path, stat.S_IRUSR | stat.S_IWUSR)
    except OSError:
        return False

    return True


def get_browser_auth_file_path():
    return os.path.join(_get_storage_dir(), YTMUSIC_BROWSER_AUTH_FILE_NAME)


def get_browser_auth_cookie_file_path():
    return os.path.join(_get_storage_dir(), YTMUSIC_BROWSER_AUTH_COOKIE_FILE_NAME)


def _get_storage_dir():
    from ..portable import is_portable, portable_data_dir

    if is_portable():
        return portable_data_dir()

    if os.name == "nt":
        base_dir = os.environ.get("APPDATA") or os.path.expanduser("~")
    else:
        base_dir = os.environ.get("XDG_CONFIG_HOME") or os.path.join(os.path.expanduser("~"), ".config")

    storage_dir = os.path.join(base_dir, APP_STORAGE_DIR)
    os.makedirs(storage_dir, exist_ok=True)
    return storage_dir


def export_cookies_from_browser(browser_name: str, output_path: str) -> str:
    """Exporta cookies do YouTube Music diretamente do perfil do navegador instalado.

    Usa ``yt-dlp --cookies-from-browser <browser_name>`` para acessar o banco de
    cookies do sistema sem necessidade de extensão de navegador.  O arquivo
    Netscape gerado é salvo em *output_path* com permissões restritas.

    Args:
        browser_name: Identificador do navegador para o yt-dlp
                      (edge, chrome, brave, firefox, opera).
        output_path:  Caminho absoluto onde o arquivo de cookies será gravado.

    Returns:
        O caminho normalizado do arquivo gerado (*output_path*).

    Raises:
        RuntimeError: Se o yt-dlp não estiver disponível, se o navegador não
                      for reconhecido, ou se a exportação falhar.
    """
    from .yt_dlp_runtime import find_yt_dlp_executable_path  # importação local para evitar ciclo

    _supported_names = {name for name, _label in SUPPORTED_BROWSERS if name != KEYTUNE_BROWSER_LOGIN}
    normalized_browser = str(browser_name or "").strip().lower()
    if normalized_browser not in _supported_names:
        raise RuntimeError(
            _("Navegador não reconhecido: {browser}. Escolha um da lista ou use a importação manual.").format(
                browser=browser_name
            )
        )

    yt_dlp_path = find_yt_dlp_executable_path()
    if yt_dlp_path is None:
        raise RuntimeError(
            _("O yt-dlp não foi encontrado. Verifique se as dependências do YouTube Music estão instaladas.")
        )

    normalized_output_path = os.path.abspath(os.path.normpath(str(output_path or "").strip()))
    if not normalized_output_path:
        raise RuntimeError(_("Caminho de saída inválido para o arquivo de cookies."))

    os.makedirs(os.path.dirname(normalized_output_path), exist_ok=True)

    # O yt-dlp exige que o caminho de saída ainda não exista. Ele também
    # exporta cookies de todos os sites, então o arquivo bruto nunca deve ser
    # movido para o armazenamento definitivo do KeyTune.
    with tempfile.TemporaryDirectory(
        prefix="ytmusic_cookie_export_",
        dir=os.path.dirname(normalized_output_path),
    ) as temp_dir:
        temporary_cookie_path = os.path.join(temp_dir, "cookies.txt")
        try:
            result = subprocess.run(
                [
                    str(yt_dlp_path),
                    "--ignore-config",
                    "--cookies-from-browser", normalized_browser,
                    "--cookies", temporary_cookie_path,
                    "--skip-download",
                    "--quiet",
                    "--no-warnings",
                    "https://music.youtube.com",
                ],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=60,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )

            if result.returncode != 0:
                error_detail = str(result.stderr or result.stdout or "").strip()
                normalized_error = error_detail.casefold()
                if any(
                    marker in normalized_error
                    for marker in ("database is locked", "permission denied", "could not copy")
                ):
                    raise RuntimeError(
                        _("Feche o {browser} completamente e tente exportar novamente.").format(
                            browser=browser_name
                        )
                    )
                if any(marker in normalized_error for marker in ("decrypt", "dpapi", "app-bound")):
                    raise RuntimeError(
                        _(
                            "O Windows não permitiu descriptografar os cookies do {browser}. "
                            "Tente usar o Firefox ou a importação manual."
                        ).format(browser=browser_name)
                    )
                raise RuntimeError(
                    _("Não foi possível exportar cookies do {browser}.").format(browser=browser_name)
                    + (f"\n\n{error_detail[:300]}" if error_detail else "")
                )

            if not os.path.isfile(temporary_cookie_path) or os.path.getsize(temporary_cookie_path) == 0:
                raise RuntimeError(
                    _(
                        "O yt-dlp não gerou o arquivo de cookies esperado para {browser}. "
                        "Verifique se você está logado em music.youtube.com nesse navegador."
                    ).format(browser=browser_name)
                )

            raw_cookie_content = read_auth_file_text(temporary_cookie_path)
            filtered_cookie_content = _normalize_netscape_cookie_text(raw_cookie_content)
            if not filtered_cookie_content:
                raise RuntimeError(
                    _(
                        "Nenhum cookie válido do YouTube foi encontrado no {browser}. "
                        "Verifique se você está logado em music.youtube.com."
                    ).format(browser=browser_name)
                )

            newline = "\r\n" if os.name == "nt" else "\n"
            filtered_cookie_content = filtered_cookie_content.replace("\r\n", "\n").replace("\r", "\n")
            with open(temporary_cookie_path, "w", encoding="utf-8", newline="") as cookie_file:
                cookie_file.write(filtered_cookie_content.replace("\n", newline))
            harden_sensitive_file_permissions(temporary_cookie_path)

            os.replace(temporary_cookie_path, normalized_output_path)
            harden_sensitive_file_permissions(normalized_output_path)
            return normalized_output_path

        except subprocess.TimeoutExpired as exc:
            raise RuntimeError(
                _("A exportação de cookies do {browser} demorou demais e foi cancelada.").format(
                    browser=browser_name
                )
            ) from exc
        except RuntimeError:
            raise
        except Exception as exc:
            raise RuntimeError(
                _("Erro inesperado ao exportar cookies do {browser}: {detail}").format(
                    browser=browser_name, detail=str(exc)
                )
            ) from exc


def _cookies_to_netscape_text(cookies) -> str:
    """Converte a lista de cookies do Playwright em texto Netscape bruto.

    O resultado passa depois por ``_normalize_netscape_cookie_text``, então o
    arquivo final fica idêntico ao do caminho ``--cookies-from-browser``.
    """
    lines = ["# Netscape HTTP Cookie File"]
    for cookie in cookies or ():
        domain = str((cookie.get("domain") if isinstance(cookie, dict) else "") or "")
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


_LOGIN_PROFILE_PREFIX = "ytmusic_login_"

# Navegadores que o KeyTune pode abrir para o login (Chromium: Chrome, Brave, Edge).
# Chrome e Brave vêm primeiro de propósito: o Edge, com a Inicialização rápida e os
# processos em segundo plano (msedgewebview2), costuma ignorar o perfil separado e
# reaproveitar a sessão já aberta — aí a janela logada não é a que tem a porta de
# depuração. O Edge fica por último, só para quem não tem Chrome nem Brave.
# Os caminhos usam variáveis de ambiente do Windows.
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


def _find_login_browser():
    """O caminho do primeiro Edge/Chrome/Brave instalado e o seu rótulo. Levanta se não achar."""
    for label, which_name, paths in _LOGIN_BROWSERS:
        for raw_path in paths:
            expanded = os.path.expandvars(raw_path)
            if os.path.isfile(expanded):
                return expanded, label
        found = shutil.which(which_name)
        if found:
            return found, label
    raise RuntimeError(
        _("Não encontrei o Edge, o Chrome nem o Brave instalados para abrir o login.")
    )


def _free_tcp_port() -> int:
    """Uma porta TCP livre no localhost (não usamos 0, que deixa navigator.webdriver como true)."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as temp_socket:
        temp_socket.bind(("127.0.0.1", 0))
        return int(temp_socket.getsockname()[1])


def _terminate_browser_process(process) -> None:
    if process is None:
        return
    try:
        process.terminate()
        process.wait(timeout=10)
    except Exception:
        try:
            process.kill()
        except Exception:
            pass


def _cleanup_leftover_login_profiles() -> None:
    """Apaga perfis de logins interrompidos que ficaram na pasta temporária."""
    pattern = os.path.join(tempfile.gettempdir(), _LOGIN_PROFILE_PREFIX + "*")
    for leftover in glob.glob(pattern):
        if os.path.isdir(leftover):
            shutil.rmtree(leftover, ignore_errors=True)


def export_cookies_via_browser_login(output_path: str, *, timeout_seconds: int = 300) -> str:
    """Captura os cookies do YouTube Music abrindo o navegador instalado, sem Playwright.

    Numa **única** janela visível, num perfil **temporário** (apagado no fim, mesmo em
    caso de erro): abre o Edge/Chrome/Brave em music.youtube.com já com a porta de
    depuração (``--remote-debugging-port``) e, enquanto a pessoa entra na conta, lê os
    cookies pelo DevTools (CDP ``Storage.getCookies``) de tempos em tempos. Assim que o
    ``LOGIN_INFO`` e o ``SAPISID`` aparecem (a sessão realmente conectada), fecha o
    navegador com ``Browser.close`` e grava o arquivo. A pessoa não precisa fechar a
    janela — o KeyTune detecta o login sozinho.

    O navegador descriptografa os próprios cookies, então funciona no Chrome/Brave/Edge do
    Windows, onde o ``--cookies-from-browser`` falha pela criptografia app-bound. Só aceita
    cookies do YouTube.
    """
    normalized_output_path = os.path.abspath(os.path.normpath(str(output_path or "").strip()))
    if not normalized_output_path:
        raise RuntimeError(_("Caminho de saída inválido para o arquivo de cookies."))
    os.makedirs(os.path.dirname(normalized_output_path), exist_ok=True)

    browser_exe, browser_label = _find_login_browser()
    _cleanup_leftover_login_profiles()
    profile_dir = tempfile.mkdtemp(prefix=_LOGIN_PROFILE_PREFIX)
    harden_sensitive_file_permissions(profile_dir)
    port = _free_tcp_port()
    # Perfil separado (--user-data-dir) para abrir uma instância nova, independente do
    # navegador que a pessoa já tenha aberto, e com a porta de depuração desde o começo.
    browser_args = [
        browser_exe,
        f"--user-data-dir={profile_dir}",
        "--no-first-run",
        "--no-default-browser-check",
        "--no-service-autorun",
        "--disable-sync",
        "--disable-background-networking",
        "--disable-features=Translate,MediaRouter",
        "--new-window",
        f"--remote-debugging-port={port}",
        "https://music.youtube.com/",
    ]

    process = subprocess.Popen(browser_args)
    connected_once = False
    youtube_cookies: list = []
    try:
        deadline = time.monotonic() + max(20, int(timeout_seconds))
        while time.monotonic() < deadline:
            if process.poll() is not None:
                break  # a pessoa fechou a janela
            try:
                cdp_cookies = cdp.read_youtube_cookies(port, timeout_seconds=6, close_after=False)
                connected_once = True
            except cdp.CDPError:
                time.sleep(1)
                continue

            candidate = [cookie for cookie in cdp_cookies if _cookie_entry_matches_music_youtube(cookie)]
            cookie_names = {str(cookie.get("name") or "") for cookie in candidate}
            if _LOGIN_INFO_COOKIE_NAME in cookie_names and (cookie_names & set(_SAPISID_COOKIE_NAMES)):
                youtube_cookies = candidate
                break
            time.sleep(2)

        try:
            cdp.close_browser(port, timeout_seconds=5)
        except Exception:
            pass
        _terminate_browser_process(process)

        if not youtube_cookies:
            if not connected_once:
                raise RuntimeError(
                    _(
                        "Não consegui abrir a porta de depuração do {browser}. Feche todas as "
                        "janelas do {browser} e tente de novo."
                    ).format(browser=browser_label)
                )
            raise RuntimeError(
                _(
                    "O login não trouxe os cookies de sessão do YouTube (LOGIN_INFO e SAPISID). "
                    "Entre na sua conta em music.youtube.com e espere a página carregar."
                )
            )

        filtered_cookie_content = _normalize_netscape_cookie_text(_cookies_to_netscape_text(youtube_cookies))
        if not filtered_cookie_content:
            raise RuntimeError(
                _("Nenhum cookie válido do YouTube foi encontrado após o login.")
            )

        newline = "\r\n" if os.name == "nt" else "\n"
        filtered_cookie_content = filtered_cookie_content.replace("\r\n", "\n").replace("\r", "\n")
        with open(normalized_output_path, "w", encoding="utf-8", newline="") as cookie_file:
            cookie_file.write(filtered_cookie_content.replace("\n", newline))
        harden_sensitive_file_permissions(normalized_output_path)
        return normalized_output_path
    finally:
        _terminate_browser_process(process)
        shutil.rmtree(profile_dir, ignore_errors=True)


def read_auth_file_text(file_path):
    for encoding in ("utf-8-sig", "utf-8", "cp1252", "latin-1"):
        try:
            with open(file_path, "r", encoding=encoding) as auth_file:
                return auth_file.read()
        except UnicodeDecodeError:
            continue

    raise RuntimeError(_("Não foi possível ler o arquivo de autenticação selecionado."))


def prepare_browser_auth_input(raw_input, *, source_name="entrada"):
    normalized_input = str(raw_input or "").strip()
    if not normalized_input:
        return ""

    json_payload = _try_parse_json(normalized_input)
    if json_payload is not None:
        browser_headers = _extract_browser_auth_headers(json_payload)
        if browser_headers:
            return _headers_dict_to_raw(browser_headers)

        cookie_header = _cookie_header_from_json_payload(json_payload)
        if cookie_header:
            return _build_headers_raw_from_cookie(cookie_header)

        raise RuntimeError(
            _("O {source} não contém um browser.json válido nem um export JSON de cookies compatível.").format(source=source_name)
        )

    cookie_header = _cookie_header_from_netscape_text(normalized_input)
    if cookie_header:
        return _build_headers_raw_from_cookie(cookie_header)

    browser_headers = _extract_browser_auth_headers(_headers_from_raw_text(normalized_input))
    if browser_headers:
        return _headers_dict_to_raw(browser_headers)

    if _looks_like_bare_cookie_header(normalized_input):
        return _build_headers_raw_from_cookie(" ".join(normalized_input.split()))

    return normalized_input


def write_browser_auth_cookie_file(raw_input, file_path, *, source_name="entrada", fallback_headers_raw=""):
    cookie_file_content = build_browser_auth_cookie_file_content(raw_input, source_name=source_name)
    if not cookie_file_content and fallback_headers_raw:
        cookie_file_content = build_browser_auth_cookie_file_content(fallback_headers_raw, source_name=source_name)

    normalized_file_path = os.path.abspath(os.path.normpath(str(file_path or "").strip()))
    if not normalized_file_path:
        return ""

    if not cookie_file_content:
        try:
            os.remove(normalized_file_path)
        except FileNotFoundError:
            pass
        return ""

    os.makedirs(os.path.dirname(normalized_file_path), exist_ok=True)
    newline = "\r\n" if os.name == "nt" else "\n"
    normalized_content = cookie_file_content.replace("\r\n", "\n").replace("\r", "\n")
    normalized_content = normalized_content.replace("\n", newline)
    with open(normalized_file_path, "w", encoding="utf-8", newline="") as cookie_file:
        cookie_file.write(normalized_content)

    harden_sensitive_file_permissions(normalized_file_path)

    return normalized_file_path


def create_temporary_browser_auth_cookie_file(cookie_header):
    cookie_file_content = _netscape_cookie_file_from_cookie_header(cookie_header)
    if not cookie_file_content:
        return ""

    newline = "\r\n" if os.name == "nt" else "\n"
    normalized_content = cookie_file_content.replace("\r\n", "\n").replace("\r", "\n")
    normalized_content = normalized_content.replace("\n", newline)

    with tempfile.NamedTemporaryFile(
        mode="w",
        encoding="utf-8",
        newline="",
        prefix="ytmusic_cookies_",
        suffix=".txt",
        delete=False,
    ) as temp_cookie_file:
        temp_cookie_file.write(normalized_content)
        temp_cookie_file_path = temp_cookie_file.name

    harden_sensitive_file_permissions(temp_cookie_file_path)
    return temp_cookie_file_path


def build_browser_auth_cookie_file_content(raw_input, *, source_name="entrada"):
    normalized_input = str(raw_input or "").strip()
    if not normalized_input:
        return ""

    json_payload = _try_parse_json(normalized_input)
    if json_payload is not None:
        cookie_entries = _cookie_entries_from_json_payload(json_payload)
        if cookie_entries:
            return _netscape_cookie_file_from_entries(cookie_entries)

        browser_headers = _extract_browser_auth_headers(json_payload)
        if browser_headers:
            return _netscape_cookie_file_from_cookie_header(_get_header_value(browser_headers, "cookie"))

        return ""

    normalized_netscape_text = _normalize_netscape_cookie_text(normalized_input)
    if normalized_netscape_text:
        return normalized_netscape_text

    headers = _headers_from_raw_text(normalized_input)
    cookie_header = _get_header_value(headers, "cookie")
    if cookie_header:
        return _netscape_cookie_file_from_cookie_header(cookie_header)

    return ""


def load_saved_playback_auth(auth_file_path=None, *, cookie_file_path=None, persist_cookie_file=False):
    normalized_auth_file_path = os.path.abspath(
        os.path.normpath(str(auth_file_path or get_browser_auth_file_path()).strip())
    )
    if not normalized_auth_file_path or not os.path.isfile(normalized_auth_file_path):
        return YouTubeMusicPlaybackAuth()

    raw_auth_text = read_auth_file_text(normalized_auth_file_path)
    json_payload = _try_parse_json(raw_auth_text)
    if json_payload is not None:
        headers = _extract_browser_auth_headers(json_payload) or {}
    else:
        headers = _headers_from_raw_text(raw_auth_text)

    cookie_header = _get_header_value(headers, "cookie")
    user_agent = _get_header_value(headers, "user-agent")

    should_persist_cookie_file = cookie_file_path is not None or bool(persist_cookie_file)
    normalized_cookie_file_path = ""
    if should_persist_cookie_file:
        normalized_cookie_file_path = os.path.abspath(
            os.path.normpath(str(cookie_file_path or get_browser_auth_cookie_file_path()).strip())
        )

    saved_cookie_file_path = ""
    if cookie_header and normalized_cookie_file_path:
        if _is_valid_browser_auth_cookie_file(normalized_cookie_file_path):
            saved_cookie_file_path = normalized_cookie_file_path
        else:
            saved_cookie_file_path = write_browser_auth_cookie_file(
                raw_auth_text,
                normalized_cookie_file_path,
                source_name=os.path.basename(normalized_auth_file_path),
                fallback_headers_raw=_headers_dict_to_raw(headers),
            )

    return YouTubeMusicPlaybackAuth(
        cookie_header=cookie_header,
        user_agent=user_agent,
        cookie_file_path=saved_cookie_file_path,
        account_index=account_index_from_headers(headers),
    )


def account_index_from_headers(headers) -> int:
    """O índice da conta Google gravado em ``X-Goog-AuthUser``; 0 se faltar ou for inválido."""
    try:
        return max(0, int(_get_header_value(headers, "x-goog-authuser") or 0))
    except ValueError:
        return 0


def auth_headers_have_login_info(headers) -> bool:
    """Se os cookies trazem o ``LOGIN_INFO``, que acompanha toda sessão conectada.

    Sem ele o YouTube responde como a um visitante e o yt-dlp não usa a conta.
    Ele é ``HttpOnly``: some de quem copia ``document.cookie`` ou usa um
    exportador que deixa esses cookies de fora.
    """
    if not isinstance(headers, dict):
        headers = _headers_from_raw_text(headers)
    cookie_pairs = _cookie_pairs_from_header(_get_header_value(headers, "cookie"))
    return any(name == _LOGIN_INFO_COOKIE_NAME for name, _value in cookie_pairs)


def summarize_auth_input(raw_input) -> str:
    """O que veio na entrada de conexão, para o log: formato, contagens e nomes conhecidos.

    Nunca inclui valores de cookies, só o que ajuda a entender uma recusa.
    """
    normalized_input = str(raw_input or "").strip()
    if not normalized_input:
        return "format=empty"

    details = []
    cookie_names = []
    json_payload = _try_parse_json(normalized_input)
    if json_payload is not None:
        all_entries = []
        _collect_cookie_entries(json_payload, all_entries)
        if all_entries:
            input_format = "json-cookies"
            kept_entries = _cookie_entries_from_json_payload(json_payload)
            cookie_names = [str(cookie.get("name") or "").strip() for cookie in kept_entries]
            details.append(f"entries={len(all_entries)}")
        else:
            input_format = "json-headers"
            headers = _extract_browser_auth_headers(json_payload) or {}
            cookie_names = [name for name, _value in _cookie_pairs_from_header(_get_header_value(headers, "cookie"))]
    elif _looks_like_netscape_cookie_text(normalized_input):
        input_format = "netscape"
        other_sites = expired = 0
        for raw_line in normalized_input.splitlines():
            parsed_line = _parse_netscape_cookie_line(raw_line)
            if parsed_line is None:
                continue
            domain, _subdomains, _path, _secure, expiry, name, value = parsed_line[0]
            if str(domain).strip() and not _cookie_entry_matches_music_youtube({"domain": domain}):
                other_sites += 1
            elif _cookie_entry_is_expired({"expirationDate": expiry}):
                expired += 1
            elif str(name).strip() and str(value).strip():
                cookie_names.append(str(name).strip())
        details.append(f"other_sites={other_sites} expired={expired}")
    else:
        cookie_header = _get_header_value(_headers_from_raw_text(normalized_input), "cookie")
        input_format = "headers" if cookie_header else "cookie-value"
        cookie_names = [name for name, _value in _cookie_pairs_from_header(cookie_header or normalized_input)]
        if not cookie_names:
            input_format = "unknown"

    present = [name for name in _DIAGNOSTIC_COOKIE_NAMES if name in cookie_names]
    missing = [name for name in _DIAGNOSTIC_COOKIE_NAMES if name not in cookie_names]
    details.append(f"youtube_cookies={len(cookie_names)}")
    details.append("present=" + (",".join(present) or "-"))
    details.append("missing=" + (",".join(missing) or "-"))
    return f"format={input_format} " + " ".join(details)


def _is_valid_browser_auth_cookie_file(file_path):
    normalized_file_path = os.path.abspath(os.path.normpath(str(file_path or "").strip()))
    if not normalized_file_path or not os.path.isfile(normalized_file_path):
        return False

    try:
        raw_cookie_text = read_auth_file_text(normalized_file_path)
    except Exception:
        return False

    return bool(_normalize_netscape_cookie_text(raw_cookie_text))


def _try_parse_json(raw_text):
    try:
        return json.loads(raw_text)
    except json.JSONDecodeError:
        return None


def _headers_from_raw_text(raw_text):
    normalized_headers = {}
    remembered_key = ""
    for raw_line in str(raw_text or "").splitlines():
        line = str(raw_line or "")
        if not line.strip():
            continue

        header = line.split(": ", 1)
        if header[0].startswith(":"):
            continue
        if header[0].endswith(":"):
            remembered_key = header[0].rstrip(":")
            continue
        if len(header) == 1:
            if remembered_key:
                normalized_headers[remembered_key] = header[0].strip()
            continue

        normalized_headers[header[0].strip()] = str(header[1] or "").strip()

    return normalized_headers


def _get_header_value(headers, header_name):
    normalized_header_name = str(header_name or "").strip().lower()
    for key, value in (headers or {}).items():
        if str(key or "").strip().lower() != normalized_header_name:
            continue
        return str(value or "").strip()
    return ""


def _extract_browser_auth_headers(payload):
    candidate = payload
    if isinstance(payload, dict) and isinstance(payload.get("headers"), dict):
        candidate = payload.get("headers")

    if not isinstance(candidate, dict):
        return None

    normalized_headers = {}
    for key, value in candidate.items():
        if not isinstance(key, str) or isinstance(value, (dict, list)):
            continue

        normalized_value = str(value).strip()
        if not normalized_value:
            continue
        normalized_headers[key] = normalized_value

    lowered_keys = {str(key).lower() for key in normalized_headers.keys()}
    if "cookie" not in lowered_keys:
        return None

    for key in list(normalized_headers):
        if key.strip().lower() == "cookie":
            normalized_headers[key] = _normalize_cookie_header(normalized_headers[key])

    origin = (
        _get_header_value(normalized_headers, "x-origin")
        or _get_header_value(normalized_headers, "origin")
        or "https://music.youtube.com"
    )
    if "authorization" not in lowered_keys:
        authorization = _authorization_from_cookie(_get_header_value(normalized_headers, "cookie"), origin)
        if authorization:
            normalized_headers["Authorization"] = authorization

    if "x-goog-authuser" not in lowered_keys:
        normalized_headers["X-Goog-AuthUser"] = "0"
    if "x-origin" not in lowered_keys:
        normalized_headers["x-origin"] = origin

    return normalized_headers


def _cookie_header_from_json_payload(payload):
    cookie_entries = _cookie_entries_from_json_payload(payload)
    if not cookie_entries:
        return ""

    cookie_pairs = []
    seen_names = set()
    for cookie in cookie_entries:
        name = str(cookie.get("name") or "").strip()
        value = str(cookie.get("value") or "").strip()
        if not name or name in seen_names:
            continue
        seen_names.add(name)
        cookie_pairs.append(f"{name}={value}")

    return "; ".join(cookie_pairs)


def _cookie_entries_from_json_payload(payload):
    cookie_entries = []
    _collect_cookie_entries(payload, cookie_entries)
    if not cookie_entries:
        return []

    filtered_cookie_entries = []
    seen_names = set()
    for cookie in cookie_entries:
        name = str(cookie.get("name") or "").strip()
        value = str(cookie.get("value") or "").strip()
        if not name or not value or name in seen_names:
            continue
        if not _cookie_entry_matches_music_youtube(cookie):
            continue
        if _cookie_entry_is_expired(cookie):
            continue
        seen_names.add(name)
        filtered_cookie_entries.append(cookie)

    return filtered_cookie_entries


def _collect_cookie_entries(node, cookie_entries):
    if isinstance(node, dict):
        if _looks_like_cookie_entry(node):
            cookie_entries.append(node)
            return
        for value in node.values():
            _collect_cookie_entries(value, cookie_entries)
        return

    if isinstance(node, list):
        for item in node:
            _collect_cookie_entries(item, cookie_entries)


def _looks_like_cookie_entry(value):
    return isinstance(value, dict) and "name" in value and "value" in value


def _cookie_entry_matches_music_youtube(cookie):
    domain = str(cookie.get("domain") or cookie.get("host") or "").strip().lstrip(".").lower()
    if not domain:
        return True
    return domain.endswith("youtube.com") or domain.endswith("music.youtube.com")


def _cookie_entry_is_expired(cookie):
    expiration_value = cookie.get("expirationDate")
    if expiration_value in (None, "", 0, "0"):
        return False

    try:
        return float(expiration_value) <= time.time()
    except (TypeError, ValueError):
        return False


def _cookie_header_from_netscape_text(raw_text):
    cookie_pairs = []
    seen_names = set()

    for raw_line in str(raw_text or "").splitlines():
        parsed_line = _parse_netscape_cookie_line(raw_line)
        if parsed_line is None:
            continue
        parts, _http_only = parsed_line
        domain, _include_subdomains, _path, _secure, expiry, name, value = parts
        normalized_domain = str(domain or "").strip().lstrip(".").lower()
        normalized_name = str(name or "").strip()
        normalized_value = str(value or "").strip()
        if not normalized_name or not normalized_value:
            continue
        if normalized_name in seen_names:
            continue
        if normalized_domain and not (
            normalized_domain.endswith("youtube.com") or normalized_domain.endswith("music.youtube.com")
        ):
            continue

        try:
            if expiry and expiry != "0" and float(expiry) <= time.time():
                continue
        except ValueError:
            pass

        seen_names.add(normalized_name)
        cookie_pairs.append(f"{normalized_name}={normalized_value}")

    return "; ".join(cookie_pairs)


def _looks_like_netscape_cookie_text(raw_text):
    normalized_text = str(raw_text or "")
    if normalized_text.lstrip().startswith("# HTTP Cookie File"):
        return True
    if normalized_text.lstrip().startswith("# Netscape HTTP Cookie File"):
        return True

    for raw_line in normalized_text.splitlines():
        if _parse_netscape_cookie_line(raw_line) is not None:
            return True

    return False


def _normalize_netscape_cookie_text(raw_text):
    if not _looks_like_netscape_cookie_text(raw_text):
        return ""

    normalized_lines = ["# Netscape HTTP Cookie File"]
    for raw_line in str(raw_text or "").splitlines():
        parsed_line = _parse_netscape_cookie_line(raw_line)
        if parsed_line is None:
            continue
        parts, http_only = parsed_line
        domain, include_subdomains, path, secure, expiry, name, value = parts
        normalized_domain = str(domain or "").strip()
        if normalized_domain and not _cookie_entry_matches_music_youtube({"domain": normalized_domain}):
            continue
        if _cookie_entry_is_expired({"expirationDate": expiry}):
            continue

        normalized_name = str(name or "").strip()
        normalized_value = str(value or "").strip()
        if not normalized_name or not normalized_value:
            continue

        normalized_lines.append(
            "\t".join(
                [
                    (
                        _NETSCAPE_HTTP_ONLY_PREFIX + (normalized_domain or ".youtube.com")
                        if http_only
                        else normalized_domain or ".youtube.com"
                    ),
                    "TRUE" if str(include_subdomains or "").strip().upper() == "TRUE" or normalized_domain.startswith(".") else "FALSE",
                    str(path or "/").strip() or "/",
                    "TRUE" if str(secure or "").strip().upper() == "TRUE" else "FALSE",
                    _normalize_cookie_expiry(expiry),
                    normalized_name,
                    normalized_value,
                ]
            )
        )

    if len(normalized_lines) == 1:
        return ""
    return "\n".join(normalized_lines) + "\n"


def _parse_netscape_cookie_line(raw_line):
    line = str(raw_line or "").strip()
    if not line:
        return None

    http_only = line.startswith(_NETSCAPE_HTTP_ONLY_PREFIX)
    if line.startswith("#") and not http_only:
        return None
    if http_only:
        line = line[len(_NETSCAPE_HTTP_ONLY_PREFIX):]

    parts = line.split("\t")
    if len(parts) < 7:
        # Copiar o cookies.txt de um editor ou de uma página costuma trocar as tabulações por espaços.
        parts = line.split(None, 6)
        if len(parts) < 7 or parts[1].upper() not in ("TRUE", "FALSE") or parts[3].upper() not in ("TRUE", "FALSE"):
            return None
    return parts[:7], http_only


def _cookie_pairs_from_header(cookie_header):
    pairs = []
    seen_names = set()
    for chunk in str(cookie_header or "").replace('"', "").split(";"):
        name, separator, value = chunk.strip().partition("=")
        name = name.strip()
        value = value.strip()
        if not separator or not name or not value or name in seen_names:
            continue
        seen_names.add(name)
        pairs.append((name, value))
    return pairs


def _sapisid_from_cookie_pairs(cookie_pairs):
    values = dict(cookie_pairs)
    for cookie_name in _SAPISID_COOKIE_NAMES:
        if values.get(cookie_name):
            return values[cookie_name]
    return ""


def _simple_cookie_accepts(name, value):
    cookie = SimpleCookie()
    try:
        cookie.load(f"{name}={value}")
    except Exception:
        return False
    return name in cookie


def _normalize_cookie_header(cookie_header):
    """Devolve o cabeçalho Cookie em uma forma que o ytmusicapi consegue ler.

    O ytmusicapi procura ``__Secure-3PAPISID`` com ``SimpleCookie``, que para de
    ler (ou falha) no primeiro cookie fora do padrão, como um valor com espaço
    ou acento. Um único cookie assim antes do de autenticação fazia a conexão
    inteira ser recusada, então ele sai e os de autenticação vão para a frente.
    """
    cookie_pairs = _cookie_pairs_from_header(cookie_header)
    sapisid = _sapisid_from_cookie_pairs(cookie_pairs)
    if not sapisid:
        return str(cookie_header or "").strip()

    names = {name for name, _value in cookie_pairs}
    if _SAPISID_COOKIE_NAMES[0] not in names:
        cookie_pairs.insert(0, (_SAPISID_COOKIE_NAMES[0], sapisid))
    cookie_pairs.sort(key=lambda pair: pair[0] not in _SAPISID_COOKIE_NAMES)
    return "; ".join(f"{name}={value}" for name, value in cookie_pairs if _simple_cookie_accepts(name, value))


def _looks_like_bare_cookie_header(raw_text):
    """O valor do cabeçalho Cookie colado sozinho, sem o ``Cookie:`` na frente."""
    return bool(_sapisid_from_cookie_pairs(_cookie_pairs_from_header(raw_text)))


def _netscape_cookie_file_from_cookie_header(cookie_header):
    normalized_lines = ["# Netscape HTTP Cookie File"]
    for normalized_name, normalized_value in _cookie_pairs_from_header(cookie_header):
        normalized_lines.append(
            "\t".join([
                ".youtube.com",
                "TRUE",
                "/",
                "TRUE",
                "0",
                normalized_name,
                normalized_value,
            ])
        )

    if len(normalized_lines) == 1:
        return ""
    return "\n".join(normalized_lines) + "\n"


def _netscape_cookie_file_from_entries(cookie_entries):
    normalized_lines = ["# Netscape HTTP Cookie File"]
    for cookie in cookie_entries or []:
        normalized_name = str(cookie.get("name") or "").strip()
        normalized_value = str(cookie.get("value") or "").strip()
        if not normalized_name or not normalized_value:
            continue

        normalized_domain = str(cookie.get("domain") or cookie.get("host") or ".youtube.com").strip()
        normalized_path = str(cookie.get("path") or "/").strip() or "/"
        secure = cookie.get("secure")
        host_only = cookie.get("hostOnly")
        include_subdomains = not bool(host_only) if host_only is not None else normalized_domain.startswith(".")

        normalized_lines.append(
            "\t".join(
                [
                    normalized_domain or ".youtube.com",
                    "TRUE" if include_subdomains else "FALSE",
                    normalized_path,
                    "TRUE" if bool(secure) else "FALSE",
                    _normalize_cookie_expiry(cookie.get("expirationDate")),
                    normalized_name,
                    normalized_value,
                ]
            )
        )

    if len(normalized_lines) == 1:
        return ""
    return "\n".join(normalized_lines) + "\n"


def _normalize_cookie_expiry(expiry_value):
    if expiry_value in (None, "", 0, "0"):
        return "0"

    try:
        return str(int(float(expiry_value)))
    except (TypeError, ValueError):
        return "0"


def _build_headers_raw_from_cookie(cookie_header):
    normalized_cookie_header = _normalize_cookie_header(cookie_header)
    if not normalized_cookie_header:
        return ""

    origin = "https://music.youtube.com"
    authorization = _authorization_from_cookie(normalized_cookie_header, origin)
    if not authorization:
        raise RuntimeError(
            _("O export de cookies não contém um cookie de autenticação compatível do YouTube Music. "
              "Faça login em music.youtube.com e exporte novamente os cookies da sessão ativa.")
        )

    return "\n".join(
        [
            "Accept: */*",
            f"Authorization: {authorization}",
            "Content-Type: application/json",
            f"Cookie: {normalized_cookie_header}",
            "X-Goog-AuthUser: 0",
            f"x-origin: {origin}",
        ]
    )


def _headers_dict_to_raw(headers):
    header_lines = []
    for key, value in headers.items():
        normalized_key = str(key or "").strip()
        normalized_value = str(value or "").strip()
        if not normalized_key or not normalized_value:
            continue
        header_lines.append(f"{normalized_key}: {normalized_value}")

    return "\n".join(header_lines)


def _authorization_from_cookie(cookie_header, origin):
    sapisid = _sapisid_from_cookie_pairs(_cookie_pairs_from_header(cookie_header))
    if not sapisid:
        return ""

    # Calculado aqui, e não pelo ytmusicapi: ele é baixado sob demanda e pode
    # ainda não estar carregado quando os cookies são lidos.
    timestamp = str(int(time.time()))
    digest = hashlib.sha1(f"{timestamp} {sapisid} {origin}".encode("utf-8")).hexdigest()
    return f"SAPISIDHASH {timestamp}_{digest}"
