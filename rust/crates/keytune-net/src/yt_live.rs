//! O que as partes ao vivo do KeyTube dividem: o idioma do conteúdo nos pedidos
//! ao YouTube.js e as regras das transmissões ao vivo.
//!
//! Tudo aqui espera pela rede ou é conta pura: quem usa roda fora da tela.

use std::cmp::Ordering;

use serde_json::{Value, json};

use crate::account::Account;
use crate::youtubejs;

/// Os códigos que o YouTube aceita em `hl`.
const CONTENT_LANGUAGES: [&str; 16] =
    ["pt", "pt-PT", "en", "es", "fr", "de", "it", "nl", "pl", "tr", "ru", "ar", "hi", "ja", "ko", "zh-CN"];

/// Os países do "Em alta", sem o Global: os que o YouTube aceita em `gl`.
const CONTENT_REGIONS: [&str; 57] = [
    "BR", "ZA", "DE", "SA", "AR", "AU", "AT", "BE", "BO", "CA", "CL", "CO", "KR", "CR", "DK", "EG", "SV", "AE", "EC",
    "ES", "US", "EE", "FI", "FR", "GT", "NL", "HN", "HU", "IN", "ID", "IE", "IS", "IL", "IT", "JP", "LU", "MX", "NI",
    "NG", "NO", "NZ", "PA", "PY", "PE", "PL", "PT", "KE", "GB", "CZ", "DO", "RO", "RU", "SE", "CH", "TR", "UA", "UY",
];

/// Esperas antes de cada tentativa de reconectar a uma transmissão ao vivo.
/// A primeira é curta, para um tropeço; as outras dão tempo a uma queda de verdade.
pub const RECONNECT_DELAYS_MS: [u64; 3] = [2000, 5000, 10_000];

/// A transmissão ao vivo é limitada a esta altura, para não pesar na conexão.
pub const LIVE_VIDEO_MAX_HEIGHT: i64 = 720;

/// O único cliente que devolve as variantes HLS de uma transmissão ao vivo, e só sem a conta.
pub const LIVE_PLAYER_CLIENT: &str = "visionos";

/// O idioma e a região que acompanham cada pedido ao YouTube.js.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Locale {
    language: String,
    region: String,
}

impl Locale {
    /// `language` e `region` são as preferências "Idioma do conteúdo" e "Região do
    /// conteúdo"; `app_language` é o idioma em uso no KeyTune (`pt_BR`, `en`, `es`).
    pub fn new(language: &str, region: &str, app_language: &str) -> Self {
        let from_app = || {
            let app = app_language.replace('_', "-");
            content_language(&app).or_else(|| content_language(app.split('-').next().unwrap_or_default()))
        };
        let language = content_language(language).or_else(from_app).unwrap_or_else(|| "en".to_owned());
        let region = region.trim().to_uppercase();
        let region = if CONTENT_REGIONS.contains(&region.as_str()) { region } else { String::new() };
        Self { language, region }
    }

    pub fn language(&self) -> &str {
        &self.language
    }

    pub fn region(&self) -> &str {
        &self.region
    }
}

/// O código como o YouTube espera, ou `None` se não é um dos que ele aceita.
fn content_language(wanted: &str) -> Option<String> {
    let wanted = wanted.trim().replace('_', "-").to_lowercase();
    CONTENT_LANGUAGES.iter().find(|code| code.to_lowercase() == wanted).map(|code| (*code).to_owned())
}

/// Pede uma ação ao YouTube.js com o idioma e a região do conteúdo.
pub fn call(name: &str, fields: Value, account: Option<&Account>, locale: &Locale) -> Result<Value, String> {
    let mut fields = if fields.is_object() { fields } else { json!({}) };
    fields["lang"] = json!(locale.language());
    fields["location"] = json!(locale.region());
    youtubejs::action(name, fields, account)
}

