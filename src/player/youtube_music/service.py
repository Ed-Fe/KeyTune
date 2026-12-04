import json
import os
import tempfile
import threading

from .auth import (
    YTMUSIC_BROWSER_AUTH_FILE_NAME,
    account_index_from_headers,
    auth_headers_have_login_info,
    export_cookies_from_browser,
    get_browser_auth_file_path,
    get_browser_auth_cookie_file_path,
    harden_sensitive_file_permissions,
    prepare_browser_auth_input,
    read_auth_file_text,
    sanitize_sensitive_text,
    summarize_auth_input,
    write_browser_auth_cookie_file,
)
from .audio_tracks import yt_dlp_selector_for_playback
from .browser_login import BrowserLoginSession, cleanup_leftover_login_profiles
from .client_provider import YouTubeMusicClientProvider
from .content_locale import content_region
from .dependencies import import_ytmusicapi_module
from .feedback_manager import YouTubeMusicFeedbackManager
from .live_streams import LiveNotStartedError
from .library_manager import YouTubeMusicLibraryManager
from .playlists import (
    build_playlist_source as build_playlist_source_fn,
    build_watch_url as build_watch_url_fn,
    extract_video_id_from_text,
    is_youtube_music_media as is_youtube_music_media_fn,
)
from .stream_cache import YouTubeMusicStreamCache, normalize_media_path
from .streams import ResolvedStreamPlayback, resolve_stream_playback as resolve_music_stream_playback
from ..log import get_logger
from ..i18n import _


_logger = get_logger(__name__)

# O cliente que abre vídeos com restrição de idade quando a conta está conectada.
_ACCOUNT_STREAM_PLAYBACK_PROFILE = "web_safari"

# Quantas contas Google da mesma sessão o KeyTune procura ao conectar.
_MAX_SESSION_ACCOUNTS = 6


class YouTubeMusicAuthValidationError(RuntimeError):
    def __init__(self, message, *, should_disconnect):
        super().__init__(message)
        self.should_disconnect = bool(should_disconnect)


class InvalidYouTubeMusicAuthError(YouTubeMusicAuthValidationError):
    def __init__(self, message=None):
        if message is None:
            message = _("A autenticação salva do YouTube não é mais válida.")
        super().__init__(message, should_disconnect=True)


class TemporaryYouTubeMusicAuthError(YouTubeMusicAuthValidationError):
    def __init__(self, message=None):
        if message is None:
            message = _("Não foi possível validar a autenticação do YouTube agora.")
        super().__init__(message, should_disconnect=False)


class _SignedOutSessionError(RuntimeError):
    """O YouTube recebeu os cookies e respondeu como a um visitante."""


class YouTubeMusicDependencyUnavailableError(YouTubeMusicAuthValidationError):
    is_dependency_unavailable = True

    def __init__(self, message=None):
        if message is None:
            message = _(
                "Os recursos adicionais do YouTube Music não estão disponíveis. "
                "Ative ou atualize os recursos adicionais e tente novamente."
            )
        super().__init__(message, should_disconnect=False)


_INVALID_YOUTUBE_MUSIC_AUTH_ERROR_MARKERS = (
    "authentication",
    "authorization",
    "cookie",
    "credential",
    "credentials",
    "logged in",
    "login",
    "sign in",
    "unauthorized",
    "forbidden",
    "401",
    "403",
    "sapisidhash",
    "x-goog-authuser",
    "__secure-3papisid",
)


def _error_chain_messages(error):
    messages = []
    current_error = error
    visited_error_ids = set()
    while current_error is not None and id(current_error) not in visited_error_ids:
        visited_error_ids.add(id(current_error))
        messages.append(f"{type(current_error).__name__}: {current_error}")
        current_error = getattr(current_error, "__cause__", None) or getattr(current_error, "__context__", None)
    return messages


def _describe_error_for_log(error):
    """O erro e o que o causou, com os valores sensíveis mascarados."""
    return sanitize_sensitive_text(" <- ".join(_error_chain_messages(error)), max_length=1000)


def _is_probably_invalid_saved_auth_error(error):
    normalized_message = " ".join(_error_chain_messages(error)).casefold()
    return any(marker in normalized_message for marker in _INVALID_YOUTUBE_MUSIC_AUTH_ERROR_MARKERS)


