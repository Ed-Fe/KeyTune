"""O YouTube.js dentro do KeyTune: os componentes, os processos Node e como falar com eles.

Dois processos Node, cada um com o seu trabalho, para que um nunca atrapalhe o outro:

- **reprodução** (``resolve.mjs``): resolve o vídeo e serve a faixa ao MPV por um proxy
  local. Fica de pé enquanto a música toca;
- **ações** (``actions.mjs``): busca, detalhes, conta, comentários, notificações, canais
  e chat ao vivo. Se uma ação demora ou o processo morre, a música não sente.

Este módulo também instala e valida os componentes (Node.js e o pacote YouTube.js).
As funções de cada ação ficam em ``youtubejs_actions`` e também valem por aqui.
"""

from __future__ import annotations

import atexit
import contextlib
import json
import os
import shutil
import subprocess
import threading
from pathlib import Path
from dataclasses import dataclass

from .auth import sanitize_sensitive_text
from .content_locale import youtubejs_locale
from .yt_dlp_runtime import find_all_available_javascript_runtimes
from .youtubejs_worker import NodeWorker, RequestCancelledError, YouTubeJSFallbackError
from ..i18n import _
from ..log import get_logger
from ..optional_resources import (
    get_optional_resource_dir,
    install_optional_resource,
    optional_resource_installed,
    read_optional_resource_manifest,
)


YOUTUBEJS_RESOLUTION_TIMEOUT_SECONDS = 15
YOUTUBEJS_ACTION_TIMEOUT_SECONDS = 30
# O processo da reprodução recebe só isto; todo o resto vai ao processo das ações.
_PLAYBACK_ACTIONS = frozenset({"resolve"})
# Ações que mudam algo no YouTube: nunca são reenviadas se o processo morrer depois de
# recebê-las, porque o YouTube pode já tê-las feito (um comentário ou uma mensagem duplicada).
_WRITE_ACTIONS = frozenset(
    {
        "add_to_history",
        "channel_action",
        "comment_action",
        "create_comment",
        "live_chat_send",
        "notification_action",
        "playlist_add_video",
        "playlist_remove_video",
        "post_vote",
    }
)
_logger = get_logger(__name__)
_PLAYBACK_SCRIPT = "resolve.mjs"
# Motivos que o resolve.mjs informa quando o yt-dlp pode abrir o que ele não abriu: o
# vídeo é de um tipo que só o yt-dlp abre ("live", "age"), o YouTube recusou o acesso
# anônimo ou o cliente ("blocked"), ele ou a rede demorou ("timeout"), a rede caiu em
# todas as tentativas ("connection") ou o cliente do YouTube.js não abriu
# ("unavailable"). Os que não dependem do vídeo contam no youtubejs_health. Um erro sem
# motivo é do vídeo e falha na hora: o texto dele nunca decide.
_FALLBACK_REASONS = frozenset({"live", "age", "timeout", "blocked", "unavailable", "connection"})
_ACTIONS_SCRIPT = "actions.mjs"
_resolution_context = threading.local()
# Quantas buscas de link da faixa que o usuário pediu estão em andamento; a
# busca antecipada da próxima faixa espera por elas para não disputar o processador.
_playback_resolutions = 0
_playback_resolutions_idle = threading.Condition()


class PlaybackRequestSupersededError(RuntimeError):
    """Raised when an in-flight stream resolution is superseded by a newer track."""


@contextlib.contextmanager
def stream_resolution_context(*, channel=None, is_cancelled=None, allow_youtubejs=None):
    previous_channel = getattr(_resolution_context, "channel", None)
    previous_is_cancelled = getattr(_resolution_context, "is_cancelled", None)
    previous_allow_youtubejs = getattr(_resolution_context, "allow_youtubejs", None)
    if channel is not None:
        _resolution_context.channel = str(channel)
    if is_cancelled is not None:
        _resolution_context.is_cancelled = is_cancelled
    if allow_youtubejs is not None:
        _resolution_context.allow_youtubejs = bool(allow_youtubejs)
    counts_as_playback = channel == "playback"
    if counts_as_playback:
        _enter_playback_resolution()
    try:
        yield
    finally:
        if counts_as_playback:
            _leave_playback_resolution()
        _resolution_context.channel = previous_channel
        _resolution_context.is_cancelled = previous_is_cancelled
        _resolution_context.allow_youtubejs = previous_allow_youtubejs


def _enter_playback_resolution():
    global _playback_resolutions
    with _playback_resolutions_idle:
        _playback_resolutions += 1


def _leave_playback_resolution():
    global _playback_resolutions
    with _playback_resolutions_idle:
        _playback_resolutions = max(0, _playback_resolutions - 1)
        if not _playback_resolutions:
            _playback_resolutions_idle.notify_all()


