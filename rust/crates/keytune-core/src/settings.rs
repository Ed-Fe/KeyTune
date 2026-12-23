//! Preferências do usuário (`preferences/models.py` e `preferences/storage.py`).
//!
//! O arquivo é o mesmo `settings.json` do Python. Cada chave tem uma regra em
//! [`rules`]: o padrão e como um valor estranho é corrigido. Chaves que esta
//! versão não conhece são guardadas e regravadas, para uma versão mais nova do
//! Python não perder nada.

use std::io;
use std::path::Path;
use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use crate::constants::{
    APP_VERSION, AUTODJ_BEAT_COUNTS, AUTODJ_PROFILES, DEFAULT_EQUALIZER_PRESET_ID, EQUALIZER_BANDS, REPEAT_MODES,
};
use crate::i18n;
use crate::pyvalue::{float, int, round1, string_list, string_or_empty, truthy};
use crate::shortcuts::{Scope, normalize_overrides};
use crate::storage::{read_json, write_json};

pub const FILE_NAME: &str = "settings.json";

const SPONSORBLOCK_CATEGORIES: [&str; 9] =
    ["sponsor", "selfpromo", "interaction", "intro", "outro", "preview", "hook", "filler", "music_offtopic"];
const ANNOUNCEMENTS: [&str; 14] = [
    "playback",
    "track_change",
    "speed_pitch",
    "state",
    "navigation",
    "progress",
    "confirmations",
    "errors",
    "chapters",
    "chat_messages",
    "chat_status",
    "notifications",
    "downloads",
    "timer",
];
pub const INTERFACE_SOUNDS: [&str; 26] = [
    "chat_message",
    "chat_sent",
    "chat_ended",
    "notification",
    "success",
    "failure",
    "chat_mention",
    "chat_paid",
    "list_edge",
    "open",
    "back",
    "loading",
    "like",
    "unlike",
    "queue_added",
    "queue_removed",
    "download_done",
    "timer_warning",
    "question",
    "tab_opened",
    "tab_closed",
    "update_available",
    "welcome",
    "app_opened",
    "app_closed",
    "segment_skipped",
];

/// Como o valor lido do arquivo é corrigido.
enum Rule {
    Bool,
    /// Só aceita `true` ou `false` de verdade.
    StrictBool,
    /// Número limitado à faixa.
    Clamp(i64, i64),
    /// Número que precisa estar na lista, convertendo textos.
    OneOfInt(&'static [i64]),
    /// Número que precisa estar na lista, sem converter.
    ExactInt(&'static [i64]),
    /// Texto que precisa estar na lista.
    OneOf(&'static [&'static str]),
    /// Como `OneOf`, sem diferenciar maiúsculas nem espaços nas pontas.
    OneOfLower(&'static [&'static str]),
    /// Texto sem espaços nas pontas.
    Text,
    TextUpper,
    /// Texto como veio; vazio volta ao padrão.
    RawText,
    TextList,
    /// Subconjunto de nomes conhecidos, na ordem conhecida.
    Subset(&'static [&'static str]),
    Custom(fn(Option<&Value>, &Map<String, Value>) -> Value),
}

struct Entry {
    key: &'static str,
    default: Value,
    rule: Rule,
}

const SAMPLE_RATES: &[i64] = &[0, 44100, 48000];

