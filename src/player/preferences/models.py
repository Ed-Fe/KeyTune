from dataclasses import dataclass, field

from ..audio_output import is_selectable_audio_output_device_id, normalize_audio_output_device_id
from ..monitor_output import wasapi_endpoint_id
from ..constants import (
    AUTODJ_BEAT_COUNTS,
    AUTODJ_PROFILES,
    DEFAULT_AUTODJ_BEATS,
    DEFAULT_AUTODJ_ENABLED,
    DEFAULT_AUTODJ_OPTIONAL_RESOURCES_CONFIRMED,
    DEFAULT_AUTODJ_PROFILE,
    DEFAULT_AUTODJ_TRANSITION_SOUNDS_ENABLED,
    DEFAULT_ANNOUNCEMENTS_ENABLED,
    DEFAULT_CONFIRM_ON_EXIT,
    DEFAULT_CROSSFADE_ON_MANUAL_TRACK_CHANGE,
    DEFAULT_CROSSFADE_SECONDS,
    DEFAULT_DISABLE_VIDEO_OUTPUT,
    DEFAULT_LOGGING_ENABLED,
    DEFAULT_LOGGING_LEVEL,
    DEFAULT_NEW_PLAYLIST_SHUFFLE,
    DEFAULT_OPEN_KEYTUBE_ON_STARTUP,
    DEFAULT_PLAY_OPENED_FILES_ALONE,
    DEFAULT_QUICK_PLAYER_ENABLED,
    DEFAULT_REMEMBER_LAST_FOLDER,
    DEFAULT_REMEMBER_WINDOW_SIZE,
    DEFAULT_RESTORE_SESSION_ON_STARTUP,
    DEFAULT_SMART_LIBRARY_CACHE_LIMIT,
    DEFAULT_SMART_LIBRARY_ENABLED,
    DEFAULT_SMART_LIBRARY_HISTORY_ENABLED,
    DEFAULT_SMART_LIBRARY_HISTORY_LIMIT,
    DEFAULT_SMART_LIBRARY_INDEX_OPENED_FOLDERS,
    DEFAULT_SMART_LIBRARY_RESUME_EDGE_SECONDS,
    DEFAULT_SMART_LIBRARY_RESUME_ENABLED,
    DEFAULT_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
    DEFAULT_VOLUME,
    DEFAULT_YOUTUBE_MUSIC_AUTO_UPDATE_DEPENDENCIES,
    DEFAULT_AUTOPLAY_NEXT,
    DEFAULT_YOUTUBE_MUSIC_AUTOPLAY_RELATED,
    DEFAULT_YOUTUBE_MUSIC_DEPENDENCY_UPDATE_INTERVAL_HOURS,
    DEFAULT_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
    DEFAULT_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
    DEFAULT_YOUTUBE_MUSIC_MANAGE_DEPENDENCIES,
    DEFAULT_YOUTUBE_MUSIC_SAVE_HISTORY,
    DEFAULT_SPONSORBLOCK_CATEGORIES,
    DEFAULT_SPONSORBLOCK_CONTRIBUTE,
    DEFAULT_SPONSORBLOCK_ENABLED,
    DEFAULT_UPDATE_CHANNEL,
    SPONSORBLOCK_CATEGORIES,
    SPONSORBLOCK_MODE_SKIP,
    SPONSORBLOCK_MODES,
    DEFAULT_YOUTUBE_MUSIC_USE_NIGHTLY_YT_DLP,
    DEFAULT_YOUTUBE_MUSIC_USE_YOUTUBEJS,
    DEFAULT_YOUTUBE_NOTIFICATION_CHECK_MINUTES,
    LOGGING_LEVELS,
    MAX_CROSSFADE_SECONDS,
    MAX_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
    MAX_SMART_LIBRARY_CACHE_LIMIT,
    MAX_SMART_LIBRARY_HISTORY_LIMIT,
    MAX_SMART_LIBRARY_RESUME_EDGE_SECONDS,
    MAX_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
    MAX_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
    MIN_SMART_LIBRARY_CACHE_LIMIT,
    MIN_SMART_LIBRARY_HISTORY_LIMIT,
    MIN_SMART_LIBRARY_RESUME_EDGE_SECONDS,
    MIN_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
    MIN_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
    MIN_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
    REPEAT_MODES,
    REPEAT_OFF,
    SEEK_STEP_MS,
    UPDATE_CHANNEL_ALPHA,
    UPDATE_CHANNELS,
    VOLUME_STEP,
    YOUTUBE_NOTIFICATION_CHECK_MINUTES,
)
from ..convert.options import (
    AUDIO_BITRATES,
    AUDIO_FORMAT_IDS,
    AUDIO_TO_VIDEO_FORMATS,
    DEFAULT_AUDIO_BITRATE,
    DEFAULT_AUDIO_FORMAT,
    DEFAULT_VIDEO_FORMAT,
    DEFAULT_VIDEO_HEIGHT,
    VIDEO_CONTAINER_FORMATS,
    VIDEO_HEIGHTS as CONVERT_VIDEO_HEIGHTS,
)
from ..download.names import InvalidNamePattern, parse_pattern
from ..download.options import (
    DEFAULT_DOWNLOAD_ALWAYS_ASK,
    DEFAULT_DOWNLOAD_AUDIO_QUALITY,
    DEFAULT_DOWNLOAD_KIND,
    DEFAULT_DOWNLOAD_SAMPLE_RATE,
    DEFAULT_DOWNLOAD_VIDEO_QUALITY,
    normalize_audio_quality,
    normalize_download_kind,
    normalize_sample_rate,
    normalize_video_quality,
)
from ..announcements import (
    DEFAULT_ANNOUNCEMENTS_IN_WINDOW,
    DEFAULT_ANNOUNCEMENTS_INTERRUPT,
    normalize_disabled_announcements,
)
from ..interface_sounds import (
    DEFAULT_INTERFACE_SOUNDS_ENABLED,
    DEFAULT_INTERFACE_SOUNDS_VOLUME,
    normalize_custom,
    normalize_disabled,
    normalize_volume,
)
from ..keyboard.shortcuts import SCOPE_GLOBAL, SCOPE_LOCAL, normalize_overrides
from ..announcer import voices as announcer_voices
from ..equalizer.dynamics import DEFAULT_COMPRESSOR_MODE, normalize_compressor_mode
from ..equalizer.effects import DEFAULT_EFFECT, normalize_effect
from ..equalizer.loudness import DEFAULT_VOLUME_NORMALIZATION_ENABLED
from ..replaygain import DEFAULT_REPLAYGAIN_MODE, normalize_replaygain_mode
from ..equalizer.models import DEFAULT_EQUALIZER_PRESET_ID, EqualizerPreset


