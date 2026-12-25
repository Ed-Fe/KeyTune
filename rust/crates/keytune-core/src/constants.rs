//! Valores de `src/player/constants.py`.

pub const APP_TITLE: &str = "KeyTune";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_VOLUME: i64 = 80;
pub const DEFAULT_MONITOR_VOLUME: i64 = 50;
pub const LARGE_SEEK_STEP_MS: i64 = 60_000;
pub const PLAYBACK_RESTART_THRESHOLD_MS: i64 = 3_000;
pub const MAX_CROSSFADE_SECONDS: i64 = 12;
pub const RECENT_ITEMS_LIMIT: usize = 10;
/// Quantas faixas a rádio do YouTube Music lembra para não repetir.
pub const YOUTUBE_MUSIC_RADIO_RECENT_LIMIT: usize = 200;

pub const REPEAT_OFF: &str = "off";
pub const REPEAT_ONE: &str = "one";
pub const REPEAT_ALL: &str = "all";
/// Toca só a faixa atual e para no fim.
pub const REPEAT_STOP: &str = "stop";
pub const REPEAT_MODES: [&str; 4] = [REPEAT_OFF, REPEAT_ONE, REPEAT_ALL, REPEAT_STOP];

pub const AUTODJ_PROFILES: [&str; 3] = ["smooth", "party", "electronic"];
pub const AUTODJ_BEAT_COUNTS: [i64; 3] = [8, 16, 32];

pub const DEFAULT_EQUALIZER_PRESET_ID: &str = "builtin:flat";
pub const EQUALIZER_BANDS: usize = 10;

pub const VIDEO_EXTENSIONS: [&str; 15] =
    ["mp4", "m4v", "mkv", "avi", "mov", "webm", "flv", "wmv", "mpg", "mpeg", "3gp", "ts", "m2ts", "mts", "ogv"];
pub const AUDIO_EXTENSIONS: [&str; 15] =
    ["mp3", "wav", "flac", "aac", "ogg", "oga", "m4a", "opus", "wma", "aiff", "aif", "ac3", "mka", "wv", "ape"];

pub const SLEEP_TIMER_PRESET_MINUTES: [i64; 8] = [5, 10, 15, 30, 45, 60, 90, 120];
pub const SLEEP_TIMER_WARNING_MINUTES: [i64; 2] = [5, 1];