def _is_signed_out_error(error):
    return isinstance(error, _SignedOutSessionError) or _is_probably_invalid_saved_auth_error(error)


def _logged_in_state(response):
    """``True``/``False`` conforme o YouTube declara na resposta; ``None`` quando não declara."""
    try:
        for service in response["responseContext"]["serviceTrackingParams"]:
            for param in service.get("params") or []:
                if param.get("key") == "logged_in":
                    return str(param.get("value")) == "1"
    except (KeyError, TypeError, AttributeError):
        pass
    return None


def _fetch_account_info(client):
    """Dados da conta conectada, sem recusar cookies bons por causa do menu da conta.

    ``get_account_info`` do ytmusicapi falha quando o menu vem em outro formato
    (conta sem canal, layout novo). Nesse caso vale o que o próprio YouTube diz
    na resposta: conectado, a conta é aceita sem nome; desconectado, os cookies
    já não servem.
    """
    try:
        return client.get_account_info()
    except (KeyError, IndexError, TypeError) as error:
        try:
            logged_in = _logged_in_state(client._send_request("account/account_menu", {}))
        except Exception:
            raise error from None
        if logged_in is None:
            raise
        if not logged_in:
            raise _SignedOutSessionError(
                _(
                    "O YouTube recebeu os cookies, mas respondeu como se ninguém estivesse conectado. "
                    "Eles já venceram ou foram trocados pelo navegador depois da exportação. "
                    "Exporte de novo por uma janela anônima e feche essa janela logo em seguida."
                )
            ) from error
        _logger.warning("YouTube Music account menu not recognised; accepting the logged-in session: %s", error)
        return {"accountName": "", "channelHandle": None, "accountPhotoUrl": ""}


def _is_missing_youtube_music_library_error(error):
    current_error = error
    visited_error_ids = set()
    while current_error is not None and id(current_error) not in visited_error_ids:
        visited_error_ids.add(id(current_error))
        if isinstance(current_error, ModuleNotFoundError) and str(
            getattr(current_error, "name", "") or ""
        ).casefold() in {"ytmusicapi", "requests"}:
            return True
        current_error = getattr(current_error, "__cause__", None) or getattr(current_error, "__context__", None)
    return False