@dataclass
class AppSettings:
    # Interface language. Empty string means "follow the operating system".
    language: str = ""
    restore_session_on_startup: bool = DEFAULT_RESTORE_SESSION_ON_STARTUP
    open_keytube_on_startup: bool = DEFAULT_OPEN_KEYTUBE_ON_STARTUP
    remember_window_size: bool = DEFAULT_REMEMBER_WINDOW_SIZE
    remember_last_folder: bool = DEFAULT_REMEMBER_LAST_FOLDER
    confirm_on_exit: bool = DEFAULT_CONFIRM_ON_EXIT
    quick_player_enabled: bool = DEFAULT_QUICK_PLAYER_ENABLED
    # Navegador que recebe os links que não são do YouTube quando o KeyTune é o
    # navegador padrão (nome do Windows). Vazio: o navegador padrão anterior.
    # ``link_router`` lê esta chave direto do JSON, antes da interface carregar.
    link_browser: str = ""
    play_opened_files_alone: bool = DEFAULT_PLAY_OPENED_FILES_ALONE
    announcements_enabled: bool = DEFAULT_ANNOUNCEMENTS_ENABLED
    # Falar por cima do que o leitor de tela já está dizendo, ou esperar a vez.
    announcements_interrupt: bool = DEFAULT_ANNOUNCEMENTS_INTERRUPT
    # Falar os avisos de eventos (chat, notificações) com a janela do KeyTune ativa.
    announcements_in_window: bool = DEFAULT_ANNOUNCEMENTS_IN_WINDOW
    # As categorias de aviso desligadas uma a uma (ver ``announcements.py``).
    announcements_disabled: list = field(default_factory=list)
    # Painel de letras: falar cada linha da letra sincronizada quando ela começa.
    lyrics_read_current_line: bool = False
    interface_sounds_enabled: bool = DEFAULT_INTERFACE_SOUNDS_ENABLED
    interface_sounds_volume: int = DEFAULT_INTERFACE_SOUNDS_VOLUME
    # Os sons desligados um a um; os demais tocam enquanto a opção geral está ligada.
    interface_sounds_disabled: list = field(default_factory=list)
    # O arquivo escolhido para tocar no lugar de cada som: {som: caminho}.
    interface_sounds_custom: dict = field(default_factory=dict)
    disable_video_output: bool = DEFAULT_DISABLE_VIDEO_OUTPUT
    # Falar a legenda de um arquivo local. Não obedece às categorias de aviso;
    # o interruptor geral de anúncios continua valendo.
    read_subtitles: bool = True
    # Uma fala nova corta a anterior. Independente de announcements_interrupt.
    subtitle_speech_interrupt: bool = True
    audio_output_device_id: str = ""
    monitor_output_enabled: bool = False
    monitor_output_device_id: str = ""
    broadcast_volume: int = 100
    default_volume: int = DEFAULT_VOLUME
    crossfade_seconds: int = DEFAULT_CROSSFADE_SECONDS
    crossfade_on_manual_track_change: bool = DEFAULT_CROSSFADE_ON_MANUAL_TRACK_CHANGE
    autodj_enabled: bool = DEFAULT_AUTODJ_ENABLED
    autodj_optional_resources_confirmed: bool = DEFAULT_AUTODJ_OPTIONAL_RESOURCES_CONFIRMED
    autodj_transition_sounds_enabled: bool = DEFAULT_AUTODJ_TRANSITION_SOUNDS_ENABLED
    autodj_profile: str = DEFAULT_AUTODJ_PROFILE
    autodj_beats: int = DEFAULT_AUTODJ_BEATS
    volume_step: int = VOLUME_STEP
    seek_step_seconds: int = SEEK_STEP_MS // 1000
    shuffle_new_playlists: bool = DEFAULT_NEW_PLAYLIST_SHUFFLE
    repeat_mode_new_playlists: str = REPEAT_OFF
    autoplay_next: bool = DEFAULT_AUTOPLAY_NEXT
    # Fala o nome da faixa por cima do começo, com a música mais baixa.
    announcer_mode_enabled: bool = False
    announcer_engine: str = announcer_voices.DEFAULT_ENGINE
    announcer_voice_id: str = announcer_voices.AUTOMATIC_VOICE
    announcer_rate: int = announcer_voices.DEFAULT_RATE
    announcer_volume: int = announcer_voices.DEFAULT_VOLUME
    youtube_music_manage_dependencies: bool = DEFAULT_YOUTUBE_MUSIC_MANAGE_DEPENDENCIES
    youtube_music_auto_update_dependencies: bool = DEFAULT_YOUTUBE_MUSIC_AUTO_UPDATE_DEPENDENCIES
    youtube_music_use_nightly_yt_dlp: bool = DEFAULT_YOUTUBE_MUSIC_USE_NIGHTLY_YT_DLP
    youtube_music_use_youtubejs: bool = DEFAULT_YOUTUBE_MUSIC_USE_YOUTUBEJS
    youtube_music_autoplay_related: bool = DEFAULT_YOUTUBE_MUSIC_AUTOPLAY_RELATED
    youtube_music_save_history: bool = DEFAULT_YOUTUBE_MUSIC_SAVE_HISTORY
    # SponsorBlock: pular (ou só avisar) os trechos que a comunidade marcou nos vídeos.
    sponsorblock_enabled: bool = DEFAULT_SPONSORBLOCK_ENABLED
    sponsorblock_mode: str = SPONSORBLOCK_MODE_SKIP
    sponsorblock_categories: list = field(default_factory=lambda: list(DEFAULT_SPONSORBLOCK_CATEGORIES))
    # Contribuir: enviar trechos novos e votar. O id é privado e só é gerado na primeira contribuição.
    sponsorblock_contribute: bool = DEFAULT_SPONSORBLOCK_CONTRIBUTE
    sponsorblock_user_id: str = ""
    youtube_notification_check_minutes: int = DEFAULT_YOUTUBE_NOTIFICATION_CHECK_MINUTES
    # Com o KeyTune em segundo plano, o aviso sai como notificação do Windows.
    youtube_notification_windows_toast: bool = True
    # Vazio: o idioma segue o do KeyTune e a região fica a cargo do YouTube.
    youtube_content_language: str = ""
    youtube_content_region: str = ""
    # País das rádios online; vazio segue o país configurado no sistema.
    podcast_country_code: str = ""
    radio_country_code: str = ""
    radio_country_name: str = ""
    # Vazio: a faixa de áudio que o YouTube entrega; "original" ou um idioma para os vídeos dublados.
    youtube_audio_language: str = ""
    youtube_music_dependency_update_interval_hours: int = DEFAULT_YOUTUBE_MUSIC_DEPENDENCY_UPDATE_INTERVAL_HOURS
    youtube_music_dependency_last_auto_update_epoch: int = 0
    youtube_music_library_page_size: int = DEFAULT_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE
    youtube_music_home_discovery_limit: int = DEFAULT_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT
    download_kind: str = DEFAULT_DOWNLOAD_KIND
    download_audio_quality: str = DEFAULT_DOWNLOAD_AUDIO_QUALITY
    download_video_quality: str = DEFAULT_DOWNLOAD_VIDEO_QUALITY
    download_sample_rate: int = DEFAULT_DOWNLOAD_SAMPLE_RATE
    # Vazio significa a pasta padrão (Downloads/KeyTune), resolvida na hora do download.
    download_directory: str = ""
    download_always_ask: bool = DEFAULT_DOWNLOAD_ALWAYS_ASK
    download_number_playlist: bool = True
    download_name_pattern: str = ""
    # Última escolha feita no diálogo de conversão, oferecida de novo na próxima.
    convert_audio_format: str = DEFAULT_AUDIO_FORMAT
    convert_audio_bitrate: int = DEFAULT_AUDIO_BITRATE
    convert_sample_rate: int = DEFAULT_DOWNLOAD_SAMPLE_RATE
    convert_video_format: str = DEFAULT_VIDEO_FORMAT
    convert_container_format: str = DEFAULT_VIDEO_FORMAT
    convert_video_height: int = DEFAULT_VIDEO_HEIGHT
    convert_use_cover: bool = True
    convert_same_folder: bool = True
    convert_directory: str = ""
    # Último destino do diálogo «Salvar cópia», oferecido de novo no próximo.
    save_copy_same_folder: bool = True
    save_copy_directory: str = ""
    smart_library_enabled: bool = DEFAULT_SMART_LIBRARY_ENABLED
    smart_library_index_opened_folders: bool = DEFAULT_SMART_LIBRARY_INDEX_OPENED_FOLDERS
    smart_library_history_enabled: bool = DEFAULT_SMART_LIBRARY_HISTORY_ENABLED
    smart_library_history_limit: int = DEFAULT_SMART_LIBRARY_HISTORY_LIMIT
    smart_library_resume_enabled: bool = DEFAULT_SMART_LIBRARY_RESUME_ENABLED
    smart_library_resume_minimum_minutes: int = DEFAULT_SMART_LIBRARY_RESUME_MINIMUM_MINUTES
    smart_library_resume_edge_seconds: int = DEFAULT_SMART_LIBRARY_RESUME_EDGE_SECONDS
    smart_library_cache_limit: int = DEFAULT_SMART_LIBRARY_CACHE_LIMIT
    smart_library_indexed_folders: list[str] = field(default_factory=list)
    # Regras das playlists inteligentes, na ordem em que aparecem no menu.
    smart_library_smart_playlists: list[dict] = field(default_factory=list)
    last_open_dir: str = ""
    recent_media_files: list[str] = field(default_factory=list)
    recent_folders: list[str] = field(default_factory=list)
    recent_playlists: list[str] = field(default_factory=list)
    equalizer_custom_presets: list[EqualizerPreset] = field(default_factory=list)
    # O equalizador de todas as abas; uma playlist pode ter o dela (equalizer_custom).
    equalizer_enabled: bool = False
    equalizer_preset_id: str = DEFAULT_EQUALIZER_PRESET_ID
    # Compressor de dinâmica, para todas as abas e com ou sem equalizador.
    audio_compressor_mode: str = DEFAULT_COMPRESSOR_MODE
    # Efeito especial (8D, salão de show), também para todas as abas.
    audio_effect: str = DEFAULT_EFFECT
    # Normalização de volume (dynaudnorm), para todas as abas.
    audio_normalization_enabled: bool = DEFAULT_VOLUME_NORMALIZATION_ENABLED
    # ReplayGain gravado nos arquivos: "off", "track" ou "album".
    audio_replaygain_mode: str = DEFAULT_REPLAYGAIN_MODE
    # Pular silêncio: o player acelera enquanto a mídia está em silêncio.
    audio_skip_silence_enabled: bool = False
    # Presets escondidos já liberados pelo código Konami.
    secret_presets_unlocked: bool = False
    logging_enabled: bool = DEFAULT_LOGGING_ENABLED
    logging_level: str = DEFAULT_LOGGING_LEVEL
    # Canal de atualização: "stable" (só versões normais) ou "alpha" (também as de teste).
    update_channel: str = field(default_factory=lambda: default_update_channel())
    welcome_screen_completed: bool = False
    # Atalhos personalizados: {id da ação: atalho}, só o que difere do padrão;
    # "" deixa a ação sem atalho. Ver keyboard/shortcuts.py.
    custom_shortcuts: dict = field(default_factory=dict)
    global_hotkeys_enabled: bool = False
    global_hotkeys: dict = field(default_factory=dict)
    minimize_to_tray: bool = False
    close_to_tray: bool = False

    @property
    def seek_step_ms(self):
        return self.seek_step_seconds * 1000

    @property
    def smart_library_resume_minimum_ms(self):
        return self.smart_library_resume_minimum_minutes * 60 * 1000

    @property
    def smart_library_resume_edge_ms(self):
        return self.smart_library_resume_edge_seconds * 1000

    def to_dict(self):
        return {
            "language": self.language,
            "restore_session_on_startup": self.restore_session_on_startup,
            "open_keytube_on_startup": self.open_keytube_on_startup,
            "remember_window_size": self.remember_window_size,
            "remember_last_folder": self.remember_last_folder,
            "confirm_on_exit": self.confirm_on_exit,
            "quick_player_enabled": self.quick_player_enabled,
            "link_browser": self.link_browser,
            "play_opened_files_alone": self.play_opened_files_alone,
            "announcements_enabled": self.announcements_enabled,
            "announcements_interrupt": self.announcements_interrupt,
            "announcements_in_window": self.announcements_in_window,
            "announcements_disabled": list(self.announcements_disabled),
            "lyrics_read_current_line": self.lyrics_read_current_line,
            "interface_sounds_enabled": self.interface_sounds_enabled,
            "interface_sounds_volume": self.interface_sounds_volume,
            "interface_sounds_disabled": list(self.interface_sounds_disabled),
            "interface_sounds_custom": dict(self.interface_sounds_custom),
            "disable_video_output": self.disable_video_output,
            "read_subtitles": self.read_subtitles,
            "subtitle_speech_interrupt": self.subtitle_speech_interrupt,
            "audio_output_device_id": (
                self.audio_output_device_id if is_selectable_audio_output_device_id(self.audio_output_device_id) else ""
            ),
            "monitor_output_enabled": self.monitor_output_enabled,
            "monitor_output_device_id": (
                self.monitor_output_device_id if wasapi_endpoint_id(self.monitor_output_device_id) else ""
            ),
            "broadcast_volume": self.broadcast_volume,
            "default_volume": self.default_volume,
            "crossfade_seconds": self.crossfade_seconds,
            "crossfade_on_manual_track_change": self.crossfade_on_manual_track_change,
            "autodj_enabled": self.autodj_enabled,
            "autodj_optional_resources_confirmed": self.autodj_optional_resources_confirmed,
            "autodj_transition_sounds_enabled": self.autodj_transition_sounds_enabled,
            "autodj_profile": self.autodj_profile,
            "autodj_beats": self.autodj_beats,
            "volume_step": self.volume_step,
            "seek_step_seconds": self.seek_step_seconds,
            "shuffle_new_playlists": self.shuffle_new_playlists,
            "repeat_mode_new_playlists": self.repeat_mode_new_playlists,
            "autoplay_next": self.autoplay_next,
            "announcer_mode_enabled": self.announcer_mode_enabled,
            "announcer_engine": self.announcer_engine,
            "announcer_voice_id": self.announcer_voice_id,
            "announcer_rate": self.announcer_rate,
            "announcer_volume": self.announcer_volume,
            "youtube_music_manage_dependencies": self.youtube_music_manage_dependencies,
            "youtube_music_auto_update_dependencies": self.youtube_music_auto_update_dependencies,
            "youtube_music_use_nightly_yt_dlp": self.youtube_music_use_nightly_yt_dlp,
            "youtube_music_use_youtubejs": self.youtube_music_use_youtubejs,
            "youtube_music_autoplay_related": self.youtube_music_autoplay_related,
            "youtube_music_save_history": self.youtube_music_save_history,
            "sponsorblock_enabled": self.sponsorblock_enabled,
            "sponsorblock_mode": self.sponsorblock_mode,
            "sponsorblock_categories": list(self.sponsorblock_categories),
            "sponsorblock_contribute": self.sponsorblock_contribute,
            "sponsorblock_user_id": self.sponsorblock_user_id,
            "youtube_notification_check_minutes": self.youtube_notification_check_minutes,
            "youtube_notification_windows_toast": self.youtube_notification_windows_toast,
            "youtube_content_language": self.youtube_content_language,
            "youtube_content_region": self.youtube_content_region,
            "podcast_country_code": self.podcast_country_code,
            "radio_country_code": self.radio_country_code,
            "radio_country_name": self.radio_country_name,
            "youtube_audio_language": self.youtube_audio_language,
            "youtube_music_dependency_update_interval_hours": self.youtube_music_dependency_update_interval_hours,
            "youtube_music_dependency_last_auto_update_epoch": self.youtube_music_dependency_last_auto_update_epoch,
            "youtube_music_library_page_size": self.youtube_music_library_page_size,
            "youtube_music_home_discovery_limit": self.youtube_music_home_discovery_limit,
            "download_kind": self.download_kind,
            "download_audio_quality": self.download_audio_quality,
            "download_video_quality": self.download_video_quality,
            "download_sample_rate": self.download_sample_rate,
            "download_directory": self.download_directory,
            "download_always_ask": self.download_always_ask,
            "download_number_playlist": self.download_number_playlist,
            "download_name_pattern": self.download_name_pattern,
            "convert_audio_format": self.convert_audio_format,
            "convert_audio_bitrate": self.convert_audio_bitrate,
            "convert_sample_rate": self.convert_sample_rate,
            "convert_video_format": self.convert_video_format,
            "convert_container_format": self.convert_container_format,
            "convert_video_height": self.convert_video_height,
            "convert_use_cover": self.convert_use_cover,
            "convert_same_folder": self.convert_same_folder,
            "convert_directory": self.convert_directory,
            "save_copy_same_folder": self.save_copy_same_folder,
            "save_copy_directory": self.save_copy_directory,
            "smart_library_enabled": self.smart_library_enabled,
            "smart_library_index_opened_folders": self.smart_library_index_opened_folders,
            "smart_library_history_enabled": self.smart_library_history_enabled,
            "smart_library_history_limit": self.smart_library_history_limit,
            "smart_library_resume_enabled": self.smart_library_resume_enabled,
            "smart_library_resume_minimum_minutes": self.smart_library_resume_minimum_minutes,
            "smart_library_resume_edge_seconds": self.smart_library_resume_edge_seconds,
            "smart_library_cache_limit": self.smart_library_cache_limit,
            "smart_library_indexed_folders": list(self.smart_library_indexed_folders),
            "smart_library_smart_playlists": _smart_playlist_list(self.smart_library_smart_playlists),
            "last_open_dir": self.last_open_dir if self.remember_last_folder else "",
            "recent_media_files": list(self.recent_media_files),
            "recent_folders": list(self.recent_folders),
            "recent_playlists": list(self.recent_playlists),
            "equalizer_custom_presets": [preset.to_dict() for preset in self.equalizer_custom_presets],
            "equalizer_enabled": self.equalizer_enabled,
            "equalizer_preset_id": self.equalizer_preset_id,
            "audio_compressor_mode": self.audio_compressor_mode,
            "audio_effect": self.audio_effect,
            "audio_normalization_enabled": self.audio_normalization_enabled,
            "audio_replaygain_mode": self.audio_replaygain_mode,
            "audio_skip_silence_enabled": self.audio_skip_silence_enabled,
            "secret_presets_unlocked": self.secret_presets_unlocked,
            "logging_enabled": self.logging_enabled,
            "logging_level": self.logging_level,
            "update_channel": self.update_channel,
            "welcome_screen_completed": self.welcome_screen_completed,
            "custom_shortcuts": dict(self.custom_shortcuts),
            "global_hotkeys_enabled": self.global_hotkeys_enabled,
            "global_hotkeys": dict(self.global_hotkeys),
            "minimize_to_tray": self.minimize_to_tray,
            "close_to_tray": self.close_to_tray,
        }

    @classmethod
    def from_dict(cls, data):
        settings = cls()
        settings.language = _normalize_language_preference(data.get("language", settings.language))
        settings.restore_session_on_startup = bool(data.get("restore_session_on_startup", settings.restore_session_on_startup))
        settings.open_keytube_on_startup = bool(data.get("open_keytube_on_startup", settings.open_keytube_on_startup))
        settings.remember_window_size = bool(data.get("remember_window_size", settings.remember_window_size))
        settings.remember_last_folder = bool(data.get("remember_last_folder", settings.remember_last_folder))
        settings.confirm_on_exit = bool(data.get("confirm_on_exit", settings.confirm_on_exit))
        settings.quick_player_enabled = bool(data.get("quick_player_enabled", settings.quick_player_enabled))
        link_browser = data.get("link_browser", settings.link_browser)
        settings.link_browser = link_browser.strip() if isinstance(link_browser, str) else ""
        settings.play_opened_files_alone = bool(data.get("play_opened_files_alone", settings.play_opened_files_alone))
        settings.announcements_enabled = bool(data.get("announcements_enabled", settings.announcements_enabled))
        settings.announcements_interrupt = bool(
            data.get("announcements_interrupt", settings.announcements_interrupt)
        )
        settings.lyrics_read_current_line = bool(
            data.get("lyrics_read_current_line", settings.lyrics_read_current_line)
        )
        settings.announcements_in_window = bool(
            data.get("announcements_in_window", settings.announcements_in_window)
        )
        settings.announcements_disabled = normalize_disabled_announcements(data.get("announcements_disabled"))
        settings.interface_sounds_enabled = bool(
            data.get("interface_sounds_enabled", settings.interface_sounds_enabled)
        )
        settings.interface_sounds_volume = normalize_volume(
            data.get("interface_sounds_volume", settings.interface_sounds_volume)
        )
        settings.interface_sounds_disabled = normalize_disabled(data.get("interface_sounds_disabled"))
        settings.interface_sounds_custom = normalize_custom(data.get("interface_sounds_custom"))
        settings.disable_video_output = bool(data.get("disable_video_output", settings.disable_video_output))
        settings.read_subtitles = bool(data.get("read_subtitles", settings.read_subtitles))
        settings.subtitle_speech_interrupt = bool(
            data.get("subtitle_speech_interrupt", settings.subtitle_speech_interrupt)
        )
        raw_audio_output_device_id = normalize_audio_output_device_id(data.get("audio_output_device_id"))
        settings.audio_output_device_id = (
            raw_audio_output_device_id if is_selectable_audio_output_device_id(raw_audio_output_device_id) else ""
        )
        settings.monitor_output_enabled = bool(data.get("monitor_output_enabled", settings.monitor_output_enabled))
        monitor_device_id = normalize_audio_output_device_id(data.get("monitor_output_device_id"))
        if wasapi_endpoint_id(monitor_device_id):
            settings.monitor_output_device_id = monitor_device_id
        settings.broadcast_volume = _clamp_int(
            data.get("broadcast_volume"), minimum=0, maximum=100, fallback=settings.broadcast_volume
        )
        settings.default_volume = _clamp_int(data.get("default_volume"), minimum=0, maximum=100, fallback=settings.default_volume)
        settings.crossfade_seconds = _clamp_int(
            data.get("crossfade_seconds"),
            minimum=0,
            maximum=MAX_CROSSFADE_SECONDS,
            fallback=settings.crossfade_seconds,
        )
        settings.crossfade_on_manual_track_change = bool(
            data.get("crossfade_on_manual_track_change", settings.crossfade_on_manual_track_change)
        )
        settings.autodj_enabled = bool(data.get("autodj_enabled", settings.autodj_enabled))
        settings.autodj_optional_resources_confirmed = bool(
            data.get("autodj_optional_resources_confirmed", settings.autodj_optional_resources_confirmed)
        )
        if settings.autodj_enabled and not settings.autodj_optional_resources_confirmed:
            settings.autodj_enabled = False
        settings.autodj_transition_sounds_enabled = bool(
            data.get("autodj_transition_sounds_enabled", settings.autodj_transition_sounds_enabled)
        )
        raw_autodj_profile = str(data.get("autodj_profile") or "").strip().lower()
        settings.autodj_profile = (
            raw_autodj_profile if raw_autodj_profile in AUTODJ_PROFILES else settings.autodj_profile
        )
        settings.autodj_beats = _choice_int(
            data.get("autodj_beats"), AUTODJ_BEAT_COUNTS, settings.autodj_beats
        )
        settings.volume_step = _clamp_int(data.get("volume_step"), minimum=1, maximum=25, fallback=settings.volume_step)
        settings.seek_step_seconds = _clamp_int(
            data.get("seek_step_seconds"),
            minimum=1,
            maximum=120,
            fallback=settings.seek_step_seconds,
        )
        settings.shuffle_new_playlists = bool(data.get("shuffle_new_playlists", settings.shuffle_new_playlists))

        repeat_mode = data.get("repeat_mode_new_playlists", settings.repeat_mode_new_playlists)
        settings.repeat_mode_new_playlists = repeat_mode if repeat_mode in REPEAT_MODES else REPEAT_OFF
        settings.youtube_music_manage_dependencies = bool(
            data.get("youtube_music_manage_dependencies", settings.youtube_music_manage_dependencies)
        )
        settings.youtube_music_auto_update_dependencies = bool(
            data.get("youtube_music_auto_update_dependencies", settings.youtube_music_auto_update_dependencies)
        )
        settings.youtube_music_use_nightly_yt_dlp = bool(
            data.get("youtube_music_use_nightly_yt_dlp", settings.youtube_music_use_nightly_yt_dlp)
        )
        settings.youtube_music_use_youtubejs = bool(
            data.get("youtube_music_use_youtubejs", False)
        )
        settings.autoplay_next = bool(data.get("autoplay_next", settings.autoplay_next))
        settings.announcer_mode_enabled = bool(data.get("announcer_mode_enabled", settings.announcer_mode_enabled))
        settings.announcer_engine = announcer_voices.normalize_engine(data.get("announcer_engine"))
        settings.announcer_voice_id = str(data.get("announcer_voice_id") or announcer_voices.AUTOMATIC_VOICE)
        settings.announcer_rate = announcer_voices.clamp_int(
            data.get("announcer_rate"), announcer_voices.RATE_MIN, announcer_voices.RATE_MAX,
            announcer_voices.DEFAULT_RATE,
        )
        settings.announcer_volume = announcer_voices.clamp_int(
            data.get("announcer_volume"), announcer_voices.VOLUME_MIN, announcer_voices.VOLUME_MAX,
            announcer_voices.DEFAULT_VOLUME,
        )
        settings.youtube_music_autoplay_related = bool(
            data.get("youtube_music_autoplay_related", settings.youtube_music_autoplay_related)
        )
        settings.youtube_music_save_history = bool(
            data.get("youtube_music_save_history", settings.youtube_music_save_history)
        )
        settings.sponsorblock_enabled = bool(data.get("sponsorblock_enabled", settings.sponsorblock_enabled))
        sponsorblock_mode = str(data.get("sponsorblock_mode") or "")
        if sponsorblock_mode in SPONSORBLOCK_MODES:
            settings.sponsorblock_mode = sponsorblock_mode
        if "sponsorblock_categories" in data:
            wanted = set(_string_list(data.get("sponsorblock_categories")))
            settings.sponsorblock_categories = [category for category in SPONSORBLOCK_CATEGORIES if category in wanted]
        settings.sponsorblock_contribute = bool(data.get("sponsorblock_contribute", settings.sponsorblock_contribute))
        settings.sponsorblock_user_id = str(data.get("sponsorblock_user_id") or "").strip()
        notification_check_minutes = data.get(
            "youtube_notification_check_minutes", settings.youtube_notification_check_minutes
        )
        if notification_check_minutes in YOUTUBE_NOTIFICATION_CHECK_MINUTES:
            settings.youtube_notification_check_minutes = notification_check_minutes
        settings.youtube_notification_windows_toast = bool(
            data.get("youtube_notification_windows_toast", settings.youtube_notification_windows_toast)
        )
        settings.youtube_content_language = str(data.get("youtube_content_language") or "").strip()
        settings.youtube_content_region = str(data.get("youtube_content_region") or "").strip().upper()
        settings.podcast_country_code = str(data.get("podcast_country_code") or "").strip().upper()
        settings.radio_country_code = str(data.get("radio_country_code") or "").strip().upper()
        settings.radio_country_name = str(data.get("radio_country_name") or "").strip()
        settings.youtube_audio_language = str(data.get("youtube_audio_language") or "").strip()
        settings.youtube_music_dependency_update_interval_hours = _clamp_int(
            data.get(
                "youtube_music_dependency_update_interval_hours",
                settings.youtube_music_dependency_update_interval_hours,
            ),
            minimum=1,
            maximum=720,
            fallback=settings.youtube_music_dependency_update_interval_hours,
        )
        settings.youtube_music_dependency_last_auto_update_epoch = _clamp_int(
            data.get(
                "youtube_music_dependency_last_auto_update_epoch",
                settings.youtube_music_dependency_last_auto_update_epoch,
            ),
            minimum=0,
            maximum=32503680000,
            fallback=settings.youtube_music_dependency_last_auto_update_epoch,
        )
        settings.youtube_music_library_page_size = _clamp_int(
            data.get("youtube_music_library_page_size", settings.youtube_music_library_page_size),
            minimum=MIN_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
            maximum=MAX_YOUTUBE_MUSIC_LIBRARY_PAGE_SIZE,
            fallback=settings.youtube_music_library_page_size,
        )
        settings.youtube_music_home_discovery_limit = _clamp_int(
            data.get("youtube_music_home_discovery_limit", settings.youtube_music_home_discovery_limit),
            minimum=MIN_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
            maximum=MAX_YOUTUBE_MUSIC_HOME_DISCOVERY_LIMIT,
            fallback=settings.youtube_music_home_discovery_limit,
        )

        settings.download_kind = normalize_download_kind(data.get("download_kind"), settings.download_kind)
        settings.download_audio_quality = normalize_audio_quality(
            data.get("download_audio_quality"), settings.download_audio_quality
        )
        settings.download_video_quality = normalize_video_quality(
            data.get("download_video_quality"), settings.download_video_quality
        )
        settings.download_sample_rate = normalize_sample_rate(
            data.get("download_sample_rate"), settings.download_sample_rate
        )
        settings.download_directory = str(data.get("download_directory") or "").strip()
        settings.download_always_ask = bool(data.get("download_always_ask", settings.download_always_ask))
        number_playlist = data.get("download_number_playlist")
        if isinstance(number_playlist, bool):
            settings.download_number_playlist = number_playlist
        name_pattern = data.get("download_name_pattern")
        if isinstance(name_pattern, str) and name_pattern:
            try:
                parse_pattern(name_pattern)
            except InvalidNamePattern:
                pass
            else:
                settings.download_name_pattern = name_pattern
        for name, choices in (
            ("convert_audio_format", AUDIO_FORMAT_IDS),
            ("convert_audio_bitrate", AUDIO_BITRATES),
            ("convert_video_format", AUDIO_TO_VIDEO_FORMATS),
            ("convert_container_format", VIDEO_CONTAINER_FORMATS),
            ("convert_video_height", CONVERT_VIDEO_HEIGHTS),
        ):
            if data.get(name) in choices:
                setattr(settings, name, data[name])
        settings.convert_sample_rate = normalize_sample_rate(
            data.get("convert_sample_rate"), settings.convert_sample_rate
        )
        settings.convert_use_cover = bool(data.get("convert_use_cover", settings.convert_use_cover))
        settings.convert_same_folder = bool(data.get("convert_same_folder", settings.convert_same_folder))
        settings.convert_directory = str(data.get("convert_directory") or "").strip()
        settings.save_copy_same_folder = bool(data.get("save_copy_same_folder", settings.save_copy_same_folder))
        settings.save_copy_directory = str(data.get("save_copy_directory") or "").strip()

        settings.smart_library_enabled = bool(data.get("smart_library_enabled", settings.smart_library_enabled))
        settings.smart_library_index_opened_folders = bool(
            data.get("smart_library_index_opened_folders", settings.smart_library_index_opened_folders)
        )
        settings.smart_library_history_enabled = bool(
            data.get("smart_library_history_enabled", settings.smart_library_history_enabled)
        )
        settings.smart_library_history_limit = _clamp_int(
            data.get("smart_library_history_limit", settings.smart_library_history_limit),
            minimum=MIN_SMART_LIBRARY_HISTORY_LIMIT,
            maximum=MAX_SMART_LIBRARY_HISTORY_LIMIT,
            fallback=settings.smart_library_history_limit,
        )
        settings.smart_library_resume_enabled = bool(
            data.get("smart_library_resume_enabled", settings.smart_library_resume_enabled)
        )
        settings.smart_library_resume_minimum_minutes = _clamp_int(
            data.get("smart_library_resume_minimum_minutes", settings.smart_library_resume_minimum_minutes),
            minimum=MIN_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
            maximum=MAX_SMART_LIBRARY_RESUME_MINIMUM_MINUTES,
            fallback=settings.smart_library_resume_minimum_minutes,
        )
        settings.smart_library_resume_edge_seconds = _clamp_int(
            data.get("smart_library_resume_edge_seconds", settings.smart_library_resume_edge_seconds),
            minimum=MIN_SMART_LIBRARY_RESUME_EDGE_SECONDS,
            maximum=MAX_SMART_LIBRARY_RESUME_EDGE_SECONDS,
            fallback=settings.smart_library_resume_edge_seconds,
        )
        settings.smart_library_cache_limit = _clamp_int(
            data.get("smart_library_cache_limit", settings.smart_library_cache_limit),
            minimum=MIN_SMART_LIBRARY_CACHE_LIMIT,
            maximum=MAX_SMART_LIBRARY_CACHE_LIMIT,
            fallback=settings.smart_library_cache_limit,
        )
        settings.smart_library_indexed_folders = _string_list(data.get("smart_library_indexed_folders"))
        settings.smart_library_smart_playlists = _smart_playlist_list(
            data.get("smart_library_smart_playlists")
        )

        last_open_dir = str(data.get("last_open_dir") or "").strip()
        settings.last_open_dir = last_open_dir if settings.remember_last_folder else ""
        settings.recent_media_files = _string_list(data.get("recent_media_files"))
        settings.recent_folders = _string_list(data.get("recent_folders"))
        settings.recent_playlists = _string_list(data.get("recent_playlists"))
        settings.equalizer_custom_presets = _equalizer_preset_list(data.get("equalizer_custom_presets"))
        settings.equalizer_enabled = bool(data.get("equalizer_enabled", False))
        settings.equalizer_preset_id = str(data.get("equalizer_preset_id") or DEFAULT_EQUALIZER_PRESET_ID)
        settings.audio_compressor_mode = normalize_compressor_mode(data.get("audio_compressor_mode"))
        settings.audio_effect = normalize_effect(data.get("audio_effect"))
        settings.audio_normalization_enabled = bool(
            data.get("audio_normalization_enabled", DEFAULT_VOLUME_NORMALIZATION_ENABLED)
        )
        settings.audio_replaygain_mode = normalize_replaygain_mode(data.get("audio_replaygain_mode"))
        settings.audio_skip_silence_enabled = bool(data.get("audio_skip_silence_enabled", False))
        settings.secret_presets_unlocked = bool(data.get("secret_presets_unlocked", False))
        settings.logging_enabled = bool(data.get("logging_enabled", settings.logging_enabled))
        raw_logging_level = str(data.get("logging_level") or "").upper()
        settings.logging_level = raw_logging_level if raw_logging_level in LOGGING_LEVELS else DEFAULT_LOGGING_LEVEL
        settings.update_channel = _normalize_update_channel(data.get("update_channel"))
        settings.welcome_screen_completed = bool(data.get("welcome_screen_completed", settings.welcome_screen_completed))
        settings.custom_shortcuts = normalize_overrides(data.get("custom_shortcuts"), SCOPE_LOCAL)
        settings.global_hotkeys_enabled = bool(data.get("global_hotkeys_enabled", settings.global_hotkeys_enabled))
        settings.global_hotkeys = normalize_overrides(data.get("global_hotkeys"), SCOPE_GLOBAL)
        settings.minimize_to_tray = bool(data.get("minimize_to_tray", settings.minimize_to_tray))
        settings.close_to_tray = bool(data.get("close_to_tray", settings.close_to_tray))
        return settings