def wait_for_playback_resolutions(timeout: float) -> bool:
    """Espera até nenhuma faixa pedida pelo usuário estar buscando o link.

    Devolve ``False`` se o tempo acabar antes; quem espera segue mesmo assim.
    """
    with _playback_resolutions_idle:
        return _playback_resolutions_idle.wait_for(lambda: not _playback_resolutions, timeout=timeout)


def current_worker_channel() -> str:
    return str(getattr(_resolution_context, "channel", None) or "playback")


def current_allow_youtubejs_override() -> bool | None:
    return getattr(_resolution_context, "allow_youtubejs", None)


def is_current_resolution_cancelled() -> bool:
    predicate = getattr(_resolution_context, "is_cancelled", None)
    if not callable(predicate):
        return False
    try:
        return bool(predicate())
    except Exception:
        return False


@dataclass(slots=True)
class YouTubeJSStreamInfo:
    stream_url: str
    display_title: str = ""
    display_artist: str = ""
    # Uma transmissão ao vivo: *stream_url* é o HLS dela, direto do YouTube.
    is_live: bool = False


def youtubejs_dependencies_available():
    resolver_dir = _youtubejs_resolver_dir()
    source_dir = Path(__file__).resolve().parent / "youtubejs"
    package_available = (resolver_dir / "node_modules" / "youtubei.js").is_dir()
    if resolver_dir != source_dir and not optional_resource_installed("youtubejs"):
        package_available = False
    return bool(find_all_available_javascript_runtimes().get("node")) and package_available


def install_nodejs_dependency(*, force=False, progress_callback=None):
    node_path = find_all_available_javascript_runtimes().get("node")
    managed_node_path = get_optional_resource_dir("node") / "node.exe"
    if not node_path or (Path(node_path) == managed_node_path and not optional_resource_installed("node")):
        _stop_worker()
        install_optional_resource("node", progress_callback=progress_callback)
    return youtubejs_dependency_versions()


def install_youtubejs_dependencies(*, force=False, progress_callback=None):
    install_nodejs_dependency(force=force, progress_callback=progress_callback)
    if not optional_resource_installed("youtubejs"):
        _stop_worker()
        install_optional_resource("youtubejs", progress_callback=progress_callback)
    if not youtubejs_dependencies_available():
        raise RuntimeError(_("O Node.js ou o pacote YouTube.js não pôde ser preparado."))
    validate_youtubejs_dependencies()
    return youtubejs_dependency_versions()