fn rules() -> &'static [Entry] {
    static RULES: OnceLock<Vec<Entry>> = OnceLock::new();
    RULES.get_or_init(|| {
        use Rule::*;
        let e = |key, default, rule| Entry { key, default, rule };
        vec![
            e("language", json!(""), Custom(language)),
            e("restore_session_on_startup", json!(true), Bool),
            e("open_keytube_on_startup", json!(false), Bool),
            e("remember_window_size", json!(true), Bool),
            e("remember_last_folder", json!(true), Bool),
            e("confirm_on_exit", json!(false), Bool),
            e("quick_player_enabled", json!(true), Bool),
            e("link_browser", json!(""), Custom(only_text)),
            e("play_opened_files_alone", json!(true), Bool),
            e("announcements_enabled", json!(true), Bool),
            e("announcements_interrupt", json!(false), Bool),
            e("announcements_in_window", json!(true), Bool),
            e("announcements_disabled", json!([]), Subset(&ANNOUNCEMENTS)),
            e("lyrics_read_current_line", json!(false), Bool),
            e("interface_sounds_enabled", json!(true), Bool),
            e("interface_sounds_volume", json!(60), Clamp(0, 100)),
            e("interface_sounds_disabled", json!([]), Subset(&INTERFACE_SOUNDS)),
            e("interface_sounds_custom", json!({}), Custom(custom_sounds)),
            e("disable_video_output", json!(true), Bool),
            e("read_subtitles", json!(true), Bool),
            e("subtitle_speech_interrupt", json!(true), Bool),
            e("audio_output_device_id", json!(""), Custom(audio_device)),
            e("monitor_output_enabled", json!(false), Bool),
            e("monitor_output_device_id", json!(""), Custom(monitor_device)),
            e("broadcast_volume", json!(100), Clamp(0, 100)),
            e("default_volume", json!(80), Clamp(0, 100)),
            e("crossfade_seconds", json!(0), Clamp(0, 12)),
            e("crossfade_on_manual_track_change", json!(false), Bool),
            e("autodj_enabled", json!(false), Custom(autodj_enabled)),
            e("autodj_optional_resources_confirmed", json!(false), Bool),
            e("autodj_transition_sounds_enabled", json!(false), Bool),
            e("autodj_profile", json!("smooth"), OneOfLower(&AUTODJ_PROFILES)),
            e("autodj_beats", json!(16), OneOfInt(&AUTODJ_BEAT_COUNTS)),
            e("volume_step", json!(5), Clamp(1, 25)),
            e("seek_step_seconds", json!(5), Clamp(1, 120)),
            e("shuffle_new_playlists", json!(false), Bool),
            e("repeat_mode_new_playlists", json!("off"), OneOf(&REPEAT_MODES)),
            e("autoplay_next", json!(true), Bool),
            e("announcer_mode_enabled", json!(false), Bool),
            e("announcer_engine", json!("onecore"), OneOf(&["onecore", "sapi5"])),
            e("announcer_voice_id", json!(""), RawText),
            e("announcer_rate", json!(0), Clamp(-10, 10)),
            e("announcer_volume", json!(80), Clamp(10, 100)),
            e("youtube_music_manage_dependencies", json!(false), Bool),
            e("youtube_music_auto_update_dependencies", json!(true), Bool),
            e("youtube_music_use_nightly_yt_dlp", json!(true), Bool),
            e("youtube_music_use_youtubejs", json!(true), Custom(missing_is_false)),
            e("youtube_music_autoplay_related", json!(false), Bool),
            e("youtube_music_save_history", json!(true), Bool),
            e("sponsorblock_enabled", json!(false), Bool),
            e("sponsorblock_mode", json!("skip"), OneOf(&["skip", "notify"])),
            e(
                "sponsorblock_categories",
                json!(["sponsor", "selfpromo", "interaction", "music_offtopic"]),
                Custom(sponsorblock_categories),
            ),
            e("sponsorblock_contribute", json!(false), Bool),
            e("sponsorblock_user_id", json!(""), Text),
            e("youtube_notification_check_minutes", json!(15), ExactInt(&[0, 5, 15, 30, 60])),
            e("youtube_notification_windows_toast", json!(true), Bool),
            e("youtube_content_language", json!(""), Text),
            e("youtube_content_region", json!(""), TextUpper),
            e("podcast_country_code", json!(""), TextUpper),
            e("radio_country_code", json!(""), TextUpper),
            e("radio_country_name", json!(""), Text),
            e("youtube_audio_language", json!(""), Text),
            e("youtube_music_dependency_update_interval_hours", json!(24), Clamp(1, 720)),
            e("youtube_music_dependency_last_auto_update_epoch", json!(0), Clamp(0, 32_503_680_000)),
            e("youtube_music_library_page_size", json!(25), Clamp(5, 200)),
            e("youtube_music_home_discovery_limit", json!(30), Clamp(5, 200)),
            e("download_kind", json!("audio"), OneOf(&["audio", "video"])),
            e(
                "download_audio_quality",
                json!("original"),
                OneOf(&["original", "m4a", "mp3_320", "mp3_256", "mp3_192", "mp3_128", "flac"]),
            ),
            e("download_video_quality", json!("best"), Custom(video_quality)),
            e("download_sample_rate", json!(0), OneOfInt(SAMPLE_RATES)),
            e("download_directory", json!(""), Text),
            e("download_always_ask", json!(true), Bool),
            e("download_number_playlist", json!(true), StrictBool),
            e("download_name_pattern", json!(""), Custom(name_pattern)),
            e("convert_audio_format", json!("mp3"), OneOf(&["mp3", "m4a", "flac", "wav", "ogg", "opus"])),
            e("convert_audio_bitrate", json!(192), ExactInt(&[128, 192, 256, 320])),
            e("convert_sample_rate", json!(0), OneOfInt(SAMPLE_RATES)),
            e("convert_video_format", json!("mp4"), OneOf(&["mp4", "mkv", "webm"])),
            e("convert_container_format", json!("mp4"), OneOf(&["mp4", "mkv", "webm", "avi", "mov"])),
            e("convert_video_height", json!(720), ExactInt(&[1080, 720, 480])),
            e("convert_use_cover", json!(true), Bool),
            e("convert_same_folder", json!(true), Bool),
            e("convert_directory", json!(""), Text),
            e("save_copy_same_folder", json!(true), Bool),
            e("save_copy_directory", json!(""), Text),
            e("smart_library_enabled", json!(true), Bool),
            e("smart_library_index_opened_folders", json!(true), Bool),
            e("smart_library_history_enabled", json!(true), Bool),
            e("smart_library_history_limit", json!(500), Clamp(50, 20_000)),
            e("smart_library_resume_enabled", json!(true), Bool),
            e("smart_library_resume_minimum_minutes", json!(5), Clamp(1, 240)),
            e("smart_library_resume_edge_seconds", json!(30), Clamp(5, 300)),
            e("smart_library_cache_limit", json!(5000), Clamp(100, 100_000)),
            e("smart_library_indexed_folders", json!([]), TextList),
            e("smart_library_smart_playlists", json!([]), Custom(smart_playlists)),
            e("last_open_dir", json!(""), Custom(last_open_dir)),
            e("recent_media_files", json!([]), TextList),
            e("recent_folders", json!([]), TextList),
            e("recent_playlists", json!([]), TextList),
            e("equalizer_custom_presets", json!([]), Custom(equalizer_presets)),
            e("equalizer_enabled", json!(false), Bool),
            e("equalizer_preset_id", json!(DEFAULT_EQUALIZER_PRESET_ID), RawText),
            e("audio_compressor_mode", json!("off"), Custom(compressor)),
            e("audio_effect", json!("none"), Custom(effect)),
            e("audio_normalization_enabled", json!(false), Bool),
            e("audio_replaygain_mode", json!("off"), Custom(replaygain)),
            e("audio_skip_silence_enabled", json!(false), Bool),
            e("secret_presets_unlocked", json!(false), Bool),
            e("logging_enabled", json!(true), Bool),
            e("logging_level", json!("WARNING"), Custom(logging_level)),
            e("update_channel", json!(default_update_channel()), Custom(update_channel)),
            e("welcome_screen_completed", json!(false), Bool),
            e("custom_shortcuts", json!({}), Custom(|v, _| Value::Object(normalize_overrides(v, Scope::Local)))),
            e("global_hotkeys_enabled", json!(false), Bool),
            e("global_hotkeys", json!({}), Custom(|v, _| Value::Object(normalize_overrides(v, Scope::Global)))),
            e("minimize_to_tray", json!(false), Bool),
            e("close_to_tray", json!(false), Bool),
        ]
    })
}

