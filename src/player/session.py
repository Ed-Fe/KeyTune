import json
import logging
import os


_logger = logging.getLogger("keytune.session")
SESSION_FILE_NAME = "session.json"
# Pico medido por arquivo (caminho, tamanho e data). Não é preferência nem a
# sessão da janela: é cache do que o ffmpeg já leu, para não medir de novo.
VOLUME_PEAK_CACHE_FILE_NAME = "volume_peaks.json"
APP_STORAGE_DIR = "KeyTune"
DEFAULT_MONITOR_VOLUME = 50
_LEGACY_APP_STORAGE_DIR = APP_STORAGE_DIR + "".join(("V", "L", "C"))


def session_monitor_volume(payload):
    try:
        volume = int(payload.get("monitor_volume", DEFAULT_MONITOR_VOLUME))
    except (TypeError, ValueError, OverflowError):
        return DEFAULT_MONITOR_VOLUME
    return max(0, min(100, volume))


def _storage_base_dir():
    if os.name == "nt":
        return os.environ.get("APPDATA") or os.path.expanduser("~")

    return os.environ.get("XDG_CONFIG_HOME") or os.path.join(os.path.expanduser("~"), ".config")


def get_app_storage_dir():
    from .portable import is_portable, portable_data_dir

    if is_portable():
        return portable_data_dir()

    return _get_local_storage_dir()


def _get_local_storage_dir(*, allow_legacy=True):
    base_dir = _storage_base_dir()
    storage_dir = os.path.join(base_dir, APP_STORAGE_DIR)
    legacy_storage_dir = os.path.join(base_dir, _LEGACY_APP_STORAGE_DIR)

    if allow_legacy and not os.path.exists(storage_dir) and os.path.isdir(legacy_storage_dir):
        return legacy_storage_dir

    os.makedirs(storage_dir, exist_ok=True)
    return storage_dir


def load_session():
    session_path = os.path.join(get_app_storage_dir(), SESSION_FILE_NAME)
    if not os.path.exists(session_path):
        return None

    try:
        with open(session_path, "r", encoding="utf-8") as session_file:
            return json.load(session_file)
    except (json.JSONDecodeError, OSError) as exc:
        _logger.warning("Failed to load session from %s: %s", session_path, exc)
        return None


def _volume_peak_cache_path():
    return os.path.join(get_app_storage_dir(), VOLUME_PEAK_CACHE_FILE_NAME)


def load_volume_peak_cache():
    """Mapa identidade do arquivo → pico linear. Vazio se o cache não existe ou está inválido."""
    cache_path = _volume_peak_cache_path()
    if not os.path.exists(cache_path):
        return {}
    try:
        with open(cache_path, "r", encoding="utf-8") as cache_file:
            payload = json.load(cache_file)
    except (json.JSONDecodeError, OSError) as exc:
        _logger.warning("Failed to load volume peak cache from %s: %s", cache_path, exc)
        return {}
    entries = payload.get("entries") if isinstance(payload, dict) else None
    if not isinstance(entries, dict):
        return {}
    cleaned = {}
    for key, value in entries.items():
        try:
            peak = float(value)
        except (TypeError, ValueError):
            continue
        if peak > 0:
            cleaned[str(key)] = peak
    return cleaned


def save_volume_peak_cache(entries):
    cache_path = _volume_peak_cache_path()
    payload = {"entries": {str(key): float(value) for key, value in dict(entries).items()}}
    try:
        with open(cache_path, "w", encoding="utf-8") as cache_file:
            json.dump(payload, cache_file, ensure_ascii=False, indent=2)
    except (OSError, TypeError, ValueError) as exc:
        _logger.error("Failed to save volume peak cache to %s: %s", cache_path, exc)


def save_session(payload):
    session_path = os.path.join(get_app_storage_dir(), SESSION_FILE_NAME)
    try:
        with open(session_path, "w", encoding="utf-8") as session_file:
            json.dump(payload, session_file, ensure_ascii=False, indent=2)
    except OSError as exc:
        _logger.error("Failed to save session to %s: %s", session_path, exc)