/// O texto de um campo da resposta, sem espaços nas pontas.
pub(crate) fn text(entry: &Value, key: &str) -> String {
    match entry.get(key) {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

// ---- Transmissões ao vivo -------------------------------------------------

/// O `live_status` do yt-dlp e, sem ele, `is_live`.
pub fn live_status(info: &Value) -> String {
    let status = text(info, "live_status").to_lowercase();
    if !status.is_empty() {
        return status;
    }
    if info.get("is_live").and_then(Value::as_bool) == Some(true) { "is_live".to_owned() } else { String::new() }
}

pub fn is_live(info: &Value) -> bool {
    live_status(info) == "is_live"
}

/// Uma transmissão agendada, que ainda não começou.
pub fn is_upcoming(info: &Value) -> bool {
    live_status(info) == "is_upcoming"
}

/// O yt-dlp conta uma transmissão agendada como erro, com estas frases em inglês.
pub fn is_not_started_message(message: &str) -> bool {
    const MARKERS: [&str; 3] = ["live event will begin", "premieres in", "premiere will begin"];
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    MARKERS.iter().any(|marker| message.contains(marker))
}

/// O nome da transmissão, sem a data e a hora que o yt-dlp põe no fim.
pub fn display_title(info: &Value) -> String {
    ["fulltitle", "title", "alt_title"]
        .iter()
        .map(|key| text(info, key))
        .find(|title| !title.is_empty())
        .unwrap_or_default()
}

fn codec(format: &Value, key: &str) -> String {
    text(format, key).to_lowercase()
}

fn number(format: &Value, key: &str) -> f64 {
    match format.get(key) {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn is_playable(format: &Value) -> bool {
    if text(format, "protocol").to_lowercase() == "mhtml" {
        return false;
    }
    !(codec(format, "vcodec") == "none" && codec(format, "acodec") == "none")
}

fn is_hls(format: &Value) -> bool {
    text(format, "protocol").to_lowercase().starts_with("m3u8")
}

fn has_audio(format: &Value) -> bool {
    codec(format, "acodec") != "none"
}

fn has_video(format: &Value) -> bool {
    !["", "none"].contains(&codec(format, "vcodec").as_str()) || number(format, "height") > 0.0
}

fn quality(format: &Value) -> (f64, f64) {
    (number(format, "height"), number(format, "tbr"))
}

fn audio_quality(format: &Value) -> f64 {
    let abr = number(format, "abr");
    if abr != 0.0 { abr } else { number(format, "tbr") }
}

/// O primeiro dos maiores, como o `max` do Python.
fn first_max(items: &[usize], key: impl Fn(usize) -> (f64, f64)) -> Option<usize> {
    let mut best: Option<usize> = None;
    for &item in items {
        if best.is_none_or(|best| key(item).partial_cmp(&key(best)) == Some(Ordering::Greater)) {
            best = Some(item);
        }
    }
    best
}

/// O primeiro dos menores, como o `min` do Python.
fn first_min(items: &[usize], key: impl Fn(usize) -> (f64, f64)) -> Option<usize> {
    let mut best: Option<usize> = None;
    for &item in items {
        if best.is_none_or(|best| key(item).partial_cmp(&key(best)) == Some(Ordering::Less)) {
            best = Some(item);
        }
    }
    best
}

/// Escolhe o formato que toca numa transmissão ao vivo e devolve a posição dele
/// em `formats`. O HLS é preferido, porque o MPV o toca bem ao vivo. Com
/// `prefer_video`, vale o melhor formato com imagem e som até `max_height`;
/// sem ele, o mais leve que ainda tem som.
pub fn select_format(formats: &[Value], prefer_video: bool, max_height: i64) -> Option<usize> {
    let playable: Vec<usize> = (0..formats.len()).filter(|&at| is_playable(&formats[at])).collect();
    let hls: Vec<usize> = playable.iter().copied().filter(|&at| is_hls(&formats[at])).collect();
    let pool = if hls.is_empty() { playable } else { hls };
    let audible: Vec<usize> = pool.into_iter().filter(|&at| has_audio(&formats[at])).collect();
    if audible.is_empty() {
        return None;
    }
    let by_quality = |at: usize| quality(&formats[at]);
    if prefer_video {
        let with_video: Vec<usize> = audible.iter().copied().filter(|&at| has_video(&formats[at])).collect();
        if !with_video.is_empty() {
            let height = |at: usize| number(&formats[at], "height");
            let within: Vec<usize> =
                with_video.iter().copied().filter(|&at| height(at) > 0.0 && height(at) <= max_height as f64).collect();
            return if within.is_empty() { first_min(&with_video, by_quality) } else { first_max(&within, by_quality) };
        }
    }
    let audio_only: Vec<usize> = audible.iter().copied().filter(|&at| !has_video(&formats[at])).collect();
    if audio_only.is_empty() {
        return first_min(&audible, by_quality);
    }
    first_max(&audio_only, |at| (audio_quality(&formats[at]), 0.0))
}

/// Quanto o YouTube.js devolve de uma transmissão que o yt-dlp chamaria de `was_live`.
pub fn is_finished(info: &Value) -> bool {
    ["was_live", "post_live"].contains(&live_status(info).as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hls(id: &str, height: i64, tbr: i64, acodec: &str, vcodec: &str) -> Value {
        let mut format = json!({
            "format_id": id,
            "url": format!("https://manifest.googlevideo.com/live/{id}.m3u8"),
            "protocol": "m3u8_native",
            "acodec": acodec,
            "vcodec": vcodec,
            "tbr": tbr,
        });
        if height > 0 {
            format["height"] = json!(height);
        }
        format
    }

    fn muxed(id: &str, height: i64, tbr: i64) -> Value {
        hls(id, height, tbr, "mp4a.40.2", "avc1.4d401f")
    }

    fn picked(formats: &[Value], prefer_video: bool) -> Option<String> {
        let at = select_format(formats, prefer_video, LIVE_VIDEO_MAX_HEIGHT)?;
        Some(text(&formats[at], "format_id"))
    }

    #[test]
    fn status_comes_from_live_status_and_falls_back_to_is_live() {
        assert_eq!(live_status(&json!({"live_status": "is_upcoming"})), "is_upcoming");
        assert_eq!(live_status(&json!({"is_live": true})), "is_live");
        assert_eq!(live_status(&json!({"is_live": false})), "");
        assert_eq!(live_status(&Value::Null), "");
    }

    #[test]
    fn only_is_live_counts_as_live() {
        assert!(is_live(&json!({"live_status": "is_live"})));
        for finished in ["was_live", "post_live", "not_live"] {
            assert!(!is_live(&json!({"live_status": finished})));
        }
        assert!(is_upcoming(&json!({"live_status": "is_upcoming"})));
        assert!(!is_upcoming(&json!({"live_status": "is_live"})));
        assert!(is_finished(&json!({"live_status": "was_live"})));
    }

    #[test]
    fn the_not_started_message_matches_the_wording_of_yt_dlp() {
        assert!(is_not_started_message("This live event will begin in a few moments."));
        assert!(is_not_started_message("Premieres  in 2 hours"));
        assert!(!is_not_started_message("Video unavailable"));
    }

    #[test]
    fn the_title_prefers_the_one_without_the_timestamp() {
        let info = json!({"title": "Jornal ao vivo 2026-09-23 12:00", "fulltitle": "Jornal ao vivo"});
        assert_eq!(display_title(&info), "Jornal ao vivo");
        assert_eq!(display_title(&json!({"title": "Só título"})), "Só título");
        assert_eq!(display_title(&json!({})), "");
    }

    #[test]
    fn video_mode_picks_the_best_format_within_the_height_cap() {
        let formats = [muxed("91", 144, 100), muxed("95", 720, 2500), muxed("96", 1080, 5000)];
        assert_eq!(picked(&formats, true).as_deref(), Some("95"));
    }

    #[test]
    fn video_mode_takes_the_lightest_when_everything_is_over_the_cap() {
        let formats = [muxed("96", 1080, 5000), muxed("300", 2160, 15_000)];
        assert_eq!(picked(&formats, true).as_deref(), Some("96"));
    }

    #[test]
    fn audio_mode_prefers_an_audio_only_variant() {
        let formats =
            [muxed("93", 360, 500), hls("233", 0, 48, "mp4a.40.5", "none"), hls("234", 0, 128, "mp4a.40.2", "none")];
        assert_eq!(picked(&formats, false).as_deref(), Some("234"));
    }

    #[test]
    fn audio_mode_without_audio_only_takes_the_lightest_muxed_format() {
        let formats = [muxed("95", 720, 2500), muxed("91", 144, 100), muxed("93", 360, 500)];
        assert_eq!(picked(&formats, false).as_deref(), Some("91"));
    }

    #[test]
    fn video_only_and_storyboard_formats_are_ignored() {
        let video_only = hls("299", 1080, 4000, "none", "avc1");
        let storyboard = json!({"format_id": "sb0", "protocol": "mhtml", "vcodec": "none", "acodec": "none"});
        assert_eq!(picked(&[video_only, storyboard], true), None);
        assert_eq!(picked(&[], true), None);
    }

    #[test]
    fn hls_wins_over_other_protocols() {
        let dash = json!({"format_id": "d1", "protocol": "http_dash_segments", "vcodec": "avc1", "acodec": "mp4a", "height": 720, "tbr": 9000});
        assert_eq!(picked(&[dash, muxed("93", 360, 500)], true).as_deref(), Some("93"));
    }

    #[test]
    fn the_locale_follows_the_preference_then_the_program() {
        assert_eq!(Locale::new("pt-PT", "br", "en").language(), "pt-PT");
        assert_eq!(Locale::new("pt_pt", "", "en").language(), "pt-PT");
        assert_eq!(Locale::new("", "", "pt_BR").language(), "pt");
        assert_eq!(Locale::new("", "", "es").language(), "es");
        assert_eq!(Locale::new("", "", "").language(), "en");
        assert_eq!(Locale::new("klingon", "", "en").language(), "en");
        assert_eq!(Locale::new("", "br", "en").region(), "BR");
        assert_eq!(Locale::new("", "ZZ", "en").region(), "");
    }
}