fn apply(rule: &Rule, default: &Value, value: Option<&Value>, all: &Map<String, Value>) -> Value {
    let pick = |chosen: Option<Value>| chosen.unwrap_or_else(|| default.clone());
    match rule {
        Rule::Bool => pick(value.map(|v| json!(truthy(v)))),
        Rule::StrictBool => pick(value.filter(|v| v.is_boolean()).cloned()),
        Rule::Clamp(low, high) => pick(value.and_then(int).map(|n| json!(n.clamp(*low, *high)))),
        Rule::OneOfInt(choices) => pick(value.and_then(int).filter(|n| choices.contains(n)).map(|n| json!(n))),
        Rule::ExactInt(choices) => {
            pick(value.and_then(Value::as_i64).filter(|n| choices.contains(n)).map(|n| json!(n)))
        }
        Rule::OneOf(choices) => pick(value.and_then(Value::as_str).filter(|t| choices.contains(t)).map(|t| json!(t))),
        Rule::OneOfLower(choices) => {
            let text = string_or_empty(value).trim().to_lowercase();
            pick(choices.contains(&text.as_str()).then(|| json!(text)))
        }
        Rule::Text => json!(string_or_empty(value).trim()),
        Rule::TextUpper => json!(string_or_empty(value).trim().to_uppercase()),
        Rule::RawText => pick(Some(string_or_empty(value)).filter(|t| !t.is_empty()).map(|t| json!(t))),
        Rule::TextList => json!(string_list(value)),
        Rule::Subset(names) => match value {
            Some(Value::Array(items)) => {
                json!(names.iter().filter(|name| items.iter().any(|i| i.as_str() == Some(name))).collect::<Vec<_>>())
            }
            _ => json!([]),
        },
        Rule::Custom(function) => function(value, all),
    }
}