class YouTubeMusicService:
    """Facade that orchestrates YouTube Music operations.

    Delegates to focused helper classes for client management, stream
    caching, library browsing, and feedback/history actions while
    exposing the same public interface consumed by the frame mixins
    and tests.
    """

    _STREAM_CACHE_TTL_SECONDS = 300
    _STREAM_CACHE_EXPIRY_SAFETY_MARGIN_SECONDS = 30
    _HOME_ROWS_PLAYLIST_DISCOVERY_LIMIT = 30

    def __init__(self, feedback_store=None):
        self._client_provider = YouTubeMusicClientProvider()
        self._stream_cache_manager = YouTubeMusicStreamCache()
        self._stream_playback_profile = "visionos"
        self._account_info = None
        self._background_feedback_sync_lock = threading.Lock()
        self._background_feedback_sync_running = False

        # Library and feedback managers use late-binding lambdas so that
        # unittest.mock.patch on *this* module's names (e.g. get_client,
        # import_ytmusicapi_module) is picked up at call time.
        self._feedback = YouTubeMusicFeedbackManager(
            get_client_fn=lambda **kw: self.get_client(**kw),
            import_module_fn=lambda **kw: import_ytmusicapi_module(**kw),
            feedback_store=feedback_store,
        )
        self._library = YouTubeMusicLibraryManager(
            get_client_fn=lambda **kw: self.get_client(**kw),
            build_watch_url_fn=lambda video_id, playlist_id=None: self.build_watch_url(video_id, playlist_id=playlist_id),
            feedback_items_fn=lambda items: self._feedback.observe_feedback_items(items),
        )

    # -- Compatibility property ------------------------------------------------
    # Tests inspect ``service._stream_cache`` (the raw dict) directly.

    @property
    def _stream_cache(self):
        return self._stream_cache_manager._cache

    @_stream_cache.setter
    def _stream_cache(self, value):
        self._stream_cache_manager._cache = value

    @property
    def _stream_cache_lock(self):
        return self._stream_cache_manager._lock

    @property
    def _stream_prefetch_in_progress(self):
        return self._stream_cache_manager._prefetch_in_progress

    # -- Auth file paths -------------------------------------------------------

    @property
    def browser_auth_file_path(self):
        return get_browser_auth_file_path()

    @property
    def token_file_path(self):
        return self.browser_auth_file_path

    @property
    def browser_auth_cookie_file_path(self):
        return get_browser_auth_cookie_file_path()

    # -- Auth state ------------------------------------------------------------

    def has_saved_browser_auth(self):
        return os.path.isfile(self.browser_auth_file_path)

    def has_saved_auth(self):
        return self.has_saved_browser_auth()

    def is_authenticated(self):
        if not self.has_saved_browser_auth():
            return False

        try:
            self.validate_saved_authentication()
        except Exception:
            self.clear_client_cache()
            return False

        return True

    def validate_saved_authentication(self):
        if not self.has_saved_browser_auth():
            return False

        self.get_account_info()
        return True

    def clear_client_cache(self):
        self._client_provider.clear_cache()
        self._feedback.clear_cache()
        self._account_info = None
        self._stream_cache_manager.clear()

    # -- Stream cache (delegated) ----------------------------------------------

    def _normalize_stream_cache_key(self, media_path):
        return normalize_media_path(media_path)

    def get_cached_stream_url(self, media_path):
        return self._stream_cache_manager.get_cached_stream_url(media_path)

    def get_cached_stream_playback(self, media_path):
        return self._stream_cache_manager.get_cached_stream_playback(media_path)

    def invalidate_cached_stream(self, media_path):
        return self._stream_cache_manager.invalidate(media_path)

    def _cache_stream_playback(self, media_path, resolved_playback):
        return self._stream_cache_manager.cache_stream_playback(media_path, resolved_playback)

    def _stream_cache_ttl_seconds(self, stream_url):
        return self._stream_cache_manager._cache_ttl_seconds(stream_url)

    def prefetch_stream_url(self, media_path):
        return self._stream_cache_manager.prefetch_stream_url(
            media_path,
            resolve_fn=self._resolve_stream_playback_uncached,
        )

    def resolve_stream_url(self, media_path):
        return self.resolve_stream_playback(media_path).stream_url

    def resolve_stream_playback(self, media_path, *, prefer_video=False):
        return self._stream_cache_manager.resolve_stream_playback(
            media_path,
            resolve_fn=lambda path: self._resolve_stream_playback_uncached(path, prefer_video=prefer_video),
        )

    def _resolve_stream_playback_uncached(self, media_path, *, prefer_video=False):
        audio_track = yt_dlp_selector_for_playback(media_path)
        try:
            return resolve_music_stream_playback(
                media_path,
                use_account_cookies=False,
                anonymous_player_client=self._stream_playback_profile,
                prefer_video=prefer_video,
                audio_track=audio_track,
            )
        except LiveNotStartedError:
            raise
        except Exception as anonymous_error:
            if not self.has_saved_auth():
                raise
            # Vídeos com restrição de idade só abrem com a conta: o YouTube recusa o
            # cliente anônimo, e o da conta (com os cookies) devolve o vídeo com áudio e imagem.
            _logger.info("Anonymous stream resolution failed; retrying with the connected account")
            try:
                return resolve_music_stream_playback(
                    media_path,
                    use_account_cookies=True,
                    anonymous_player_client=_ACCOUNT_STREAM_PLAYBACK_PROFILE,
                    allow_youtubejs=False,
                    prefer_video=prefer_video,
                    audio_track=audio_track,
                )
            except Exception:
                raise anonymous_error

    def clear_stream_cache(self):
        """Esquece os streams já resolvidos, para valer uma nova escolha de faixa de áudio."""
        self._stream_cache_manager.clear()

    def resolve_analysis_fallback(self, media_path):
        """Resolve a fresh alternative for analysis without changing playback preferences."""
        return resolve_music_stream_playback(
            media_path,
            use_account_cookies=False,
            anonymous_player_client=self._stream_playback_profile,
            allow_youtubejs=False,
        )

    def advance_stream_playback_after_http_403(self):
        if self._stream_playback_profile == "visionos":
            self._stream_playback_profile = "web_embedded"
            # Replace the manager so a prefetch from the previous profile cannot
            # repopulate the cache after the session changes profile.
            self._stream_cache_manager = YouTubeMusicStreamCache()
            _logger.warning("YouTube Music stream playback switched to web_embedded for this session")
            return "web_embedded"

        return ""

    def _reset_stream_playback_mode(self):
        self._stream_playback_profile = "visionos"
        self._stream_cache_manager = YouTubeMusicStreamCache()

    # -- Disconnect / connect --------------------------------------------------

    def disconnect(self):
        self.clear_client_cache()
        self._feedback.clear_active_account()
        self._reset_stream_playback_mode()
        removed = False
        try:
            os.remove(self.browser_auth_file_path)
            removed = True
        except FileNotFoundError:
            pass
        try:
            os.remove(self.browser_auth_cookie_file_path)
            removed = True
        except FileNotFoundError:
            pass
        _logger.info("YouTube Music disconnected (auth files removed=%s)", removed)
        # Um login pelo navegador do KeyTune interrompido pode ter deixado um perfil
        # com a sessão do Google; ao desconectar, nada disso deve sobrar. Apagar
        # pode levar alguns segundos (novas tentativas), então vai numa thread.
        threading.Thread(
            target=cleanup_leftover_login_profiles,
            name="ytmusic-login-cleanup",
            daemon=True,
        ).start()
        return removed

    def save_browser_auth(self, headers_raw=None, source_file_path=None):
        try:
            return self._save_browser_auth(headers_raw=headers_raw, source_file_path=source_file_path)
        except Exception as error:
            # É o registro que se pede a quem não consegue conectar: o motivo
            # da recusa e o que veio na entrada, sem os valores dos cookies.
            _logger.warning(
                "YouTube Music connection refused: %s | input: %s",
                _describe_error_for_log(error),
                self._summarize_connection_input(headers_raw, source_file_path),
            )
            raise

    @staticmethod
    def _summarize_connection_input(headers_raw, source_file_path):
        try:
            if source_file_path:
                return summarize_auth_input(read_auth_file_text(source_file_path))
            return summarize_auth_input(headers_raw)
        except Exception as error:
            return f"unreadable ({type(error).__name__})"

    def _save_browser_auth(self, headers_raw=None, source_file_path=None):
        target_path = self.browser_auth_file_path
        target_cookie_file_path = self.browser_auth_cookie_file_path

        normalized_headers_raw = ""
        raw_auth_input = ""
        source_name = "texto colado"
        if source_file_path:
            normalized_source_file_path = os.path.abspath(os.path.normpath(str(source_file_path or "").strip()))
            if not normalized_source_file_path or not os.path.isfile(normalized_source_file_path):
                raise RuntimeError(_("Selecione um arquivo válido de browser.json, JSON de cookies ou cookies.txt."))
            raw_auth_input = read_auth_file_text(normalized_source_file_path)
            source_name = os.path.basename(normalized_source_file_path)
            normalized_headers_raw = prepare_browser_auth_input(
                raw_auth_input,
                source_name=source_name,
            )
        else:
            raw_auth_input = str(headers_raw or "")
            normalized_headers_raw = prepare_browser_auth_input(raw_auth_input, source_name=source_name)

        if not normalized_headers_raw:
            raise RuntimeError(
                _("Cole os dados de conexão do navegador ou selecione um arquivo válido de browser.json, JSON de cookies ou cookies.txt.")
            )

        target_dir = os.path.dirname(target_path)
        os.makedirs(target_dir, exist_ok=True)
        ytmusicapi = import_ytmusicapi_module()
        with tempfile.TemporaryDirectory(prefix="ytmusic_auth_", dir=target_dir) as staging_dir:
            staged_auth_path = os.path.join(staging_dir, YTMUSIC_BROWSER_AUTH_FILE_NAME)
            staged_cookie_path = os.path.join(staging_dir, "ytmusic_cookies.txt")

            ytmusicapi.setup(filepath=staged_auth_path, headers_raw=normalized_headers_raw)
            if not os.path.isfile(staged_auth_path) or os.path.getsize(staged_auth_path) == 0:
                raise RuntimeError(_("Não foi possível preparar a autenticação do YouTube."))

            written_cookie_path = write_browser_auth_cookie_file(
                raw_auth_input,
                staged_cookie_path,
                source_name=source_name,
                fallback_headers_raw=normalized_headers_raw,
            )
            if not written_cookie_path:
                raise RuntimeError(_("A autenticação informada não contém cookies válidos do YouTube."))

            candidate_client = ytmusicapi.YTMusic(staged_auth_path)
            has_login_info = auth_headers_have_login_info(normalized_headers_raw)
            try:
                account_info = _fetch_account_info(candidate_client)
            except Exception as error:
                if has_login_info or not _is_signed_out_error(error):
                    raise
                raise RuntimeError(
                    _(
                        "Os cookies informados não trazem o LOGIN_INFO, e sem ele o YouTube não reconhece a conta. "
                        "Isso acontece ao copiar os cookies pelo console do navegador ou com um exportador "
                        "que deixa de fora os cookies protegidos. "
                        "Exporte todos os cookies de youtube.com em um arquivo cookies.txt."
                    )
                ) from error
            if not isinstance(account_info, dict):
                raise RuntimeError(_("A resposta da conta do YouTube veio em formato inválido."))
            if not has_login_info:
                _logger.warning("YouTube Music cookies saved without LOGIN_INFO (source=%s)", source_name)

            harden_sensitive_file_permissions(staged_auth_path)
            harden_sensitive_file_permissions(staged_cookie_path)
            os.replace(staged_auth_path, target_path)
            os.replace(staged_cookie_path, target_cookie_file_path)

        self.clear_client_cache()
        self._account_info = account_info
        self._feedback.set_active_account(account_info)
        self._reset_stream_playback_mode()
        _logger.info(
            "YouTube Music browser auth saved (source=%s) | input: %s",
            source_name,
            summarize_auth_input(raw_auth_input),
        )
        return target_path

    # -- Contas da sessão -----------------------------------------------------

    def _read_saved_browser_auth_headers(self):
        with open(self.browser_auth_file_path, "r", encoding="utf-8") as auth_file:
            headers = json.load(auth_file)
        if not isinstance(headers, dict):
            raise RuntimeError(_("A autenticação salva do YouTube não é mais válida."))
        return headers

    @staticmethod
    def _headers_for_account(headers, account_index):
        selected = {key: value for key, value in headers.items() if str(key).lower() != "x-goog-authuser"}
        selected["x-goog-authuser"] = str(int(account_index))
        return selected

    def saved_account_index(self):
        """O índice da conta Google em uso na sessão salva."""
        try:
            return account_index_from_headers(self._read_saved_browser_auth_headers())
        except (OSError, ValueError, RuntimeError):
            return 0

    def saved_auth_has_login_info(self):
        """``False`` quando a sessão salva não traz o ``LOGIN_INFO``; na dúvida, ``True``."""
        try:
            return auth_headers_have_login_info(self._read_saved_browser_auth_headers())
        except (OSError, ValueError, RuntimeError):
            return True

    def list_session_accounts(self):
        """``[(índice, nome)]`` das contas Google conectadas na sessão salva.

        Um navegador com várias contas Google manda os cookies de todas, e o
        ``X-Goog-AuthUser`` diz qual delas responde. O YouTube responde como
        desconectado a um índice que não existe, e a lista para aí.
        """
        headers = self._read_saved_browser_auth_headers()
        ytmusicapi = import_ytmusicapi_module()
        accounts = []
        for account_index in range(_MAX_SESSION_ACCOUNTS):
            try:
                account_info = _fetch_account_info(
                    ytmusicapi.YTMusic(self._headers_for_account(headers, account_index))
                )
            except Exception as error:
                _logger.debug(
                    "YouTube Music session accounts end at index %s: %s",
                    account_index,
                    _describe_error_for_log(error),
                )
                break
            name = str(account_info.get("accountName") or account_info.get("channelHandle") or "").strip()
            accounts.append((account_index, name or _("Conta {number}").format(number=account_index + 1)))
        return accounts

    def select_session_account(self, account_index):
        """Passa a usar outra conta Google da mesma sessão; devolve o nome dela."""
        headers = self._headers_for_account(self._read_saved_browser_auth_headers(), account_index)
        account_info = _fetch_account_info(import_ytmusicapi_module().YTMusic(headers))

        target_path = self.browser_auth_file_path
        staged_path = target_path + ".tmp"
        with open(staged_path, "w", encoding="utf-8") as auth_file:
            json.dump(headers, auth_file, ensure_ascii=True, indent=4, sort_keys=True)
        harden_sensitive_file_permissions(staged_path)
        os.replace(staged_path, target_path)

        self.clear_client_cache()
        self._account_info = account_info
        self._feedback.set_active_account(account_info)
        _logger.info("YouTube Music session account switched (index=%s)", int(account_index))
        return self.get_connected_account_name()

    def save_browser_auth_from_browser(self, browser_name: str) -> str:
        """Exporta cookies diretamente do navegador instalado e salva a autenticação.

        Para qualquer navegador não reconhecido, o chamador deve usar
        :meth:`save_browser_auth` com arquivo ou texto manual.

        Args:
            browser_name: Identificador do navegador (chave yt-dlp).

        Returns:
            Caminho do arquivo ``ytmusic_browser.json`` gerado.

        Raises:
            RuntimeError: Se o navegador não for suportado, o yt-dlp não
                          estiver disponível, ou a exportação falhar.
        """
        _logger.info("YouTube Music browser auth export requested (browser=%s)", browser_name)
        saved_path = self._save_browser_auth_from_exported_cookies(
            lambda exported_cookie_path: export_cookies_from_browser(browser_name, exported_cookie_path),
            source=browser_name,
        )
        _logger.info(
            "YouTube Music browser auth from browser saved (browser=%s, path=%s)",
            browser_name,
            saved_path,
        )
        return saved_path

    def start_keytune_login(self) -> BrowserLoginSession:
        """Prepara o login pelo navegador do KeyTune (perfil temporário).

        Quem chama roda ``session.wait_for_sign_in()`` (a pessoa entra na conta e
        fecha a janela, fora da fila do YouTube Music) e depois
        :meth:`save_browser_auth_from_keytune_login`, que apaga o perfil.

        Raises:
            RuntimeError: Nenhum navegador compatível foi encontrado.
        """
        _logger.info("YouTube Music sign-in through KeyTune's browser requested")
        return BrowserLoginSession()

    def save_browser_auth_from_keytune_login(self, session: BrowserLoginSession) -> str:
        """Lê os cookies do perfil do login (headless), salva-os e apaga o perfil.

        Raises:
            BrowserLoginCancelledError: A janela foi fechada sem entrar na conta.
            RuntimeError: A leitura falhou.
        """
        try:
            saved_path = self._save_browser_auth_from_exported_cookies(
                session.export_cookies,
                source="keytune-browser-login",
            )
        finally:
            session.close()
        _logger.info("YouTube Music browser auth from KeyTune's browser saved (path=%s)", saved_path)
        return saved_path

    def _save_browser_auth_from_exported_cookies(self, export, *, source):
        """Roda ``export(caminho)`` numa pasta temporária e salva os cookies gerados."""
        with tempfile.TemporaryDirectory(prefix="keytune_browser_auth_") as temp_dir:
            exported_cookie_path = os.path.join(temp_dir, "cookies.txt")
            try:
                export(exported_cookie_path)
            except Exception as error:
                _logger.warning(
                    "YouTube Music cookie export failed (source=%s): %s",
                    source,
                    _describe_error_for_log(error),
                )
                raise
            raw_cookie_content = read_auth_file_text(exported_cookie_path)
            return self.save_browser_auth(headers_raw=raw_cookie_content)

    # -- Account info ----------------------------------------------------------

    def get_account_info(self):
        if self._account_info is not None:
            return self._account_info

        try:
            client = self.get_client()
            account_info = _fetch_account_info(client)
        except Exception as exc:
            _logger.warning("Failed to retrieve YouTube Music account info: %s", _describe_error_for_log(exc))
            self.clear_client_cache()
            if _is_missing_youtube_music_library_error(exc):
                raise YouTubeMusicDependencyUnavailableError() from exc
            if _is_probably_invalid_saved_auth_error(exc):
                raise InvalidYouTubeMusicAuthError() from exc
            raise TemporaryYouTubeMusicAuthError() from exc

        if not isinstance(account_info, dict):
            raise TemporaryYouTubeMusicAuthError(
                _("A resposta da conta do YouTube veio em formato inválido.")
            )

        self._account_info = account_info
        _logger.debug(
            "YouTube Music account info retrieved: %s",
            str(account_info.get("accountName") or account_info.get("channelHandle") or "(unknown)"),
        )
        return account_info

    def get_connected_account_name(self):
        account_info = self.get_account_info()
        return str(
            account_info.get("accountName")
            or account_info.get("channelHandle")
            or _("Conta do YouTube Music")
        ).strip()

    # -- Client factory (delegated) --------------------------------------------

    def get_client(self, *, require_auth=True):
        ytmusicapi = import_ytmusicapi_module()
        return self._client_provider.get_client(
            ytmusicapi_module=ytmusicapi,
            require_auth=require_auth,
            auth_file_path=self.browser_auth_file_path,
            has_saved_auth=self.has_saved_browser_auth(),
            location=content_region(),
        )

    # -- Library (delegated) ---------------------------------------------------

    def search(self, query, *, search_scope):
        return self._library.search(query, search_scope=search_scope)

    def fetch_search_page(self, query, *, search_scope, start=0, count=None):
        return self._library.fetch_search_page(query, search_scope=search_scope, start=start, count=count)

    def fetch_browse_page(self, result, *, section_id="", start=0, count=20):
        return self._library.fetch_browse_page(result, section_id=section_id, start=start, count=count)

    def get_youtube_playlist_content(self, playlist_id, fallback_title=""):
        return self._library.get_youtube_playlist_content(playlist_id, fallback_title)

    def get_charts(self, country_code):
        return self._library.get_charts(country_code)

    def get_mood_categories(self):
        return self._library.get_mood_categories()

    def get_mood_playlists(self, params, *, badge=None):
        if badge is None:
            badge = _("Mood ou gênero")
        return self._library.get_mood_playlists(params, badge=badge)

    def fetch_liked_songs_page(self, start=0, count=20):
        return self._library.fetch_liked_songs_page(start=start, count=count)

    def get_history(self):
        return self._library.get_history()

    def get_user_library_playlists(self, *, limit=None):
        return self._library.get_user_library_playlists(limit=limit)

    def get_personalized_mixes(self, *, limit=None):
        return self._library.get_personalized_mixes(limit=limit)

    def get_home_sections(self, *, limit=None):
        """As fileiras do início do YouTube Music: ``[(título, [resultados])]``."""
        has_saved_auth = self.has_saved_browser_auth()
        try:
            return self._library.get_home_sections(limit=limit, require_auth=has_saved_auth)
        except Exception:
            if not has_saved_auth:
                raise
            _logger.warning("Authenticated YouTube Music home failed; retrying with the public client.")
            return self._library.get_home_sections(limit=limit, require_auth=False)

    def get_library_playlists(self):
        return self._library.get_library_playlists()

    def get_playlist_content(self, playlist_id, fallback_title="", *, require_auth=False):
        if require_auth and self.has_saved_browser_auth():
            try:
                self.sync_account_feedback()
            except Exception as exc:
                _logger.debug("YouTube Music feedback sync before playlist load failed: %s", exc)
        content = self._library.get_playlist_content(playlist_id, fallback_title, require_auth=require_auth)
        if require_auth and self.has_saved_browser_auth():
            return self._filter_disliked_playlist_content(content)
        return content

    def get_radio_content(
        self,
        video_id,
        fallback_title=None,
        *,
        limit=50,
        exclude_video_ids=None,
        continue_playlist_id=None,
    ):
        if fallback_title is None:
            fallback_title = _("Conteúdo relacionado")
        has_saved_auth = self.has_saved_browser_auth()
        if has_saved_auth:
            # Refresh account ratings in the background so creating a radio or
            # loading related tracks does not block on 3 extra sequential API calls.
            self._schedule_account_feedback_sync()

        combined_exclusions = {
            str(candidate or "").strip()
            for candidate in (exclude_video_ids or ())
            if str(candidate or "").strip()
        }
        if has_saved_auth:
            combined_exclusions.update(self._feedback.disliked_video_ids())

        try:
            content = self._library.get_radio_content(
                video_id,
                fallback_title,
                limit=limit,
                exclude_video_ids=combined_exclusions,
                continue_playlist_id=continue_playlist_id,
                require_auth=has_saved_auth,
            )
        except Exception:
            if not has_saved_auth:
                raise
            _logger.warning("Authenticated YouTube Music radio failed; retrying with the public client.")
            content = self._library.get_radio_content(
                video_id,
                fallback_title,
                limit=limit,
                exclude_video_ids=combined_exclusions,
                continue_playlist_id=continue_playlist_id,
                require_auth=False,
            )
        if has_saved_auth:
            return self._filter_disliked_playlist_content(content)
        return content

    def _filter_disliked_playlist_content(self, content):
        if content is None:
            return content

        kept_urls = []
        kept_labels = []
        labels = list(getattr(content, "item_labels", None) or [])
        for index, item_url in enumerate(getattr(content, "item_urls", None) or []):
            video_id = extract_video_id_from_text(item_url)
            if video_id and self._feedback.is_media_disliked(item_url):
                continue
            kept_urls.append(item_url)
            kept_labels.append(labels[index] if index < len(labels) else "")

        if len(kept_urls) == len(getattr(content, "item_urls", None) or []):
            return content

        return type(content)(
            playlist_id=content.playlist_id,
            title=content.title,
            item_urls=kept_urls,
            item_labels=kept_labels,
        )

    # -- Feedback / history (delegated) ----------------------------------------

    def save_search_result(self, search_result):
        return self._feedback.save_search_result(search_result)

    def get_media_feedback_status(self, media_path, force_refresh=False):
        return self._feedback.get_media_feedback_status(media_path, force_refresh=force_refresh)

    def _schedule_account_feedback_sync(self):
        if not self.has_saved_browser_auth() or not self._feedback.should_sync_account_feedback():
            return
        with self._background_feedback_sync_lock:
            if self._background_feedback_sync_running:
                return
            self._background_feedback_sync_running = True

        def worker():
            try:
                self.sync_account_feedback()
            except Exception as exc:
                _logger.debug("YouTube Music background feedback sync failed: %s", exc)
            finally:
                with self._background_feedback_sync_lock:
                    self._background_feedback_sync_running = False

        threading.Thread(target=worker, daemon=True, name="ytmusic-feedback-sync").start()

    def sync_account_feedback(self, force=False):
        return self._feedback.sync_account_feedback(force=force)

    def is_media_disliked(self, media_path):
        return self._feedback.is_media_disliked(media_path)

    def observe_feedback_items(self, items):
        self._feedback.observe_feedback_items(items)

    def rate_media_feedback(self, media_path, rating):
        return self._feedback.rate_media_feedback(media_path, rating)

    def report_playback_to_history(self, media_path):
        return self._feedback.report_playback_to_history(media_path)

    def add_tracks_to_playlist(self, playlist_id, video_ids):
        return self._library.add_tracks_to_playlist(playlist_id, video_ids)

    def remove_tracks_from_playlist(self, playlist_id, video_ids):
        return self._library.remove_tracks_from_playlist(playlist_id, video_ids)

    def create_playlist(self, title, *, description="", privacy_status="PRIVATE", video_ids=None):
        return self._library.create_playlist(
            title,
            description=description,
            privacy_status=privacy_status,
            video_ids=video_ids,
        )

    def delete_playlist(self, playlist_id):
        return self._library.delete_playlist(playlist_id)

    # -- Static helpers --------------------------------------------------------

    def build_watch_url(self, video_id, playlist_id=None):
        return build_watch_url_fn(video_id, playlist_id=playlist_id)

    def build_playlist_source(self, playlist_id):
        return build_playlist_source_fn(playlist_id)

    @staticmethod
    def is_youtube_music_media(media_path):
        return is_youtube_music_media_fn(media_path)
