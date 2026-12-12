"""Login do YouTube pelo navegador do KeyTune, em duas fases.

No Windows, o ``--cookies-from-browser`` do yt-dlp não abre os cookies do Chrome,
do Brave e do Edge (criptografia *app-bound*). Aqui o próprio navegador entrega os
cookies, sem extensão e sem Playwright:

1. **Login, sem porta de depuração.** O KeyTune abre o Chrome, o Brave ou o Edge
   instalado num perfil temporário, em music.youtube.com. A pessoa entra na conta e
   fecha a janela. Nada fica escutando enquanto ela digita a senha.
2. **Leitura, headless.** O KeyTune reabre o mesmo perfil sem janela
   (``--headless=new``), com ``--remote-debugging-port=0`` (o navegador escolhe a
   porta e a anuncia no ``DevToolsActivePort`` do perfil; o Chrome 158 só escreve
   esse arquivo com a porta 0) e em ``about:blank``, lê os cookies com
   ``Storage.getCookies`` (CDP) e fecha com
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
# Quanto esperar o navegador da fase 1 soltar o perfil antes da fase 2.
_PROFILE_RELEASE_TIMEOUT_SECONDS = 10
_POLL_INTERVAL_SECONDS = 0.25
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
    # Sem apps em segundo plano: o processo tem de terminar quando a janela fecha.
    "--disable-background-mode",
    "--disable-extensions",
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


class _DevToolsUnavailableError(cdp.CDPError):
    """O navegador headless não abriu o DevTools; ``user_message`` diz como, para a pessoa."""

    def __init__(self, log_message, user_message):
        super().__init__(log_message)
        self.user_message = user_message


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
    removed = 0
    for leftover in glob.glob(pattern):
        if not os.path.isdir(leftover):
            continue
        # Conferido sob a trava, depois do glob: um perfil criado agora já está
        # registrado (ele é criado e registrado de uma vez, sob a mesma trava).
        with _active_profiles_lock:
            if os.path.normcase(os.path.abspath(leftover)) in _active_profile_dirs:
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


def _profile_lock_paths(profile_dir):
    # Chromium marca o perfil em uso com "lockfile" no Windows e "SingletonLock" (link)
    # nos outros sistemas.
    return (os.path.join(profile_dir, "lockfile"), os.path.join(profile_dir, "SingletonLock"))


def _profile_is_free(profile_dir) -> bool:
    """``True`` se nenhum navegador segura mais o perfil."""
    lockfile, singleton = _profile_lock_paths(profile_dir)
    if os.path.lexists(singleton):
        return False
    if os.path.exists(lockfile):
        try:
            os.remove(lockfile)  # só sai se nenhum processo mantiver o arquivo aberto
        except OSError:
            return False
    return True


def _read_devtools_active_port(profile_dir):
    """Lê ``DevToolsActivePort`` do perfil: (porta, caminho do WebSocket) ou ``None``."""
    try:
        with open(os.path.join(profile_dir, "DevToolsActivePort"), encoding="utf-8") as port_file:
            lines = [line.strip() for line in port_file.read().splitlines() if line.strip()]
    except OSError:
        return None
    if len(lines) < 2 or not lines[0].isdigit() or not lines[1].startswith("/devtools/browser/"):
        return None
    return int(lines[0]), lines[1]


class BrowserLoginSession:
    """Um login pelo navegador do KeyTune: perfil temporário, fase 1 e fase 2.

    Use como gerenciador de contexto (ou chame :meth:`close`) para o perfil ser
    apagado sempre. :meth:`wait_for_sign_in` é a fase 1 (pode levar minutos);
    :meth:`export_cookies` é a fase 2 e grava o arquivo de cookies.
    """

    def __init__(self):
        self.browser_exe, self.browser_label = find_login_browser()
        cleanup_leftover_login_profiles()
        # Cria e registra o perfil sob a trava, para a limpeza de sobras (que pode
        # rodar em outra thread) nunca apagar um perfil recém-criado.
        with _active_profiles_lock:
            self.profile_dir = tempfile.mkdtemp(prefix=_LOGIN_PROFILE_PREFIX)
            self._profile_key = os.path.normcase(os.path.abspath(self.profile_dir))
            _active_profile_dirs.add(self._profile_key)
        self._closed = False
        self._cancelled = False
        self._login_process = None
        _logger.info("Browser login started (browser=%s)", self.browser_label)

    def __enter__(self):
        return self

    def __exit__(self, *_exc):
        self.close()

    def _launch(self, extra_args):
        try:
            return _launch_browser(
                [self.browser_exe, f"--user-data-dir={self.profile_dir}", *_COMMON_BROWSER_ARGS, *extra_args]
            )
        except OSError as exc:
            _logger.warning("Browser login: could not start the browser: %s", exc)
            raise RuntimeError(
                _("Não consegui abrir o {browser}. Tente de novo.").format(browser=self.browser_label)
            ) from exc

    def wait_for_sign_in(self, timeout_seconds=LOGIN_TIMEOUT_SECONDS):
        """Fase 1: janela visível, sem porta de depuração, até a pessoa fechá-la."""
        if self._cancelled:
            raise BrowserLoginCancelledError()
        started = time.monotonic()
        process = self._launch(["--new-window", _LOGIN_URL])
        self._login_process = process
        try:
            exited = _wait_for_exit(process, timeout_seconds)
            if self._cancelled:
                raise BrowserLoginCancelledError()
            if not exited:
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
                    ).format(browser=self.browser_label)
                )
        finally:
            self._login_process = None
            _stop_browser_process(process)

    def cancel(self):
        """Fecha a janela do login, se aberta (o KeyTune está fechando). Pode vir de outra thread."""
        self._cancelled = True
        process = self._login_process
        if process is not None and process.poll() is None:
            try:
                process.kill()
                process.wait(timeout=3)
            except Exception:
                pass

    def _wait_until_profile_is_free(self):
        deadline = time.monotonic() + _PROFILE_RELEASE_TIMEOUT_SECONDS
        while not _profile_is_free(self.profile_dir):
            if time.monotonic() >= deadline:
                raise RuntimeError(
                    _(
                        "O {browser} continua aberto em segundo plano depois que a janela fechou. "
                        "Feche o {browser} por completo, inclusive na área de notificação, e tente de novo."
                    ).format(browser=self.browser_label)
                )
            time.sleep(_POLL_INTERVAL_SECONDS)

    def _wait_for_devtools_endpoint(self, process, deadline):
        """Espera o navegador anunciar, no próprio perfil, a porta e o WebSocket."""
        while time.monotonic() < deadline:
            if process.poll() is not None:
                raise _DevToolsUnavailableError(
                    "The headless browser exited before opening DevTools.",
                    _(
                        "O {browser} fechou sozinho quando o KeyTune o reabriu, sem janela, "
                        "para pegar a sessão."
                    ).format(browser=self.browser_label),
                )
            endpoint = _read_devtools_active_port(self.profile_dir)
            if endpoint is not None:
                return endpoint
            time.sleep(_POLL_INTERVAL_SECONDS)
        raise _DevToolsUnavailableError(
            "The headless browser did not open DevTools in time.",
            _(
                "O {browser} foi reaberto, sem janela, para entregar a sessão, mas não respondeu "
                "em {seconds} segundos."
            ).format(browser=self.browser_label, seconds=_HEADLESS_READ_TIMEOUT_SECONDS),
        )

    def _read_failure(self, what_happened):
        """A mensagem de uma falha na fase 2: o que aconteceu e o que fazer."""
        return RuntimeError(
            _(
                "Você entrou na conta, mas o KeyTune não conseguiu pegar a sessão do {browser}. "
                "{what_happened}\n\n"
                "Feche todas as janelas do {browser} e tente de novo. Se continuar falhando, "
                "conecte pelo modo Exportar do navegador instalado ou Informar manualmente, "
                "com um arquivo cookies.txt."
            ).format(browser=self.browser_label, what_happened=what_happened)
        )

    def read_cookies(self):
        """Fase 2: reabre o perfil headless, com a porta de depuração, e lê os cookies.

        Com ``--remote-debugging-port=0`` o navegador escolhe a porta e escreve a porta
        e o caminho do WebSocket, com o identificador do navegador, no
        ``DevToolsActivePort`` deste perfil. Nenhuma porta fica reservada antes, então
        outro programa não tem como se passar pelo navegador.
        """
        if self._closed or self._cancelled:
            raise BrowserLoginCancelledError()
        self._wait_until_profile_is_free()
        # A fase 1 não abre porta, mas um arquivo velho apontaria para quem não é este navegador.
        try:
            os.remove(os.path.join(self.profile_dir, "DevToolsActivePort"))
        except OSError:
            pass
        process = self._launch(["--headless=new", "--remote-debugging-port=0", "about:blank"])
        read_ok = False
        try:
            deadline = time.monotonic() + _HEADLESS_READ_TIMEOUT_SECONDS
            try:
                endpoint_port, endpoint_path = self._wait_for_devtools_endpoint(process, deadline)
                cookies = cdp.read_cookies_and_close(
                    endpoint_port,
                    endpoint_path,
                    timeout_seconds=max(2.0, deadline - time.monotonic()),
                    is_alive=lambda: process.poll() is None,
                )
                read_ok = True
                return cookies
            except _DevToolsUnavailableError as exc:
                _logger.warning("Browser login: reading cookies over DevTools failed: %s", exc)
                raise self._read_failure(exc.user_message) from exc
            except cdp.CDPError as exc:
                _logger.warning("Browser login: reading cookies over DevTools failed: %s", exc)
                raise self._read_failure(
                    _("A conexão com o {browser} caiu enquanto o KeyTune lia os cookies.").format(
                        browser=self.browser_label
                    )
                ) from exc
        finally:
            # Depois do Browser.close, o navegador sai sozinho; sem ele, é encerrado já.
            if not (read_ok and _wait_for_exit(process, 10)):
                _stop_browser_process(process)

    def export_cookies(self, output_path) -> str:
        """Fase 2 completa: lê os cookies, filtra os do YouTube e grava ``output_path``."""
        if not str(output_path or "").strip():
            raise RuntimeError(_("Caminho de saída inválido para o arquivo de cookies."))
        normalized_output_path = os.path.abspath(os.path.normpath(str(output_path).strip()))
        os.makedirs(os.path.dirname(normalized_output_path), exist_ok=True)

        youtube_cookies = _youtube_session_cookies(self.read_cookies())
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

    def close(self):
        """Apaga o perfil (com novas tentativas). Pode ser chamado mais de uma vez."""
        if self._closed:
            return
        self._closed = True
        _remove_profile_dir(self.profile_dir)
        with _active_profiles_lock:
            _active_profile_dirs.discard(self._profile_key)


def export_cookies_via_browser_login(output_path: str, *, timeout_seconds: int = LOGIN_TIMEOUT_SECONDS) -> str:
    """As duas fases de uma vez, para quem não precisa separá-las.

    Levanta :class:`BrowserLoginCancelledError` se a janela for fechada sem login e
    ``RuntimeError`` (com mensagem traduzida) nas outras falhas.
    """
    with BrowserLoginSession() as session:
        session.wait_for_sign_in(timeout_seconds)
        return session.export_cookies(output_path)