fn language(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let raw = string_or_empty(value);
    json!(if raw.trim().is_empty() { "" } else { i18n::normalize_language(&raw) })
}

fn only_text(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    json!(value.and_then(Value::as_str).unwrap_or_default().trim())
}

fn missing_is_false(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    json!(value.is_some_and(truthy))
}

fn custom_sounds(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let mut result = Map::new();
    if let Some(Value::Object(custom)) = value {
        for name in INTERFACE_SOUNDS {
            if let Some(path) = custom.get(name).and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty()) {
                result.insert(name.to_owned(), json!(path));
            }
        }
    }
    Value::Object(result)
}

fn normalized_device(value: Option<&Value>) -> String {
    let id = string_or_empty(value).trim().to_owned();
    if ["auto", "default"].contains(&id.to_lowercase().as_str()) { String::new() } else { id }
}

fn audio_device(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let id = normalized_device(value);
    json!(if id.contains(['/', '\\']) { id } else { String::new() })
}

fn monitor_device(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let id = normalized_device(value);
    let lowered = id.to_lowercase();
    let endpoint = lowered.strip_prefix("wasapi/").map(|e| e.strip_prefix("{0.0.0.00000000}.").unwrap_or(e));
    json!(if endpoint.is_some_and(|e| !e.is_empty()) { id } else { String::new() })
}

fn autodj_enabled(value: Option<&Value>, all: &Map<String, Value>) -> Value {
    let confirmed = all.get("autodj_optional_resources_confirmed").is_some_and(truthy);
    json!(value.is_some_and(truthy) && confirmed)
}

fn sponsorblock_categories(value: Option<&Value>, all: &Map<String, Value>) -> Value {
    if !all.contains_key("sponsorblock_categories") {
        return json!(["sponsor", "selfpromo", "interaction", "music_offtopic"]);
    }
    let wanted = string_list(value);
    json!(SPONSORBLOCK_CATEGORIES.iter().filter(|name| wanted.iter().any(|w| w == *name)).collect::<Vec<_>>())
}

fn normalized_choice(value: Option<&Value>, choices: &[&str], default: &str) -> Value {
    let text = value.and_then(Value::as_str).unwrap_or_default();
    json!(if choices.contains(&text) { text } else { default })
}

fn video_quality(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let text = json!(string_or_empty(value));
    normalized_choice(Some(&text), &["best", "2160", "1440", "1080", "720", "480", "360", "240", "144"], "best")
}

fn compressor(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    normalized_choice(value, &["off", "light", "strong", "night"], "off")
}

fn effect(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    normalized_choice(value, &["none", "8d", "hall", "cinema"], "none")
}

fn replaygain(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    normalized_choice(value, &["off", "track", "album"], "off")
}