def youtubejs_dependency_versions():
    manifest = read_optional_resource_manifest("node")
    node_versions = manifest.get("versions")
    versions = dict(node_versions) if isinstance(node_versions, dict) else {}
    try:
        package = json.loads((_youtubejs_package_dir() / "package.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return versions
    version = package.get("version") if isinstance(package, dict) else None
    if isinstance(version, str) and version:
        versions["YouTube.js"] = version
    return versions


def resolve_stream(media_url, *, cookie_header="", user_agent="", prefer_video=False):
    response = _request_worker(
        {
            "media_url": str(media_url or "").strip(),
            "cookie": str(cookie_header or "").strip(),
            "user_agent": str(user_agent or "").strip(),
            # Só conta para uma live: com vídeo vai o manifesto mestre; sem, só o áudio.
            "prefer_video": bool(prefer_video),
        }
    )
    if response.get("error"):
        message = sanitize_sensitive_text(response["error"])
        reason = str(response.get("reason") or "")
        if reason in _FALLBACK_REASONS:
            raise YouTubeJSFallbackError(message, reason)
        raise RuntimeError(message)

    stream_url = str(response.get("stream_url") or "").strip()
    if not stream_url:
        raise RuntimeError(_("O YouTube.js não retornou uma URL direta de áudio."))

    return YouTubeJSStreamInfo(
        stream_url=stream_url,
        display_title=str(response.get("title") or "").strip(),
        display_artist=str(response.get("artist") or "").strip(),
        is_live=response.get("is_live") is True,
    )


def request_action(action, **fields):
    """Pede uma ação ao processo das ações, com o idioma e a região do conteúdo."""
    response = _request_worker({"action": action, **youtubejs_locale(), **fields})
    if response.get("error"):
        raise RuntimeError(sanitize_sensitive_text(response["error"]))
    return response


def _worker_scripts(resolver_dir):
    """Todos os módulos do worker (sem os pacotes de terceiros), para conferir um a um."""
    scripts = []
    for folder, subfolders, filenames in os.walk(resolver_dir):
        subfolders[:] = [name for name in subfolders if name != "node_modules"]
        scripts.extend(Path(folder) / name for name in filenames if name.endswith(".mjs"))
    return sorted(scripts)


def validate_youtubejs_dependencies() -> None:
    """Validate the managed Node.js resolver without making a network request."""
    node_executable = find_all_available_javascript_runtimes().get("node", "")
    resolver_dir = _youtubejs_resolver_dir()
    package_dir = _youtubejs_package_dir()
    entry_scripts = [resolver_dir / _PLAYBACK_SCRIPT, resolver_dir / _ACTIONS_SCRIPT]
    if not node_executable or not all(script.is_file() for script in entry_scripts) or not package_dir.is_dir():
        raise RuntimeError(_("O Node.js ou o pacote YouTube.js não pôde ser preparado."))

    commands = [[node_executable, "--check", str(script)] for script in _worker_scripts(resolver_dir)]
    commands.append(
        [
            node_executable,
            "--input-type=module",
            "--eval",
            "await import('youtubei.js'); await import('googlevideo/sabr-stream'); await import('googlevideo/utils')",
        ]
    )
    for command in commands:
        try:
            completed = subprocess.run(
                command,
                cwd=str(resolver_dir),
                check=False,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=30,
                creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
            )
        except (OSError, subprocess.TimeoutExpired) as exc:
            raise RuntimeError(_("Não foi possível validar o processo do YouTube.js.")) from exc
        if completed.returncode != 0:
            detail = " ".join(str(completed.stderr or completed.stdout or "").split())[-2000:]
            raise RuntimeError(
                _("O processo do YouTube.js não passou na validação: {detail}").format(
                    detail=detail or _("erro desconhecido")
                )
            )


def _spawn_worker(script_name):
    """Um ``spawn`` para o ``NodeWorker`` que sobe *script_name* com o Node do KeyTune."""

    def spawn():
        node_executable = find_all_available_javascript_runtimes().get("node", "")
        resolver_dir = _youtubejs_resolver_dir()
        resolver_script = resolver_dir / script_name
        youtubejs_package = _youtubejs_package_dir()
        if not node_executable or not os.path.isfile(resolver_script) or not os.path.isdir(youtubejs_package):
            raise YouTubeJSFallbackError(
                _("O resolvedor experimental YouTube.js não está instalado."), "unavailable"
            )

        creation_flags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
        # No desenvolvimento os módulos vêm do código-fonte, mas o pacote youtubei.js
        # fica no recurso instalado: o _youtubejs_script_dir copia os scripts para
        # dentro dele, onde o Node acha o node_modules subindo as pastas.
        try:
            script_dir = _youtubejs_script_dir(resolver_dir)
        except OSError as exc:
            raise YouTubeJSFallbackError(
                _("O processo do YouTube.js não pôde ser iniciado."), "unavailable"
            ) from exc
        resolver_script = script_dir / script_name
        try:
            return _start_node(node_executable, resolver_script, script_dir, os.environ.copy(), creation_flags)
        except OSError as exc:
            raise YouTubeJSFallbackError(
                _("O processo do YouTube.js não pôde ser iniciado."), "unavailable"
            ) from exc

    return spawn


def _start_node(node_executable, resolver_script, script_dir, env, creation_flags):
    return subprocess.Popen(
        [node_executable, str(resolver_script), _youtubejs_cache_dir()],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        cwd=str(script_dir),
        env=env,
        creationflags=creation_flags,
    )


_playback_worker = NodeWorker("playback", _spawn_worker(_PLAYBACK_SCRIPT), sanitize=sanitize_sensitive_text)
_actions_worker = NodeWorker("actions", _spawn_worker(_ACTIONS_SCRIPT), sanitize=sanitize_sensitive_text)


def warm_up():
    """Sobe o processo da reprodução em segundo plano, para a primeira faixa não esperar por ele."""

    def start_worker():
        try:
            _playback_worker.ensure_started()
        except Exception:
            pass

    threading.Thread(target=start_worker, daemon=True).start()


def _request_worker(request):
    """Manda *request* ao processo certo; o tempo e as repetições dependem da ação."""
    action = str(request.get("action") or "resolve")
    is_playback = action in _PLAYBACK_ACTIONS
    if is_playback and is_current_resolution_cancelled():
        raise PlaybackRequestSupersededError("Playback request superseded.")
    worker = _playback_worker if is_playback else _actions_worker
    try:
        return worker.request(
            request,
            timeout=YOUTUBEJS_RESOLUTION_TIMEOUT_SECONDS if is_playback else YOUTUBEJS_ACTION_TIMEOUT_SECONDS,
            replay_safe=action not in _WRITE_ACTIONS,
            is_cancelled=is_current_resolution_cancelled if is_playback else None,
        )
    except RequestCancelledError as exc:
        raise PlaybackRequestSupersededError("Playback request superseded.") from exc


def _stop_worker():
    """Encerra os dois processos (os componentes vão ser trocados, por exemplo)."""
    _playback_worker.stop()
    _actions_worker.stop()
    # Se o recurso for trocado, a cópia dos scripts do código some com ele.
    with _source_scripts_lock:
        _source_scripts_synced.clear()


def _youtubejs_cache_dir():
    from ..portable import is_portable, portable_data_dir

    if is_portable():
        cache_dir = os.path.join(portable_data_dir(), "youtubejs-cache")
    elif os.name == "nt":
        base_dir = os.environ.get("APPDATA") or os.path.expanduser("~")
        cache_dir = os.path.join(base_dir, "KeyTune", "youtubejs-cache")
    else:
        base_dir = os.environ.get("XDG_CACHE_HOME") or os.path.join(os.path.expanduser("~"), ".cache")
        cache_dir = os.path.join(base_dir, "KeyTune", "youtubejs-cache")
    os.makedirs(cache_dir, exist_ok=True)
    return cache_dir


# Arquivos e pastas dos scripts que o processo do YouTube.js executa.
_WORKER_FILES = (_PLAYBACK_SCRIPT, _ACTIONS_SCRIPT)
_WORKER_FOLDERS = ("lib", "handlers", "playback")
# Pasta, dentro do recurso instalado, que recebe a cópia dos scripts do código-fonte.
_SOURCE_SCRIPTS_FOLDER = "source-scripts"
_source_scripts_lock = threading.Lock()
_source_scripts_synced: set[str] = set()


def _youtubejs_script_dir(resolver_dir: Path) -> Path:
    """A pasta dos módulos .mjs que o processo executa.

    No desenvolvimento os módulos mais novos ficam junto do código, mas ali não
    há ``node_modules``. Módulos .mjs ignoram o ``NODE_PATH``: o Node só acha o
    youtubei.js subindo as pastas a partir do script. Por isso os scripts do
    código são copiados para uma pasta dentro do recurso instalado, onde o
    ``node_modules`` fica logo acima. No app instalado não há scripts no código,
    e o recurso é usado como está.
    """
    source_dir = Path(__file__).resolve().parent / "youtubejs"
    resolver_dir = Path(resolver_dir)
    if not all((source_dir / name).is_file() for name in _WORKER_FILES):
        return resolver_dir
    if source_dir.resolve() == resolver_dir.resolve():
        return source_dir
    target_dir = resolver_dir / _SOURCE_SCRIPTS_FOLDER
    with _source_scripts_lock:
        # Uma cópia por execução do KeyTune: os dois processos (reprodução e
        # ações) usam a mesma, e uma edição nos scripts vale ao reabrir o app.
        if str(target_dir) not in _source_scripts_synced:
            try:
                _copy_source_scripts(source_dir, target_dir)
            except OSError as exc:
                # Sem a cópia, os scripts do recurso instalado ainda funcionam.
                _logger.warning("Could not copy the YouTube.js source scripts; using the installed ones: %s", exc)
                return resolver_dir
            _source_scripts_synced.add(str(target_dir))
    return target_dir


def _copy_source_scripts(source_dir: Path, target_dir: Path) -> None:
    """Copia os scripts por cima da cópia anterior, arquivo por arquivo.

    No Windows, renomear ou apagar a pasta inteira falha com "acesso negado"
    quando algo ainda olha para ela (o antivírus, o OneDrive, um Node antigo).
    Sobrescrever arquivos funciona; só os que sumiram do código são apagados.
    """
    wanted = {Path(name) for name in _WORKER_FILES}
    for folder in _WORKER_FOLDERS:
        folder_dir = source_dir / folder
        if folder_dir.is_dir():
            wanted.update(path.relative_to(source_dir) for path in folder_dir.rglob("*") if path.is_file())
    for relative in sorted(wanted):
        destination = target_dir / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source_dir / relative, destination)
    for existing in target_dir.rglob("*"):
        if existing.is_file() and existing.relative_to(target_dir) not in wanted:
            with contextlib.suppress(OSError):
                existing.unlink()


def _youtubejs_resolver_dir() -> Path:
    source_dir = Path(__file__).resolve().parent / "youtubejs"
    if all(os.path.isdir(source_dir / "node_modules" / name) for name in ("youtubei.js", "googlevideo")):
        return source_dir
    try:
        managed_dir = get_optional_resource_dir("youtubejs")
    except OSError:
        return source_dir
    if os.path.isfile(managed_dir / "resolve.mjs"):
        return managed_dir
    return source_dir


def _youtubejs_package_dir() -> Path:
    return _youtubejs_resolver_dir() / "node_modules" / "youtubei.js"


atexit.register(_stop_worker)

# As ações viram funções deste módulo (``youtubejs_runtime.comments_page(...)``).
from .youtubejs_actions import *  # noqa: E402,F401,F403