def default_update_channel():
    """Sem um canal salvo, quem roda uma versão alfa continua recebendo alfas."""
    from .. import constants

    # "2.7.0-alpha.3": a parte depois do hífen marca uma versão de teste.
    if "-" in str(constants.APP_VERSION or "").split("+", 1)[0]:
        return UPDATE_CHANNEL_ALPHA
    return DEFAULT_UPDATE_CHANNEL


def _normalize_update_channel(value):
    text = str(value or "").strip().casefold()
    if text in UPDATE_CHANNELS:
        return text
    if value is None:
        return default_update_channel()
    return DEFAULT_UPDATE_CHANNEL


def _normalize_language_preference(value):
    # Empty string is the "automatic / follow the OS" sentinel; any other value
    # is mapped onto a supported language code so a stale or unknown tag in the
    # settings file never breaks startup.
    raw = str(value or "").strip()
    if not raw:
        return ""

    from ..i18n import SUPPORTED_LANGUAGES, normalize_language

    normalized = normalize_language(raw)
    return normalized if normalized in SUPPORTED_LANGUAGES else ""


def _clamp_int(value, minimum, maximum, fallback):
    try:
        numeric_value = int(value)
    except (TypeError, ValueError):
        return fallback

    return max(minimum, min(maximum, numeric_value))


def _choice_int(value, choices, fallback):
    try:
        numeric_value = int(value)
    except (TypeError, ValueError):
        return fallback
    return numeric_value if numeric_value in choices else fallback


def _string_list(value):
    if not isinstance(value, list):
        return []

    normalized_items = []
    for item in value:
        normalized_item = str(item or "").strip()
        if normalized_item:
            normalized_items.append(normalized_item)

    return normalized_items


def _smart_playlist_list(value):
    # Normaliza pela própria regra, para que um arquivo de configurações
    # editado à mão nunca entre com campos fora de faixa ou sem nome.
    if not isinstance(value, list):
        return []

    from ..smart_library.smart_playlists import SmartPlaylistRule

    rules = []
    for item in value:
        if not isinstance(item, dict):
            continue
        rule = SmartPlaylistRule.from_dict(item)
        if rule.name:
            rules.append(rule.to_dict())

    return rules


def _equalizer_preset_list(value):
    if not isinstance(value, list):
        return []

    presets = []
    for item in value:
        if not isinstance(item, dict):
            continue
        presets.append(EqualizerPreset.from_dict(item))

    return presets