fn logging_level(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let level = string_or_empty(value).to_uppercase();
    json!(if ["DEBUG", "INFO", "WARNING", "ERROR"].contains(&level.as_str()) { level } else { "WARNING".into() })
}

fn default_update_channel() -> &'static str {
    // "3.1.0-alpha.2": a parte depois do hífen marca uma versão de teste.
    if APP_VERSION.split('+').next().is_some_and(|v| v.contains('-')) { "alpha" } else { "stable" }
}

fn update_channel(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    if value.is_none_or(Value::is_null) {
        return json!(default_update_channel());
    }
    let channel = string_or_empty(value).trim().to_lowercase();
    json!(if channel == "alpha" { "alpha" } else { "stable" })
}

fn last_open_dir(value: Option<&Value>, all: &Map<String, Value>) -> Value {
    let remember = all.get("remember_last_folder").is_none_or(truthy);
    json!(if remember { string_or_empty(value).trim().to_owned() } else { String::new() })
}

fn name_pattern(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let pattern = value.and_then(Value::as_str).unwrap_or_default();
    json!(if is_valid_name_pattern(pattern) { pattern } else { "" })
}

/// Se o modelo de nome de arquivo dos downloads é aceito (`download/names.py`).
pub fn is_valid_name_pattern(pattern: &str) -> bool {
    const TOKENS: [&str; 9] =
        ["número", "numero", "number", "artista", "artist", "título", "titulo", "title", "playlist"];
    if pattern.trim().is_empty() || pattern.encode_utf16().count() > 160 {
        return false;
    }
    if pattern.contains(['/', '\\']) || pattern.contains("%(") || pattern.chars().any(char::is_control) {
        return false;
    }
    let mut rest = pattern;
    while let Some(start) = rest.find(['{', '}']) {
        let inner = &rest[start..];
        let Some(end) = inner.strip_prefix('{').and_then(|text| text.find(['{', '}'])) else {
            return false;
        };
        if !inner[1 + end..].starts_with('}') || !TOKENS.contains(&inner[1..1 + end].to_lowercase().as_str()) {
            return false;
        }
        rest = &inner[end + 2..];
    }
    true
}

pub fn clamp_gain_db(value: Option<&Value>) -> f64 {
    round1(value.and_then(float).unwrap_or(0.0)).clamp(-12.0, 12.0)
}

pub fn custom_preset_id() -> String {
    format!("custom:{}", uuid::Uuid::new_v4())
}

fn equalizer_presets(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    let Some(Value::Array(items)) = value else {
        return json!([]);
    };
    let presets = items.iter().filter_map(Value::as_object).map(|preset| {
        let mut name = string_or_empty(preset.get("name")).trim().to_owned();
        if name.is_empty() {
            name = i18n::tr("Preset personalizado");
        }
        let mut id = string_or_empty(preset.get("id")).trim().to_owned();
        if !id.starts_with("custom:") {
            id = custom_preset_id();
        }
        let bands: Vec<f64> = match preset.get("band_gains_db") {
            Some(Value::Array(bands)) if !bands.is_empty() => bands.iter().map(|b| clamp_gain_db(Some(b))).collect(),
            _ => vec![0.0; EQUALIZER_BANDS],
        };
        json!({"id": id, "name": name, "preamp_db": clamp_gain_db(preset.get("preamp_db")), "band_gains_db": bands})
    });
    Value::Array(presets.collect())
}

fn smart_playlists(value: Option<&Value>, _: &Map<String, Value>) -> Value {
    const ORDERS: [&str; 6] =
        ["recently_played", "least_recently_played", "most_played", "highest_rated", "title", "random"];
    let Some(Value::Array(items)) = value else {
        return json!([]);
    };
    let rules = items.iter().filter_map(Value::as_object).filter_map(|rule| {
        let text = |key: &str| string_or_empty(rule.get(key)).trim().to_owned();
        let flag = |key: &str, default: bool| rule.get(key).map_or(default, truthy);
        let number = |key: &str, low: i64, high: i64, default: i64| {
            rule.get(key).and_then(int).map_or(default, |n| n.clamp(low, high))
        };
        let name = text("name");
        let order = string_or_empty(rule.get("sort_order"));
        (!name.is_empty()).then(|| {
            json!({
                "name": name,
                "favorites_only": flag("favorites_only", false),
                "minimum_rating": number("minimum_rating", 0, 5, 0),
                "folder_path": text("folder_path"),
                "not_played_for_days": number("not_played_for_days", 0, 3650, 0),
                "minimum_play_count": number("minimum_play_count", 0, 100_000, 0),
                "include_never_played": flag("include_never_played", true),
                "exclude_remote": flag("exclude_remote", true),
                "sort_order": if ORDERS.contains(&order.as_str()) { order } else { ORDERS[0].to_owned() },
                "limit": number("limit", 1, 5000, 100),
            })
        })
    });
    Value::Array(rules.collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    values: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { values: rules().iter().map(|e| (e.key.to_owned(), e.default.clone())).collect() }
    }
}

impl Settings {
    /// Lê o conteúdo do arquivo, corrigindo cada valor.
    pub fn from_value(value: &Value) -> Self {
        let Value::Object(data) = value else {
            return Self::default();
        };
        let mut values: Map<String, Value> =
            rules().iter().map(|e| (e.key.to_owned(), apply(&e.rule, &e.default, data.get(e.key), data))).collect();
        for (key, value) in data {
            if !values.contains_key(key) {
                values.insert(key.clone(), value.clone());
            }
        }
        Self { values }
    }

    pub fn to_value(&self) -> Value {
        Value::Object(self.values.clone())
    }

    /// As configurações da pasta de dados; os padrões se não houver arquivo legível.
    pub fn load(folder: &Path) -> Self {
        read_json(&folder.join(FILE_NAME)).map_or_else(Self::default, |value| Self::from_value(&value))
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write_json(&folder.join(FILE_NAME), &self.to_value())
    }

    fn get(&self, key: &str) -> &Value {
        self.values.get(key).unwrap_or_else(|| panic!("configuração desconhecida: {key}"))
    }

    pub fn bool(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or_default()
    }

    pub fn int(&self, key: &str) -> i64 {
        self.get(key).as_i64().unwrap_or_default()
    }

    pub fn text(&self, key: &str) -> &str {
        self.get(key).as_str().unwrap_or_default()
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        string_list(Some(self.get(key)))
    }

    pub fn object(&self, key: &str) -> Map<String, Value> {
        self.get(key).as_object().cloned().unwrap_or_default()
    }

    pub fn value(&self, key: &str) -> &Value {
        self.get(key)
    }

    /// Troca um valor, passando pela mesma correção da leitura.
    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        let entry = rules().iter().find(|e| e.key == key).unwrap_or_else(|| panic!("configuração desconhecida: {key}"));
        self.values.insert(key.to_owned(), value.into());
        let corrected = apply(&entry.rule, &entry.default, self.values.get(key), &self.values);
        self.values.insert(key.to_owned(), corrected);
    }

    /// Põe um caminho no começo de uma lista de recentes.
    pub fn push_recent(&mut self, key: &str, path: &str) {
        let mut items = self.list(key);
        items.retain(|item| item != path);
        items.insert(0, path.to_owned());
        items.truncate(crate::constants::RECENT_ITEMS_LIMIT);
        self.set(key, items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_keys_survive_a_round_trip() {
        let folder = tempfile::tempdir().unwrap();
        let settings = Settings::from_value(&json!({"nova_opcao": [1, 2], "volume_step": "9"}));
        settings.save(folder.path()).unwrap();
        let loaded = Settings::load(folder.path());
        assert_eq!(loaded.int("volume_step"), 9);
        assert_eq!(loaded.values["nova_opcao"], json!([1, 2]));
    }

    #[test]
    fn broken_file_falls_back_to_defaults() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(FILE_NAME), "{ quebrado").unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
    }

    #[test]
    fn set_applies_the_rule() {
        let mut settings = Settings::default();
        settings.set("default_volume", 500);
        assert_eq!(settings.int("default_volume"), 100);
        settings.set("repeat_mode_new_playlists", "nada");
        assert_eq!(settings.text("repeat_mode_new_playlists"), "off");
    }
}
